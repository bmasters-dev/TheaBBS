//! Chat windows (M4 step 4.6): a room's lines, who is in it, and a
//! spell-checked line to type in. [`SpellLine`] is shared with private
//! chat (4.9).

use crate::editor::Env;
use crate::gtk_ui::Here;
use gtk::prelude::*;
use gtk4 as gtk;
use std::ops::Range;
use thea_proto::chat::{ChatAsk, ChatLine, ChatNews, LineKind, MAX_LINE};

/// Lines kept in a window; older ones scroll away for good.
const KEEP: usize = 1000;

/// A one-line text field whose misspelled words are underlined in red,
/// with fixes on a right click (D-42).
#[derive(Debug, Default)]
pub struct SpellLine {
    pub text: String,
}

/// The word around byte `at`, from the misspelled ranges.
fn word_at(wrong: &[Range<usize>], at: usize) -> Option<Range<usize>> {
    wrong.iter().find(|r| r.start <= at && at <= r.end).cloned()
}

/// One chat room's window.
#[derive(Debug, Default)]
pub struct ChatWin {
    title: String,
    topic: String,
    people: Vec<String>,
    lines: Vec<ChatLine>,
    logged: bool,
    input: SpellLine,
    /// Scroll to the newest line on the next frame.
    stick: bool,
    /// What the window asks the board, sent after drawing.
    pub outbox: Vec<ChatAsk>,
    /// Lines sent and not yet heard back, oldest first: a refusal is for
    /// the oldest, which goes back in the box (T18).
    sent: std::collections::VecDeque<String>,
}

/// A line that looks like a command but is not one ("/me" alone,
/// "/nick"): said to the member instead of sent to the room.
pub(crate) fn not_a_command(typed: &str) -> Option<&'static str> {
    let t = typed.trim();
    let me = t.strip_prefix("/me ").is_some_and(|rest| !rest.trim().is_empty());
    (t.starts_with('/') && !me)
        .then_some("Not sent: the only command is /me, as in \u{201c}/me waves\u{201d}.")
}

/// A line from the terminal itself, not the board or a person.
pub(crate) fn own_note(text: &str) -> ChatLine {
    ChatLine {
        at: jiff::Timestamp::now().as_second(),
        from: String::new(),
        kind: LineKind::Board,
        text: text.into(),
    }
}

/// "14:05" in the member's local time.
fn clock(at: i64) -> String {
    jiff::Timestamp::from_second(at)
        .map(|t| {
            t.to_zoned_datetime(jiff::tz::TimeZone::system())
                .strftime("%H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

impl ChatWin {
    pub fn news(&mut self, n: ChatNews) {
        match n {
            ChatNews::Room {
                title,
                topic,
                people,
                backlog,
                logged,
            } => {
                self.title = title;
                self.topic = topic;
                self.people = people;
                self.logged = logged;
                // On resuming, keep what was already here.
                if self.lines.is_empty() {
                    self.lines = backlog;
                }
            }
            ChatNews::Line(l) => {
                // Refused for coming too fast: the line goes back in the
                // box, unless something new is typed there (#75).
                if l.kind == LineKind::Board && l.text.ends_with(thea_proto::chat::NOT_SENT) {
                    if let Some(line) = self.sent.pop_front()
                        && self.input.text.is_empty()
                    {
                        self.input.text = line;
                    }
                } else if let Some(i) = self.sent.iter().position(|s| {
                    s.trim() == l.text.trim()
                        || s.trim()
                            .strip_prefix("/me ")
                            .is_some_and(|r| l.text.contains(r.trim()))
                }) {
                    // Heard back: it and any before it are settled.
                    self.sent.drain(..=i);
                }
                self.lines.push(l);
                if self.lines.len() > KEEP {
                    self.lines.drain(..self.lines.len() - KEEP);
                }
            }
            ChatNews::People(p) => self.people = p,
        }
        self.stick = true;
    }

    /// Send what is typed (or say why not).
    fn send_typed(&mut self) {
        if self.input.text.trim().is_empty() {
            return;
        }
        if let Some(why) = not_a_command(&self.input.text) {
            self.lines.push(own_note(why));
            self.stick = true;
        } else {
            let line = std::mem::take(&mut self.input.text);
            self.sent.push_back(line.clone());
            if self.sent.len() > 20 {
                self.sent.pop_front();
            }
            self.outbox.push(ChatAsk::Say(line));
            crate::gtk_ui::act_later(|a| a.spell.checker.forget_ignored());
        }
    }
}

// ----- the windows (GTK4) -------------------------------------------------------

/// A line from a chat as Pango markup: the time, then who said what.
fn markup(l: &ChatLine) -> String {
    use gtk::glib::markup_escape_text as esc;
    let time = format!("<span alpha=\"55%\">{}</span>  ", esc(&clock(l.at)));
    let rest = match l.kind {
        LineKind::Said => format!("<b>{}:</b> {}", esc(&l.from), esc(&l.text)),
        LineKind::Action => format!("<i>* {} {}</i>", esc(&l.from), esc(&l.text)),
        LineKind::Joined | LineKind::Left => format!("<span alpha=\"55%\">{}</span>", esc(&l.text)),
        LineKind::Board => format!("<span foreground=\"#c87800\">{}</span>", esc(&l.text)),
    };
    time + &rest
}

/// A chat's lines, scrolled to the newest as they come (unless the
/// member scrolled up to read).
#[derive(Debug)]
pub struct Lines {
    pub scroll: gtk::ScrolledWindow,
    list: gtk::Box,
    /// How many lines are shown, and the first one (to tell when the
    /// list was cut or replaced rather than added to).
    drawn: usize,
    first: Option<(i64, String)>,
}

impl Lines {
    pub fn new() -> Lines {
        let list = crate::gtk_ui::column(2);
        crate::gtk_ui::pad(&list, 6);
        let scroll = gtk::ScrolledWindow::builder()
            .child(&list)
            .vexpand(true)
            .hexpand(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();
        Lines {
            scroll,
            list,
            drawn: 0,
            first: None,
        }
    }

    pub fn refresh(&mut self, lines: &[ChatLine], stick: bool) {
        let first = lines.first().map(|l| (l.at, l.text.clone()));
        let added = first == self.first && lines.len() >= self.drawn;
        if added && lines.len() == self.drawn && !stick {
            return;
        }
        let adj = self.scroll.vadjustment();
        let at_bottom = adj.value() + adj.page_size() >= adj.upper() - 4.0;
        if !added {
            crate::gtk_ui::empty(&self.list);
            self.drawn = 0;
        }
        for l in &lines[self.drawn..] {
            let w = gtk::Label::builder()
                .xalign(0.0)
                .wrap(true)
                .wrap_mode(gtk::pango::WrapMode::WordChar)
                .selectable(true)
                .use_markup(true)
                .label(markup(l))
                .build();
            self.list.append(&w);
        }
        self.drawn = lines.len();
        self.first = first;
        if stick || at_bottom {
            // Once the new lines have their size.
            self.scroll.add_tick_callback(|sw, _| {
                let adj = sw.vadjustment();
                adj.set_value(adj.upper() - adj.page_size());
                gtk::glib::ControlFlow::Break
            });
        }
    }
}

/// A one-line text field whose misspelled words are underlined in red,
/// with fixes on a right click (D-42).
#[derive(Debug)]
pub struct SpellEntry {
    pub entry: gtk::Entry,
    /// The text and spelling version last checked.
    checked: Option<(String, u64)>,
    /// The misspelled words, as byte ranges, for the right click.
    wrong: std::rc::Rc<std::cell::RefCell<Vec<Range<usize>>>>,
}

impl SpellEntry {
    /// `on_change` hears the text as it is typed; `on_enter` hears Enter.
    pub fn new(
        hint: &str,
        on_change: impl Fn(String) + 'static,
        on_enter: impl Fn() + 'static,
    ) -> SpellEntry {
        let entry = gtk::Entry::builder()
            .placeholder_text(hint)
            .max_length(MAX_LINE as i32)
            .hexpand(true)
            .build();
        entry.connect_changed(move |e| {
            // A line pasted past the limit is cut: say so, not silently (T18).
            let full = e.text().chars().count() >= MAX_LINE;
            let icon = full.then_some("dialog-warning-symbolic");
            if e.secondary_icon_name().as_deref() != icon {
                e.set_secondary_icon_name(icon);
                e.set_secondary_icon_tooltip_text(
                    full.then(|| {
                        format!("A line holds at most {MAX_LINE} characters: the rest was left out.")
                    })
                    .as_deref(),
                );
            }
            on_change(e.text().to_string());
        });
        entry.connect_activate(move |_| on_enter());
        let wrong: std::rc::Rc<std::cell::RefCell<Vec<Range<usize>>>> = Default::default();
        // Fixes for the word under a right click, added to the entry's own menu.
        let actions = gtk::gio::SimpleActionGroup::new();
        {
            let fix = gtk::gio::SimpleAction::new("fix", Some(gtk::glib::VariantTy::STRING));
            let e = entry.clone();
            fix.connect_activate(move |_, v| {
                let Some(v) = v.and_then(|v| v.get::<String>()) else {
                    return;
                };
                let mut parts = v.splitn(3, ' ');
                let (Some(start), Some(end), Some(word)) = (parts.next(), parts.next(), parts.next()) else {
                    return;
                };
                let (Ok(start), Ok(end)) = (start.parse::<usize>(), end.parse::<usize>()) else {
                    return;
                };
                let mut text = e.text().to_string();
                if text.get(start..end).is_none() {
                    return;
                }
                text.replace_range(start..end, word);
                let caret = text[..start + word.len()].chars().count();
                e.set_text(&text);
                e.set_position(caret as i32);
                e.grab_focus();
            });
            actions.add_action(&fix);
            for (name, f) in [
                (
                    "add",
                    (|a: &mut crate::App, w: &str| a.spell.add(w)) as fn(&mut crate::App, &str),
                ),
                ("ignore", |a: &mut crate::App, w: &str| a.spell.ignore(w)),
            ] {
                let act = gtk::gio::SimpleAction::new(name, Some(gtk::glib::VariantTy::STRING));
                act.connect_activate(move |_, v| {
                    if let Some(w) = v.and_then(|v| v.get::<String>()) {
                        crate::gtk_ui::act(|a| f(a, &w));
                    }
                });
                actions.add_action(&act);
            }
        }
        entry.insert_action_group("spell", Some(&actions));
        {
            let right = gtk::GestureClick::builder().button(3).build();
            right.set_propagation_phase(gtk::PropagationPhase::Capture);
            let wrong = wrong.clone();
            right.connect_pressed(move |g, _, x, _| {
                let Some(e) = g.widget().and_downcast::<gtk::Entry>() else {
                    return;
                };
                e.set_extra_menu(spell_menu(&e, x, &wrong.borrow()).as_ref());
            });
            entry.add_controller(right);
        }
        SpellEntry {
            entry,
            checked: None,
            wrong,
        }
    }

    /// Shows `text` (when the window changed it, after sending) and
    /// underlines its misspelled words.
    pub fn refresh(&mut self, text: &str, spell: &crate::spell::Spell) {
        crate::gtk_ui::set_text(&self.entry, text);
        let now = (text.to_string(), spell.version);
        if self.checked.as_ref() == Some(&now) {
            return;
        }
        let wrong = spell.check(text);
        let attrs = gtk::pango::AttrList::new();
        for r in &wrong {
            let mut u = gtk::pango::AttrInt::new_underline(gtk::pango::Underline::Error);
            u.set_start_index(r.start as u32);
            u.set_end_index(r.end as u32);
            attrs.insert(u);
            let mut c = gtk::pango::AttrColor::new_underline_color(0xdcdc, 0x2828, 0x2828);
            c.set_start_index(r.start as u32);
            c.set_end_index(r.end as u32);
            attrs.insert(c);
        }
        self.entry.set_attributes(&attrs);
        *self.wrong.borrow_mut() = wrong;
        self.checked = Some(now);
    }
}

/// The menu for a right click at `x`: fixes for the misspelled word
/// there, or nothing.
fn spell_menu(e: &gtk::Entry, x: f64, wrong: &[Range<usize>]) -> Option<gtk::gio::Menu> {
    let text = e.text().to_string();
    // Where the click falls in the text, measured as the entry lays it out.
    let layout = e.create_pango_layout(Some(&text));
    let inner = e.first_child()?;
    let offset = inner.compute_point(e, &gtk::graphene::Point::new(0.0, 0.0))?.x();
    let px = ((x - f64::from(offset)) * f64::from(gtk::pango::SCALE)) as i32;
    let (_, index, _) = layout.xy_to_index(px, 0);
    let w = word_at(wrong, index.max(0) as usize)?;
    let word = text.get(w.clone())?.to_string();
    let mut suggestions = Vec::new();
    crate::gtk_ui::act(|a| suggestions = a.spell.checker.suggest(&word, 6));
    let menu = gtk::gio::Menu::new();
    let fixes = gtk::gio::Menu::new();
    if suggestions.is_empty() {
        fixes.append(Some("No suggestions"), Some("spell.none"));
    }
    for s in suggestions {
        let item = gtk::gio::MenuItem::new(Some(&s.replace('_', "__")), None);
        item.set_action_and_target_value(
            Some("spell.fix"),
            Some(&format!("{} {} {s}", w.start, w.end).to_variant()),
        );
        fixes.append_item(&item);
    }
    menu.append_section(None, &fixes);
    let own = gtk::gio::Menu::new();
    let add = gtk::gio::MenuItem::new(
        Some(&format!("Add \u{201c}{word}\u{201d} to my dictionary")),
        None,
    );
    add.set_action_and_target_value(Some("spell.add"), Some(&word.to_variant()));
    own.append_item(&add);
    let ignore = gtk::gio::MenuItem::new(Some("Ignore in this chat"), None);
    ignore.set_action_and_target_value(Some("spell.ignore"), Some(&word.to_variant()));
    own.append_item(&ignore);
    menu.append_section(None, &own);
    Some(menu)
}

/// A chat room's window.
#[derive(Debug)]
pub struct View {
    title: gtk::Label,
    topic: gtk::Label,
    logged: gtk::Label,
    lines: Lines,
    people_head: gtk::Label,
    people: gtk::Box,
    drawn_people: Vec<String>,
    input: SpellEntry,
    /// Bookmarks the room (D-118).
    mark: gtk::Button,
}

impl View {
    pub fn new(here: Here<ChatWin>, channel: u32) -> (View, gtk::Widget) {
        use crate::gtk_ui::{column, label, line, pad, row, tool};
        let root = column(6);
        pad(&root, 10);
        let top = row(8);
        let title = line("", &["heading"]);
        let topic = line("", &[]);
        topic.set_hexpand(true);
        let logged = label("This room keeps a log", &["dim-label"]);
        top.append(&title);
        top.append(&topic);
        top.append(&logged);
        let mark =
            crate::bookmarks::window_button(channel, "Bookmark this room", "Keep the room in your bookmarks");
        top.append(&mark);
        root.append(&top);
        root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let lines = Lines::new();
        let side = column(4);
        pad(&side, 6);
        let people_head = label("", &["heading"]);
        side.append(&people_head);
        let people = column(2);
        side.append(
            &gtk::ScrolledWindow::builder()
                .child(&people)
                .vexpand(true)
                .hscrollbar_policy(gtk::PolicyType::Never)
                .build(),
        );
        let paned = gtk::Paned::builder()
            .orientation(gtk::Orientation::Horizontal)
            .start_child(&lines.scroll)
            .end_child(&side)
            .resize_end_child(false)
            .shrink_end_child(false)
            .vexpand(true)
            .build();
        side.set_width_request(150);
        root.append(&paned);
        let bottom = row(8);
        let send = {
            let here = here.clone();
            tool("mail-send-symbolic", "Send", "Or press Enter", move || {
                here.run(ChatWin::send_typed)
            })
        };
        bottom.append(&send);
        let input = {
            let (h1, h2) = (here.clone(), here.clone());
            SpellEntry::new(
                "Type here; /me for an action, @username to mention",
                move |t| h1.run(|c| c.input.text = t),
                move || h2.run(ChatWin::send_typed),
            )
        };
        bottom.append(&input.entry);
        root.append(&bottom);
        input.entry.grab_focus();
        let v = View {
            title,
            topic,
            logged,
            lines,
            people_head,
            people,
            drawn_people: Vec::new(),
            input,
            mark,
        };
        (v, root.upcast())
    }

    pub fn refresh(&mut self, c: &mut ChatWin, env: &mut Env) {
        let show = crate::bookmarks::available();
        if self.mark.is_visible() != show {
            self.mark.set_visible(show);
        }
        crate::gtk_ui::set_label(&self.title, &c.title);
        let topic = if c.topic.is_empty() {
            String::new()
        } else {
            format!("\u{2014} {}", c.topic)
        };
        crate::gtk_ui::set_label(&self.topic, &topic);
        self.logged.set_visible(c.logged);
        self.lines.refresh(&c.lines, std::mem::take(&mut c.stick));
        if self.drawn_people != c.people {
            crate::gtk_ui::empty(&self.people);
            for p in &c.people {
                self.people.append(&crate::gtk_ui::label(p, &[]));
            }
            self.drawn_people = c.people.clone();
        }
        crate::gtk_ui::set_label(&self.people_head, &format!("Here ({})", c.people.len()));
        self.input.refresh(&c.input.text, env.spell);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_word_under_a_click() {
        let wrong = vec![4..7, 10..14];
        assert_eq!(word_at(&wrong, 5), Some(4..7));
        assert_eq!(word_at(&wrong, 7), Some(4..7));
        assert_eq!(word_at(&wrong, 8), None);
    }
}

#[cfg(test)]
mod commands {
    use super::not_a_command;

    #[test]
    fn only_me_is_a_command() {
        assert!(not_a_command("/me waves").is_none());
        assert!(not_a_command("hello /me").is_none());
        assert!(not_a_command("/me").is_some(), "nothing to do");
        assert!(not_a_command("/me   ").is_some());
        assert!(not_a_command("/nick Bob").is_some());
    }
}
