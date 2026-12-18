//! The Forums window (content.md §3, plan-m4 4.4): forums and their
//! topics on the left, a topic's messages on the right, flat or as a reply
//! tree, and the rich-text editor for new topics, replies and edits. The
//! window asks the board through `outbox`; the member sends it.

use crate::editor::{EditorView, Env, RichEditor};
use crate::gtk_ui::{self, Here, buttons, column, label, line, modal, pad, row, tool, worded};
use crate::reader::{DocArea, next_id};
use gtk::prelude::*;
use gtk::{gio, glib};
use gtk4 as gtk;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use thea_proto::forum::{ForumAsk, ForumInfo, ForumNews, MessageInfo, Rights, TopicChange, TopicInfo};
use thea_render::rich::Theme;
use thea_rtext::Doc;
use thea_screen::AssetHash;

/// A message's words, ready to show.
struct Body {
    /// New for each message shown, so its view knows to lay it out.
    id: u64,
    doc: Doc,
    pictures: BTreeMap<String, AssetHash>,
}

struct Message {
    info: MessageInfo,
    /// The body, or why it cannot be shown.
    body: Result<Body, String>,
    depth: usize,
}

struct TopicView {
    info: TopicInfo,
    messages: Vec<Message>,
    rights: Rights,
    /// New each time the topic arrives, so the view shows it again.
    shown: u64,
    /// A message to scroll to once (opened from Search)...
    jump: Option<i64>,
    /// ...and to keep marked while the topic is open.
    mark: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Writing {
    NewTopic { forum: i64 },
    Reply { topic: i64, parent: Option<i64> },
    Edit { message: i64 },
}

struct Compose {
    what: Writing,
    title: String,
    to: String,
    editor: RichEditor,
    /// Waiting for the board's answer.
    sent: bool,
    /// New for each message started, so the view makes a new editor.
    seq: u64,
}

pub struct ForumWin {
    forums: Vec<ForumInfo>,
    forum: Option<ForumInfo>,
    topics: Vec<TopicInfo>,
    rights: Rights,
    topic: Option<TopicView>,
    compose: Option<Compose>,
    /// A line for the member: (text, is it bad news).
    notice: Option<(String, bool)>,
    /// Show replies under what they answer.
    pub tree: bool,
    /// Requests for the board.
    pub outbox: Vec<ForumAsk>,
}

impl std::fmt::Debug for ForumWin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ForumWin")
            .field("conference", &self.forum.as_ref().map(|c| &c.name))
            .field("topics", &self.topics.len())
            .finish_non_exhaustive()
    }
}

impl ForumWin {
    /// The forum on show, for the window's title.
    pub fn forum_title(&self) -> Option<&str> {
        self.forum.as_ref().map(|c| c.title.as_str())
    }

    pub fn new() -> ForumWin {
        ForumWin {
            forums: Vec::new(),
            forum: None,
            topics: Vec::new(),
            rights: Rights::default(),
            topic: None,
            compose: None,
            notice: None,
            tree: false,
            outbox: Vec::new(),
        }
    }

    /// Takes in what the board sent; returns picture hashes to fetch.
    pub fn news(&mut self, n: ForumNews) -> Vec<AssetHash> {
        match n {
            ForumNews::Forums(list) => {
                if let Some(c) = &self.forum
                    && let Some(fresh) = list.iter().find(|x| x.id == c.id)
                {
                    self.forum = Some(fresh.clone());
                }
                self.forums = list;
            }
            ForumNews::Topics {
                forum,
                topics,
                rights,
            } => {
                if self.forum.as_ref().is_some_and(|c| c.id != forum.id) {
                    // Another forum chosen: the open topic belonged to the old one.
                    self.topic = None;
                }
                if let Some(c) = self.forums.iter_mut().find(|c| c.id == forum.id) {
                    *c = forum.clone();
                }
                self.forum = Some(forum);
                self.topics = topics;
                self.rights = rights;
            }
            ForumNews::Topic {
                topic,
                messages,
                rights,
                pictures,
                at,
            } => {
                // Opening a topic reads it: its new messages leave the
                // topic's and its forum's counts (#73).
                let read = self
                    .topics
                    .iter_mut()
                    .find(|t| t.id == topic.id)
                    .map_or(topic.unread, |t| std::mem::take(&mut t.unread));
                for f in self.forums.iter_mut().chain(self.forum.as_mut()) {
                    if f.id == topic.forum {
                        f.unread = f.unread.saturating_sub(read);
                    }
                }
                let map: BTreeMap<String, AssetHash> = pictures.iter().cloned().collect();
                let depths = depths(&messages);
                let messages = messages
                    .into_iter()
                    .map(|m| {
                        let body = if m.deleted {
                            Err("This message was deleted.".to_string())
                        } else {
                            Doc::from_cbor(&m.body)
                                .map(|doc| Body {
                                    id: next_id(),
                                    doc,
                                    pictures: map.clone(),
                                })
                                .map_err(|e| format!("This message cannot be shown: {e}"))
                        };
                        let depth = depths.get(&m.id).copied().unwrap_or(0);
                        Message { info: m, body, depth }
                    })
                    .collect();
                self.topic = Some(TopicView {
                    info: topic,
                    messages,
                    rights,
                    shown: next_id(),
                    jump: at,
                    mark: at,
                });
                return pictures.into_iter().map(|(_, h)| h).collect();
            }
            ForumNews::Refused(why) => {
                if let Some(c) = &mut self.compose {
                    c.sent = false;
                }
                self.notice = Some((why, true));
            }
            ForumNews::AllRead => {
                let name = self.forum.as_ref().map_or("this forum", |c| c.title.as_str());
                self.notice = Some((format!("Nothing unread is left in {name}."), false));
            }
            ForumNews::Posted { topic, .. } => {
                let said = match self.compose.as_ref().map(|c| c.what) {
                    Some(Writing::Edit { .. }) => "Changed.",
                    Some(_) => "Posted.",
                    None if topic.is_none() => "Deleted, and the topic with it.",
                    None => "Done.",
                };
                self.compose = None;
                if topic.is_none() {
                    self.topic = None;
                }
                self.notice = Some((said.into(), false));
            }
        }
        Vec::new()
    }

    fn ask(&mut self, a: ForumAsk) {
        self.notice = None;
        self.outbox.push(a);
    }

    // ----- what the window's buttons do ------------------------------------

    fn choose_forum(&mut self, id: i64) {
        self.ask(ForumAsk::Topics { forum: id });
    }

    fn new_topic(&mut self) {
        if let Some(c) = &self.forum
            && self.rights.add_topic
            && self.compose.is_none()
        {
            let forum = c.id;
            self.start(Writing::NewTopic { forum }, None);
        }
    }

    fn next_unread(&mut self) {
        if let Some(c) = &self.forum {
            let forum = c.id;
            self.ask(ForumAsk::NextUnread { forum });
        }
    }

    fn mark_all_read(&mut self) {
        if let Some(c) = &self.forum {
            let forum = c.id;
            self.ask(ForumAsk::MarkAllRead { forum });
        }
    }

    fn refresh_all(&mut self) {
        let Some(c) = &self.forum else { return };
        let forum = c.id;
        self.ask(ForumAsk::Forums);
        self.ask(ForumAsk::Topics { forum });
        if let Some(t) = &self.topic {
            let id = t.info.id;
            self.ask(ForumAsk::Topic { topic: id });
        }
    }

    fn open_topic(&mut self, id: i64) {
        if self.topic.as_ref().is_some_and(|t| t.info.id == id) && self.compose.is_none() {
            return;
        }
        self.compose = None;
        self.ask(ForumAsk::Topic { topic: id });
    }

    /// Reply to the topic or one message (`parent`), quoting it or not.
    fn reply(&mut self, parent: Option<i64>, quote: bool) {
        let Some(t) = &self.topic else { return };
        let topic = t.info.id;
        let doc = if quote {
            match self.body_of(parent) {
                Some(d) => Some(d),
                None => return,
            }
        } else {
            None
        };
        self.start(Writing::Reply { topic, parent }, doc);
    }

    fn change(&mut self, message: i64) {
        if let Some(d) = self.body_of(Some(message)) {
            self.start(Writing::Edit { message }, Some(d));
        }
    }

    fn body_of(&self, message: Option<i64>) -> Option<Doc> {
        let t = self.topic.as_ref()?;
        let m = t.messages.iter().find(|m| Some(m.info.id) == message)?;
        m.body.as_ref().ok().map(|b| b.doc.clone())
    }

    fn moderate(&mut self, change: TopicChange) {
        if let Some(t) = &self.topic {
            let topic = t.info.id;
            self.ask(ForumAsk::Moderate { topic, change });
        }
    }

    /// A message is being written and would be lost (#59).
    pub fn unsent(&self) -> bool {
        self.compose
            .as_ref()
            .is_some_and(|c| c.editor.changed() || !c.title.trim().is_empty())
    }

    /// Opens the editor: empty, with a quote, or with a message to change.
    fn start(&mut self, what: Writing, doc: Option<Doc>) {
        let editor = match (what, doc) {
            (Writing::Edit { .. }, Some(d)) => RichEditor::new(&d),
            (Writing::Reply { .. }, Some(q)) => {
                let mut e = RichEditor::new(&Doc::default());
                e.ed.insert_quote(&q);
                e
            }
            _ => RichEditor::new(&Doc::default()),
        };
        self.notice = None;
        self.compose = Some(Compose {
            what,
            title: String::new(),
            to: String::new(),
            editor,
            sent: false,
            seq: next_id(),
        });
    }

    fn ready(&self) -> bool {
        self.compose.as_ref().is_some_and(|c| {
            !c.sent
                && !c.editor.ed.is_empty()
                && (!matches!(c.what, Writing::NewTopic { .. }) || !c.title.trim().is_empty())
        })
    }

    fn send(&mut self) {
        if !self.ready() {
            return;
        }
        let Some(c) = &mut self.compose else { return };
        let body = c.editor.ed.to_doc().to_cbor();
        if body.len() > thea_rtext::MAX_BYTES {
            self.notice = Some(("The message is too long to send.".into(), true));
            return;
        }
        let to = Some(c.to.trim().to_string()).filter(|t| !t.is_empty());
        let ask = match c.what {
            Writing::NewTopic { forum } => ForumAsk::NewTopic {
                forum,
                title: c.title.trim().to_string(),
                body,
                to,
            },
            Writing::Reply { topic, parent } => ForumAsk::Reply {
                topic,
                parent,
                body,
                to,
            },
            Writing::Edit { message } => ForumAsk::Edit { message, body },
        };
        c.sent = true;
        gtk_ui::act_later(|a| a.spell.checker.forget_ignored());
        self.ask(ask);
    }
}

// ----- the window in GTK4 --------------------------------------------------------

/// One message as shown: its body's view, to keep up to date.
struct Shown {
    message: usize,
    area: Option<DocArea>,
    widget: gtk::Widget,
}

/// The Forums window's widgets.
pub struct View {
    here: Here<ForumWin>,
    forum: gtk::MenuButton,
    drawn_forums: Option<String>,
    new_topic: gtk::Button,
    next_unread: gtk::Button,
    mark_read: gtk::Button,
    /// Bookmarks the forum shown (D-118).
    bookmark: crate::bookmarks::MarkButton,
    tree: gtk::CheckButton,
    description: gtk::Label,
    notice: gtk::Label,
    topics: gtk::ListBox,
    /// Topic ids in the list's order, and what the list was made from.
    topic_ids: Rc<RefCell<Vec<i64>>>,
    drawn_topics: Option<String>,
    right: gtk::Paned,
    topic_box: gtk::Box,
    topic_title: gtk::Label,
    topic_buttons: gtk::Box,
    drawn_buttons: Option<String>,
    messages: gtk::Box,
    messages_scroll: gtk::ScrolledWindow,
    shown: Vec<Shown>,
    /// What the messages were made for: topic shown, tree, writing.
    drawn_messages: Option<(u64, bool, bool)>,
    compose_box: gtk::Box,
    heading: gtk::Label,
    title_label: gtk::Label,
    title: gtk::Entry,
    to_label: gtk::Label,
    to: gtk::Entry,
    send: gtk::Button,
    sending: gtk::Label,
    editor: Option<(u64, EditorView)>,
}

impl std::fmt::Debug for View {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("forums::View").finish_non_exhaustive()
    }
}

impl View {
    pub fn new(here: Here<ForumWin>) -> (View, gtk::Widget) {
        let root = column(6);
        pad(&root, 10);
        let actions = gio::SimpleActionGroup::new();
        {
            let here = here.clone();
            let a = gio::SimpleAction::new("conference", Some(glib::VariantTy::INT64));
            a.connect_activate(move |_, v| {
                if let Some(id) = v.and_then(|v| v.get::<i64>()) {
                    here.run(|f| f.choose_forum(id));
                }
            });
            actions.add_action(&a);
        }
        {
            let here = here.clone();
            let a = gio::SimpleAction::new("move", Some(glib::VariantTy::INT64));
            a.connect_activate(move |_, v| {
                if let Some(id) = v.and_then(|v| v.get::<i64>()) {
                    here.run(|f| f.moderate(TopicChange::Move(id)));
                }
            });
            actions.add_action(&a);
        }
        root.insert_action_group("forum", Some(&actions));

        let top = row(6);
        let forum = gtk::MenuButton::builder().label("Choose a forum").build();
        top.append(&forum);
        let new_topic = {
            let here = here.clone();
            tool(
                "document-new-symbolic",
                "New topic",
                "Start a topic in this forum",
                move || here.run(ForumWin::new_topic),
            )
        };
        let next_unread = {
            let here = here.clone();
            tool(
                "thea-next-unread-symbolic",
                "Next unread",
                "Open the next topic with new messages",
                move || here.run(ForumWin::next_unread),
            )
        };
        let mark_read = {
            let here = here.clone();
            tool(
                "thea-mark-read-symbolic",
                "Mark all read",
                "Count every message in this forum as read",
                move || here.run(ForumWin::mark_all_read),
            )
        };
        let refresh = {
            let here = here.clone();
            tool(
                "view-refresh-symbolic",
                "Refresh",
                "Ask the board for the forums again",
                move || here.run(ForumWin::refresh_all),
            )
        };
        let bookmark =
            crate::bookmarks::MarkButton::new("Bookmark this forum", "Keep the forum in your bookmarks");
        for b in [&new_topic, &next_unread, &mark_read, &refresh, &bookmark.button] {
            top.append(b);
        }
        let tree = gtk::CheckButton::with_label("Replies under what they answer");
        {
            let here = here.clone();
            tree.connect_toggled(move |c| {
                let on = c.is_active();
                here.run(|f| f.tree = on);
            });
        }
        top.append(&tree);
        root.append(&top);
        let description = label("", &["dim-label"]);
        root.append(&description);
        let notice = label("", &[]);
        root.append(&notice);
        root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

        let topics = gtk::ListBox::new();
        topics.set_selection_mode(gtk::SelectionMode::Single);
        let topic_ids: Rc<RefCell<Vec<i64>>> = Rc::default();
        {
            let (here, ids) = (here.clone(), topic_ids.clone());
            topics.connect_row_activated(move |_, r| {
                if let Some(id) = ids.borrow().get(r.index().max(0) as usize).copied() {
                    here.run(|f| f.open_topic(id));
                }
            });
        }
        let topics_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&topics)
            .width_request(240)
            .build();

        let topic_box = column(6);
        topic_box.set_margin_start(10);
        let topic_title = label("", &["title-4"]);
        topic_box.append(&topic_title);
        let topic_buttons = row(6);
        topic_box.append(&topic_buttons);
        let messages = column(0);
        pad(&messages, 4);
        let messages_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&messages)
            .vexpand(true)
            .build();
        topic_box.append(&messages_scroll);

        let compose_box = column(6);
        compose_box.set_margin_start(10);
        compose_box.set_margin_top(6);
        let heading = label("", &["title-4"]);
        compose_box.append(&heading);
        let fields = gtk::Grid::builder().row_spacing(6).column_spacing(10).build();
        let title_label = label("Title", &[]);
        let title = gtk::Entry::builder().max_length(100).hexpand(true).build();
        {
            let here = here.clone();
            title.connect_changed(move |e| {
                let t = e.text().to_string();
                here.run(|f| {
                    if let Some(c) = &mut f.compose {
                        c.title = t;
                    }
                });
            });
        }
        let to_label = label("To", &[]);
        let to = gtk::Entry::builder()
            .placeholder_text("anyone (or a member's username)")
            .hexpand(true)
            .build();
        {
            let here = here.clone();
            to.connect_changed(move |e| {
                let t = e.text().to_string();
                here.run(|f| {
                    if let Some(c) = &mut f.compose {
                        c.to = t;
                    }
                });
            });
        }
        fields.attach(&title_label, 0, 0, 1, 1);
        fields.attach(&title, 1, 0, 1, 1);
        fields.attach(&to_label, 0, 1, 1, 1);
        fields.attach(&to, 1, 1, 1, 1);
        compose_box.append(&fields);
        let send_row = row(8);
        let send = {
            let here = here.clone();
            tool("mail-send-symbolic", "Send", "", move || here.run(ForumWin::send))
        };
        send.add_css_class("suggested-action");
        let cancel = {
            let here = here.clone();
            tool(
                "window-close-symbolic",
                "Cancel",
                "Put this message away unsent",
                move || here.run(|f| f.compose = None),
            )
        };
        let sending = label("Sending\u{2026}", &["dim-label"]);
        send_row.append(&send);
        send_row.append(&cancel);
        send_row.append(&sending);
        compose_box.append(&send_row);

        let right = gtk::Paned::builder()
            .orientation(gtk::Orientation::Vertical)
            .start_child(&topic_box)
            .end_child(&compose_box)
            .hexpand(true)
            .build();
        let paned = gtk::Paned::builder()
            .orientation(gtk::Orientation::Horizontal)
            .start_child(&topics_scroll)
            .end_child(&right)
            .shrink_start_child(false)
            .resize_start_child(false)
            .position(300)
            .vexpand(true)
            .build();
        root.append(&paned);
        let v = View {
            here,
            forum,
            drawn_forums: None,
            new_topic,
            next_unread,
            mark_read,
            bookmark,
            tree,
            description,
            notice,
            topics,
            topic_ids,
            drawn_topics: None,
            right,
            topic_box,
            topic_title,
            topic_buttons,
            drawn_buttons: None,
            messages,
            messages_scroll,
            shown: Vec::new(),
            drawn_messages: None,
            compose_box,
            heading,
            title_label,
            title,
            to_label,
            to,
            send,
            sending,
            editor: None,
        };
        (v, root.upcast())
    }

    pub fn refresh(&mut self, f: &mut ForumWin, env: &mut Env) {
        self.top(f);
        self.topic_list(f);
        let busy = f.compose.is_some();
        let answering = f
            .compose
            .as_ref()
            .is_some_and(|c| !matches!(c.what, Writing::NewTopic { .. }));
        // A reply or a change shows the topic above the editor, to read
        // while writing (#58); its buttons wait until the editor closes.
        let show_topic = !busy || (answering && f.topic.is_some());
        let opening = !self.compose_box.is_visible() && busy;
        self.topic_box.set_visible(show_topic);
        self.compose_box.set_visible(busy);
        if opening && show_topic {
            let h = self.right.height();
            self.right.set_position((h as f32 * 0.4) as i32);
        }
        self.topic(f, busy, env);
        self.compose(f, env);
    }

    fn top(&mut self, f: &ForumWin) {
        let facts = format!(
            "{:?}",
            f.forums
                .iter()
                .map(|c| (c.id, &c.title, c.unread))
                .collect::<Vec<_>>()
        );
        if self.drawn_forums.as_ref() != Some(&facts) {
            let menu = gio::Menu::new();
            for c in &f.forums {
                let item = gio::MenuItem::new(
                    Some(&title_with_unread(&c.title, c.unread).replace('_', "__")),
                    None,
                );
                item.set_action_and_target_value(Some("forum.conference"), Some(&c.id.to_variant()));
                menu.append_item(&item);
            }
            self.forum.set_menu_model(Some(&menu));
            self.drawn_forums = Some(facts);
        }
        let current = f.forum.as_ref().map_or("Choose a forum".to_string(), |c| {
            title_with_unread(&c.title, c.unread)
        });
        if self.forum.label().as_deref() != Some(current.as_str()) {
            self.forum.set_label(&current);
        }
        let chosen = f.forum.is_some();
        let busy = f.compose.is_some();
        self.new_topic
            .set_sensitive(chosen && f.rights.add_topic && !busy);
        self.next_unread.set_sensitive(chosen && !busy);
        self.mark_read.set_sensitive(chosen && !busy);
        self.bookmark.set(
            f.forum
                .as_ref()
                .map(|c| thea_proto::bookmarks::Place::Forum(c.id)),
        );
        if self.tree.is_active() != f.tree {
            self.tree.set_active(f.tree);
        }
        let description = f.forum.as_ref().map_or("", |c| c.description.as_str());
        gtk_ui::set_label(&self.description, description);
        self.description.set_visible(!description.is_empty());
        match &f.notice {
            Some((text, bad)) => {
                gtk_ui::set_label(&self.notice, text);
                self.notice
                    .set_css_classes(if *bad { &["error"] } else { &["dim-label"] });
                self.notice.set_visible(true);
            }
            None => self.notice.set_visible(false),
        }
    }

    fn topic_list(&mut self, f: &ForumWin) {
        let open = f.topic.as_ref().map(|t| t.info.id);
        let facts = format!("{:?} {:?}", f.topics, f.forum.is_some());
        if self.drawn_topics.as_ref() != Some(&facts) {
            self.topics.remove_all();
            let mut ids = self.topic_ids.borrow_mut();
            ids.clear();
            if f.topics.is_empty() {
                let words = if f.forum.is_some() {
                    "No topics yet."
                } else {
                    "Opening\u{2026}"
                };
                let l = label(words, &["dim-label"]);
                pad(&l, 8);
                self.topics.append(&l);
                if let Some(r) = self.topics.row_at_index(0) {
                    r.set_activatable(false);
                    r.set_selectable(false);
                }
            }
            for t in &f.topics {
                let b = column(2);
                pad(&b, 6);
                let title = label(&t.title, if t.unread > 0 { &["heading"] } else { &[] });
                b.append(&title);
                let mut marks = Vec::new();
                if t.sticky {
                    marks.push("pinned");
                }
                if t.locked {
                    marks.push("locked");
                }
                let mut words = format!(
                    "{} \u{b7} {} \u{b7} {}",
                    t.started_by,
                    plural(t.messages, "message"),
                    crate::ago(Some(t.last_post_at))
                );
                if t.unread > 0 {
                    words.push_str(&format!(" \u{b7} {} new", t.unread));
                }
                if !marks.is_empty() {
                    words.push_str(&format!(" \u{b7} {}", marks.join(", ")));
                }
                b.append(&label(&words, &["dim-label", "caption"]));
                self.topics.append(&b);
                ids.push(t.id);
            }
            self.drawn_topics = Some(facts);
        }
        let at = open.and_then(|id| self.topic_ids.borrow().iter().position(|t| *t == id));
        let row = at.and_then(|i| self.topics.row_at_index(i as i32));
        if self.topics.selected_row() != row {
            self.topics.select_row(row.as_ref());
        }
    }

    fn topic(&mut self, f: &mut ForumWin, busy: bool, env: &mut Env) {
        let forums: Vec<(i64, String)> = f.forums.iter().map(|c| (c.id, c.title.clone())).collect();
        let Some(view) = &mut f.topic else {
            gtk_ui::set_label(&self.topic_title, "Choose a topic, or press Next unread.");
            self.topic_title.set_css_classes(&["dim-label"]);
            gtk_ui::empty(&self.topic_buttons);
            self.drawn_buttons = None;
            gtk_ui::empty(&self.messages);
            self.shown.clear();
            self.drawn_messages = None;
            return;
        };
        let info = &view.info;
        let title = if info.locked {
            format!("{} (locked)", info.title)
        } else {
            info.title.clone()
        };
        gtk_ui::set_label(&self.topic_title, &title);
        self.topic_title.set_css_classes(&["title-4"]);
        let facts = format!(
            "{busy} {:?} {} {} {} {:?}",
            view.rights, info.id, info.locked, info.sticky, forums
        );
        if self.drawn_buttons.as_ref() != Some(&facts) {
            gtk_ui::empty(&self.topic_buttons);
            if !busy {
                self.topic_buttons(view, &forums);
            }
            self.drawn_buttons = Some(facts);
        }
        let want = (view.shown, f.tree, busy);
        if self.drawn_messages != Some(want) {
            self.messages(view, f.tree, busy);
            self.drawn_messages = Some(want);
        }
        for s in &mut self.shown {
            if let (Some(area), Some(m)) = (&mut s.area, view.messages.get(s.message))
                && let Ok(b) = &m.body
            {
                area.refresh(b.id, &b.doc, &b.pictures, env.renderer, env.assets);
            }
        }
        // The message Search found: brought into view once.
        if let Some(id) = view.jump.take()
            && let Some(s) = self.shown.iter().find(|s| view.messages[s.message].info.id == id)
        {
            let (target, scroll) = (s.widget.clone(), self.messages_scroll.clone());
            let column = self.messages.clone();
            target.add_tick_callback(move |w, _| {
                if w.height() == 0 {
                    return glib::ControlFlow::Continue;
                }
                if let Some(p) = w.compute_point(&column, &gtk::graphene::Point::new(0.0, 0.0)) {
                    scroll.vadjustment().set_value(f64::from(p.y()));
                }
                glib::ControlFlow::Break
            });
        }
    }

    fn topic_buttons(&self, view: &TopicView, forums: &[(i64, String)]) {
        let (info, rights, here) = (&view.info, view.rights, &self.here);
        let reply = {
            let here = here.clone();
            tool(
                "mail-reply-sender-symbolic",
                "Reply",
                "Reply to the topic",
                move || here.run(|f| f.reply(None, false)),
            )
        };
        reply.set_sensitive(rights.write);
        self.topic_buttons.append(&reply);
        self.topic_buttons.append(&crate::bookmarks::MarkButton::fixed(
            "Bookmark this topic",
            "Keep the topic in your bookmarks",
            thea_proto::bookmarks::Place::Topic(info.id),
        ));
        if !rights.moderate {
            return;
        }
        self.topic_buttons
            .append(&gtk::Separator::new(gtk::Orientation::Vertical));
        let locked = info.locked;
        let here2 = here.clone();
        self.topic_buttons.append(&if locked {
            tool(
                "changes-allow-symbolic",
                "Unlock",
                "Let members reply again",
                move || here2.run(|f| f.moderate(TopicChange::Lock(false))),
            )
        } else {
            tool("changes-prevent-symbolic", "Lock", "No more replies", move || {
                here2.run(|f| f.moderate(TopicChange::Lock(true)))
            })
        });
        let sticky = info.sticky;
        let here2 = here.clone();
        let (icon, name) = if sticky {
            ("thea-unpin-symbolic", "Unpin")
        } else {
            ("thea-pin-symbolic", "Pin to the top")
        };
        self.topic_buttons.append(&tool(icon, name, "", move || {
            here2.run(|f| f.moderate(TopicChange::Sticky(!sticky)))
        }));
        let (here2, now) = (here.clone(), info.title.clone());
        let area = self.topic_buttons.downgrade();
        self.topic_buttons.append(&tool(
            "thea-rename-symbolic",
            "Rename",
            "Give the topic a new title",
            move || {
                let parent = area
                    .upgrade()
                    .and_then(|w| w.root())
                    .and_downcast::<gtk::Window>();
                rename_dialog(parent.as_ref(), &now, here2.clone());
            },
        ));
        let menu = gio::Menu::new();
        for (id, title) in forums.iter().filter(|(id, _)| *id != info.forum) {
            let item = gio::MenuItem::new(Some(&title.replace('_', "__")), None);
            item.set_action_and_target_value(Some("forum.move"), Some(&id.to_variant()));
            menu.append_item(&item);
        }
        let move_to = thea_icons::menu(
            "thea-move-to-symbolic",
            "Move to",
            "Move the topic to another forum",
            menu.upcast_ref(),
        );
        move_to.set_sensitive(menu.n_items() > 0);
        self.topic_buttons.append(&move_to);
    }

    /// Makes the topic's messages again.
    fn messages(&mut self, view: &TopicView, tree: bool, busy: bool) {
        gtk_ui::empty(&self.messages);
        self.shown.clear();
        let rights = view.rights;
        for i in order(&view.messages, tree) {
            let m = &view.messages[i];
            let b = column(4);
            b.set_margin_top(6);
            b.set_margin_bottom(6);
            if tree {
                b.set_margin_start((m.depth.min(8) * 18) as i32);
            }
            let head = row(8);
            let mut words = m.info.author.clone();
            if let Some(to) = &m.info.to {
                words.push_str(&format!(" to {to}"));
            }
            words.push_str(&format!(" \u{b7} {}", crate::ago(Some(m.info.created_at))));
            if m.info.edited_at.is_some() {
                words.push_str(" \u{b7} changed");
            }
            head.append(&line(&words, &["heading"]));
            if m.info.new {
                head.append(&label("new", &["accent"]));
            }
            b.append(&head);
            let area = match &m.body {
                Ok(_) => {
                    let area = DocArea::new(Theme {
                        size: 16.0,
                        ..Theme::default()
                    });
                    b.append(&area.widget);
                    Some(area)
                }
                Err(why) => {
                    b.append(&label(why, &["dim-label"]));
                    None
                }
            };
            if !busy {
                let actions = row(6);
                let alive = !m.info.deleted;
                let id = m.info.id;
                let here = self.here.clone();
                let reply = tool(
                    "mail-reply-sender-symbolic",
                    "Reply",
                    "Reply to this message",
                    move || here.run(|f| f.reply(Some(id), false)),
                );
                reply.set_sensitive(rights.write && alive);
                actions.append(&reply);
                let here = self.here.clone();
                let quote = tool(
                    "thea-quote-symbolic",
                    "Quote",
                    "Reply with this message's words quoted",
                    move || here.run(|f| f.reply(Some(id), true)),
                );
                quote.set_sensitive(rights.write && alive && m.body.is_ok());
                actions.append(&quote);
                if alive {
                    actions.append(&crate::bookmarks::MarkButton::fixed(
                        "Bookmark this message",
                        "Keep this one message in your bookmarks",
                        thea_proto::bookmarks::Place::Message(id),
                    ));
                }
                if m.info.editable && m.body.is_ok() {
                    let here = self.here.clone();
                    actions.append(&tool(
                        "document-edit-symbolic",
                        "Change",
                        "Change what you wrote",
                        move || here.run(|f| f.change(id)),
                    ));
                }
                if m.info.deletable {
                    let here = self.here.clone();
                    let column = self.messages.downgrade();
                    let delete = tool(
                        "user-trash-symbolic",
                        "Delete",
                        "Delete this message",
                        move || {
                            let parent = column
                                .upgrade()
                                .and_then(|w| w.root())
                                .and_downcast::<gtk::Window>();
                            delete_dialog(parent.as_ref(), id, here.clone());
                        },
                    );
                    delete.add_css_class("destructive-action");
                    actions.append(&delete);
                }
                b.append(&actions);
            }
            // The message Search found stays marked while the topic is open.
            let widget: gtk::Widget = if view.mark == Some(m.info.id) {
                found_style();
                let frame = gtk::Frame::new(None);
                frame.add_css_class("view");
                frame.add_css_class("retro-found");
                pad(&b, 6);
                frame.set_child(Some(&b));
                frame.upcast()
            } else {
                b.upcast()
            };
            self.messages.append(&widget);
            self.messages
                .append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            self.shown.push(Shown {
                message: i,
                area,
                widget,
            });
        }
    }

    fn compose(&mut self, f: &mut ForumWin, env: &mut Env) {
        let ready = f.ready();
        let topic_title = f.topic.as_ref().map(|t| t.info.title.clone()).unwrap_or_default();
        let Some(c) = &mut f.compose else {
            if let Some((_, v)) = self.editor.take() {
                self.compose_box.remove(&v.widget);
            }
            return;
        };
        let fresh = self.editor.as_ref().map(|e| e.0) != Some(c.seq);
        if fresh {
            if let Some((_, v)) = self.editor.take() {
                self.compose_box.remove(&v.widget);
            }
            let v = EditorView::new(self.here.part(|f| f.compose.as_mut().map(|c| &mut c.editor)));
            v.widget.set_vexpand(true);
            self.compose_box.append(&v.widget);
            self.editor = Some((c.seq, v));
            gtk_ui::set_text(&self.title, "");
            gtk_ui::set_text(&self.to, "");
        }
        let heading = match c.what {
            Writing::NewTopic { .. } => "New topic".to_string(),
            Writing::Reply { .. } => format!("Reply to \u{201c}{topic_title}\u{201d}"),
            Writing::Edit { .. } => "Change your message".to_string(),
        };
        gtk_ui::set_label(&self.heading, &heading);
        let new = matches!(c.what, Writing::NewTopic { .. });
        let edit = matches!(c.what, Writing::Edit { .. });
        self.title_label.set_visible(new);
        self.title.set_visible(new);
        self.to_label.set_visible(!edit);
        self.to.set_visible(!edit);
        gtk_ui::set_text(&self.title, &c.title);
        gtk_ui::set_text(&self.to, &c.to);
        self.send.set_sensitive(ready);
        self.sending.set_visible(c.sent);
        if let Some((_, v)) = &mut self.editor {
            v.refresh(&mut c.editor, env);
        }
        // A new topic starts with its title (after the editor took the
        // keyboard on its first showing).
        if fresh && new {
            self.title.grab_focus();
        }
    }
}

/// "Delete this message?"
fn delete_dialog(parent: Option<&gtk::Window>, message: i64, here: Here<ForumWin>) {
    let body = column(8);
    pad(&body, 18);
    body.append(&label("Delete this message?", &["title-4"]));
    body.append(&label("Its words go for good; replies to it stay.", &[]));
    let holder: Rc<RefCell<Option<gtk::Window>>> = Rc::default();
    let close = {
        let holder = holder.clone();
        move || {
            if let Some(w) = holder.borrow_mut().take() {
                w.destroy();
            }
        }
    };
    let delete = {
        let close = close.clone();
        worded("user-trash-symbolic", "Delete", "", move || {
            here.run(|f| f.ask(ForumAsk::Delete { message }));
            close();
        })
    };
    delete.add_css_class("destructive-action");
    let keep = worded("window-close-symbolic", "Keep it", "", close.clone());
    body.append(&buttons(vec![keep.clone(), delete]));
    let w = modal(parent, "Delete this message?", &body, close);
    keep.grab_focus();
    *holder.borrow_mut() = Some(w);
}

/// "Rename the topic"
fn rename_dialog(parent: Option<&gtk::Window>, now: &str, here: Here<ForumWin>) {
    let body = column(8);
    pad(&body, 18);
    body.set_width_request(380);
    body.append(&label("Rename the topic", &["title-4"]));
    let entry = gtk::Entry::builder().text(now).max_length(100).build();
    body.append(&entry);
    let holder: Rc<RefCell<Option<gtk::Window>>> = Rc::default();
    let close = {
        let holder = holder.clone();
        move || {
            if let Some(w) = holder.borrow_mut().take() {
                w.destroy();
            }
        }
    };
    let rename = {
        let (close, entry) = (close.clone(), entry.clone());
        worded("thea-rename-symbolic", "Rename", "", move || {
            let title = entry.text().trim().to_string();
            if title.is_empty() {
                return;
            }
            here.run(|f| f.moderate(TopicChange::Rename(title)));
            close();
        })
    };
    rename.add_css_class("suggested-action");
    {
        let rename = rename.clone();
        entry.connect_changed(move |e| rename.set_sensitive(!e.text().trim().is_empty()));
    }
    {
        let rename = rename.clone();
        entry.connect_activate(move |_| {
            if rename.is_sensitive() {
                rename.emit_clicked();
            }
        });
    }
    let cancel = worded("window-close-symbolic", "Cancel", "", close.clone());
    body.append(&buttons(vec![cancel, rename]));
    let w = modal(parent, "Rename the topic", &body, close);
    entry.grab_focus();
    *holder.borrow_mut() = Some(w);
}

fn title_with_unread(title: &str, unread: u32) -> String {
    if unread > 0 {
        format!("{title} ({unread} new)")
    } else {
        title.to_string()
    }
}

fn plural(n: u32, word: &str) -> String {
    if n == 1 {
        format!("1 {word}")
    } else {
        format!("{n} {word}s")
    }
}

/// How deep each message sits in the reply tree.
fn depths(messages: &[MessageInfo]) -> BTreeMap<i64, usize> {
    let mut out = BTreeMap::new();
    for m in messages {
        // Parents come first (ids rise), so a parent's depth is known.
        let d = m
            .parent
            .and_then(|p| out.get(&p).copied())
            .map_or(0, |d: usize| d + 1);
        out.insert(m.id, d);
    }
    out
}

/// The order to show messages in: by time, or each followed by its replies.
fn order(messages: &[Message], tree: bool) -> Vec<usize> {
    if !tree {
        return (0..messages.len()).collect();
    }
    let index: BTreeMap<i64, usize> = messages.iter().enumerate().map(|(i, m)| (m.info.id, i)).collect();
    let mut children: BTreeMap<Option<i64>, Vec<usize>> = BTreeMap::new();
    for (i, m) in messages.iter().enumerate() {
        // A reply whose parent is not here hangs from the top.
        let parent = m.info.parent.filter(|p| index.contains_key(p));
        children.entry(parent).or_default().push(i);
    }
    let mut out = Vec::new();
    let mut stack: Vec<usize> = children.get(&None).cloned().unwrap_or_default();
    stack.reverse();
    while let Some(i) = stack.pop() {
        out.push(i);
        if let Some(kids) = children.get(&Some(messages[i].info.id)) {
            stack.extend(kids.iter().rev());
        }
    }
    out
}

/// The yellow frame around the message Search found (T9).
fn found_style() {
    thread_local!(static DONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    if DONE.with(|d| d.replace(true)) {
        return;
    }
    let provider = gtk::CssProvider::new();
    provider.load_from_string(
        "frame.retro-found { border: 3px solid #e5a50a; border-radius: 6px; \
                             background: alpha(#f6d32d, 0.18); }\n",
    );
    if let Some(d) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&d, &provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(id: i64, parent: Option<i64>) -> MessageInfo {
        MessageInfo {
            id,
            parent,
            author: "Sam".into(),
            to: None,
            body: Vec::new(),
            created_at: 0,
            edited_at: None,
            deleted: false,
            new: false,
            editable: false,
            deletable: false,
        }
    }

    #[test]
    fn replies_sit_under_what_they_answer() {
        // 1 ← 2 ← 4, 1 ← 3, and 5 answering a message no longer listed.
        let infos = vec![
            msg(1, None),
            msg(2, Some(1)),
            msg(3, Some(1)),
            msg(4, Some(2)),
            msg(5, Some(99)),
        ];
        let d = depths(&infos);
        assert_eq!((d[&1], d[&2], d[&3], d[&4], d[&5]), (0, 1, 1, 2, 0));
        let messages: Vec<Message> = infos
            .into_iter()
            .map(|info| Message {
                info,
                body: Err(String::new()),
                depth: 0,
            })
            .collect();
        let ids = |o: Vec<usize>| o.into_iter().map(|i| messages[i].info.id).collect::<Vec<_>>();
        assert_eq!(ids(order(&messages, false)), [1, 2, 3, 4, 5]);
        assert_eq!(ids(order(&messages, true)), [1, 2, 4, 3, 5]);
    }
}
