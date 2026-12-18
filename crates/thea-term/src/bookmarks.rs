//! The bookmarks sidebar (D-118): on the left of the main window, the
//! member's bookmarks on this board, in their categories, accordion style.
//! The board keeps them; every change is asked of it, and the sidebar
//! shows the list it sends back.

use crate::gtk_ui::{CANCEL_ICON, act, buttons, column, label, line, modal, pad, row, tool, worded};
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4 as gtk;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::Path;
use std::rc::Rc;
use thea_proto::bookmarks::{BookmarkAsk, Category, Place};

/// How the sidebar sits by the screen (Terminal → Bookmarks sidebar).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Style {
    /// On the left, the screen shrinks beside it.
    #[default]
    Beside,
    /// Over the left of the screen, which keeps its size.
    Over,
    /// Over the screen, only while the pointer is on it: the pointer at
    /// the window's left edge brings it out.
    AutoHide,
}

impl Style {
    pub const ALL: [Style; 3] = [Style::Beside, Style::Over, Style::AutoHide];

    /// The menu action's target.
    pub fn id(self) -> &'static str {
        match self {
            Style::Beside => "beside",
            Style::Over => "over",
            Style::AutoHide => "auto-hide",
        }
    }

    pub fn from_id(id: &str) -> Option<Style> {
        Style::ALL.into_iter().find(|s| s.id() == id)
    }

    /// The menu's words.
    pub fn words(self) -> &'static str {
        match self {
            Style::Beside => "_Beside the screen",
            Style::Over => "_Over the screen",
            Style::AutoHide => "_Hidden until the pointer is at the left edge",
        }
    }
}

/// The sidebar's settings, kept in the terminal's folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Prefs {
    /// Shown (Ctrl+B); for auto-hide, whether it may come out.
    pub shown: bool,
    #[serde(default)]
    pub style: Style,
}

impl Default for Prefs {
    fn default() -> Prefs {
        Prefs {
            shown: true,
            style: Style::Beside,
        }
    }
}

const SETTINGS: &str = "bookmarks.ron";

impl Prefs {
    pub fn load(dir: &Path) -> Prefs {
        std::fs::read_to_string(dir.join(SETTINGS))
            .ok()
            .and_then(|t| ron::from_str::<Prefs>(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) {
        if let Ok(text) = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default()) {
            let _ = std::fs::create_dir_all(dir).and_then(|()| std::fs::write(dir.join(SETTINGS), text));
        }
    }
}

/// The icon for a kind of place.
pub fn icon(place: &Place) -> &'static str {
    match place {
        Place::Screen(_) => "video-display-symbolic",
        Place::Forum(_) => "thea-speech-symbolic",
        Place::Topic(_) => "view-list-symbolic",
        Place::Message(_) => "thea-quote-symbolic",
        Place::Library(_) => "folder-symbolic",
        Place::File(_) => "text-x-generic-symbolic",
        Place::Document(_) => "x-office-document-symbolic",
        Place::Chat(_) => "chat-message-new-symbolic",
    }
}

/// What a kind of place is called, for tooltips.
fn kind_name(place: &Place) -> &'static str {
    match place {
        Place::Screen(_) => "Screen",
        Place::Forum(_) => "Forum",
        Place::Topic(_) => "Topic",
        Place::Message(_) => "Forum message",
        Place::Library(_) => "File library",
        Place::File(_) => "File",
        Place::Document(_) => "Document",
        Place::Chat(_) => "Chat room",
    }
}

/// Asks the board.
fn ask(a: BookmarkAsk) {
    act(|app| app.bookmarks(a));
}

thread_local! {
    /// This call keeps bookmarks: the windows show their Bookmark buttons.
    static AVAILABLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// A sidebar menu is open: auto-hide waits for it.
    static MENU_OPEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether one of the sidebar's menus is open.
pub fn menu_open() -> bool {
    MENU_OPEN.with(|m| m.get())
}

/// Set on each update pass, from the app.
pub fn set_available(on: bool) {
    AVAILABLE.with(|a| a.set(on));
}

pub fn available() -> bool {
    AVAILABLE.with(|a| a.get())
}

const MARK_ICON: &str = "bookmark-new-symbolic";

/// A window's Bookmark button for a place it shows; hidden while there is
/// none, or no bookmarks on this call.
pub struct MarkButton {
    pub button: gtk::Button,
    place: Rc<RefCell<Option<Place>>>,
}

impl MarkButton {
    pub fn new(name: &str, tip: &str) -> MarkButton {
        let place: Rc<RefCell<Option<Place>>> = Rc::default();
        let button = {
            let place = place.clone();
            tool(MARK_ICON, name, tip, move || {
                if let Some(place) = place.borrow().clone() {
                    ask(BookmarkAsk::Add {
                        place,
                        category: None,
                    });
                }
            })
        };
        button.set_visible(false);
        MarkButton { button, place }
    }

    /// What a click bookmarks now.
    pub fn set(&self, place: Option<Place>) {
        let show = available() && place.is_some();
        if *self.place.borrow() != place {
            *self.place.borrow_mut() = place;
        }
        if self.button.is_visible() != show {
            self.button.set_visible(show);
        }
    }

    /// A button for one place that never changes (a message's).
    pub fn fixed(name: &str, tip: &str, place: Place) -> gtk::Button {
        let b = MarkButton::new(name, tip);
        b.set(Some(place));
        b.button
    }
}

/// A Bookmark button for what a document or chat window shows, which the
/// board knows by the window's channel.
pub fn window_button(channel: u32, name: &str, tip: &str) -> gtk::Button {
    let b = tool(MARK_ICON, name, tip, move || act(|a| a.bookmark_window(channel)));
    b.set_visible(available());
    b
}

/// What is dragged: a bookmark or a category, as text.
const MARK: &str = "thea-bookmark:";
const CATEGORY: &str = "thea-category:";

pub struct Sidebar {
    pub widget: gtk::Box,
    list: gtk::Box,
    /// The list as drawn.
    drawn: Option<Vec<Category>>,
    /// The list, for the menus' actions.
    now: Rc<RefCell<Vec<Category>>>,
    /// Open categories (Unsorted is `None`).
    open: Rc<RefCell<BTreeSet<Option<i64>>>>,
}

impl Sidebar {
    pub fn new() -> Sidebar {
        let widget = column(0);
        widget.add_css_class("thea-bookmarks");
        widget.set_width_request(200);
        let head = row(4);
        pad(&head, 6);
        let title = label("Bookmarks", &["heading"]);
        title.set_hexpand(true);
        head.append(&title);
        head.append(&tool(
            "bookmark-new-symbolic",
            "Bookmark this screen",
            "Keeps the screen on display in your bookmarks (Ctrl+D).",
            || ask(BookmarkAsk::Here),
        ));
        head.append(&tool(
            "folder-new-symbolic",
            "New category",
            "A category to keep bookmarks in.",
            || {
                act(|a| {
                    let parent = a.main_window();
                    name_dialog(parent.as_ref(), "New category", "", |name| {
                        ask(BookmarkAsk::NewCategory(name))
                    });
                })
            },
        ));
        head.append(&tool(
            "window-close-symbolic",
            "Hide the bookmarks",
            "Ctrl+B shows them again, as does Go, Bookmarks.",
            || act(|a| a.hide_bookmarks()),
        ));
        for b in head.observe_children().into_iter().flatten() {
            if let Ok(b) = b.downcast::<gtk::Button>() {
                b.add_css_class("flat");
            }
        }
        widget.append(&head);
        widget.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let list = column(2);
        pad(&list, 4);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&list)
            .build();
        widget.append(&scroll);
        let now: Rc<RefCell<Vec<Category>>> = Rc::default();
        widget.insert_action_group("bm", Some(&actions(&now)));
        Sidebar {
            widget,
            list,
            drawn: None,
            now,
            open: Rc::default(),
        }
    }

    /// Draws the list again when it changed.
    pub fn refresh(&mut self, marks: Option<&Vec<Category>>) {
        let Some(marks) = marks else {
            if self.drawn.take().is_some() {
                crate::gtk_ui::empty(&self.list);
                self.open.borrow_mut().clear();
            }
            return;
        };
        if self.drawn.as_ref() == Some(marks) {
            return;
        }
        *self.now.borrow_mut() = marks.clone();
        crate::gtk_ui::empty(&self.list);
        let total: usize = marks.iter().map(|c| c.bookmarks.len()).sum();
        if total == 0 && marks.len() <= 1 {
            let hint = label(
                "Nothing here yet. The bookmark button above keeps the screen on display; \
                 forum topics and messages, libraries, files, documents and chat rooms \
                 have a Bookmark button in their windows.",
                &["dim-label"],
            );
            hint.set_max_width_chars(28);
            pad(&hint, 6);
            self.list.append(&hint);
        }
        let named = marks.iter().filter(|c| c.id.is_some()).count();
        let mut place = 0;
        for c in marks {
            // Unsorted shows only when it holds something.
            if c.id.is_none() && c.bookmarks.is_empty() {
                continue;
            }
            self.list.append(&self.category(c, place, named));
            if c.id.is_some() {
                place += 1;
            }
        }
        self.drawn = Some(marks.clone());
    }

    /// A category: its header opens and shuts it.
    fn category(&self, c: &Category, place: usize, named: usize) -> gtk::Expander {
        let head = row(6);
        let folder = gtk::Image::from_icon_name(if c.id.is_some() {
            "folder-symbolic"
        } else {
            "view-list-symbolic"
        });
        head.append(&folder);
        let name = line(&c.name, &[]);
        name.set_hexpand(true);
        head.append(&name);
        head.append(&line(&c.bookmarks.len().to_string(), &["dim-label"]));
        let x = gtk::Expander::builder()
            .label_widget(&head)
            .expanded(self.open.borrow().contains(&c.id))
            .build();
        {
            let (open, id) = (self.open.clone(), c.id);
            x.connect_expanded_notify(move |x| {
                if x.is_expanded() {
                    open.borrow_mut().insert(id);
                } else {
                    open.borrow_mut().remove(&id);
                }
            });
        }
        let body = column(0);
        body.set_margin_start(14);
        for (i, b) in c.bookmarks.iter().enumerate() {
            body.append(&self.mark(c.id, i, b));
        }
        if c.bookmarks.is_empty() {
            let empty = label("Empty: drag bookmarks onto its name.", &["dim-label"]);
            empty.set_max_width_chars(24);
            pad(&empty, 4);
            body.append(&empty);
        }
        x.set_child(Some(&body));
        if let Some(id) = c.id {
            let menu = gio::Menu::new();
            item(&menu, "Rename…", "bm.rename-category", id.to_variant());
            if place > 0 {
                item(
                    &menu,
                    "Move up",
                    "bm.category-to",
                    (id, place as i64 - 1).to_variant(),
                );
            }
            if place + 1 < named {
                item(
                    &menu,
                    "Move down",
                    "bm.category-to",
                    (id, place as i64 + 1).to_variant(),
                );
            }
            item(
                &menu,
                "Remove the category",
                "bm.remove-category",
                id.to_variant(),
            );
            menu_on(&head, &menu);
            // Dragged onto another category's header to move there.
            drag_from(&head, &format!("{CATEGORY}{id}"));
        }
        // A bookmark dropped on the header goes to the end of it; a
        // category dropped there takes its place.
        let (target, to) = (c.id, place);
        let len = c.bookmarks.len() as u32;
        drop_on(&head, move |text, _below| {
            if let Some(id) = text.strip_prefix(MARK).and_then(|n| n.parse().ok()) {
                ask(BookmarkAsk::Move {
                    id,
                    category: target,
                    index: len,
                });
            } else if let Some(id) = text.strip_prefix(CATEGORY).and_then(|n| n.parse().ok())
                && target.is_some()
            {
                ask(BookmarkAsk::MoveCategory { id, index: to as u32 });
            }
        });
        x
    }

    /// One bookmark: a click opens it.
    fn mark(&self, category: Option<i64>, index: usize, b: &thea_proto::bookmarks::Bookmark) -> gtk::Button {
        let inner = row(6);
        inner.append(&gtk::Image::from_icon_name(icon(&b.place)));
        let name = line(&b.label, &[]);
        name.set_hexpand(true);
        inner.append(&name);
        let button = gtk::Button::builder().child(&inner).build();
        button.add_css_class("flat");
        button.set_tooltip_text(Some(&format!("{}\n{}", b.label, kind_name(&b.place))));
        button.update_property(&[gtk::accessible::Property::Label(&format!(
            "{}, {}",
            b.label,
            kind_name(&b.place)
        ))]);
        let id = b.id;
        button.connect_clicked(move |_| ask(BookmarkAsk::Open(id)));
        let menu = gio::Menu::new();
        item(&menu, "Open", "bm.open", id.to_variant());
        item(&menu, "Rename…", "bm.rename", id.to_variant());
        let to = gio::Menu::new();
        for c in self.now.borrow().iter() {
            if c.id != category {
                item(
                    &to,
                    &c.name.replace('_', "__"),
                    "bm.move-to",
                    (id, c.id.unwrap_or(-1)).to_variant(),
                );
            }
        }
        if to.n_items() > 0 {
            menu.append_submenu(Some("Move to"), &to);
        }
        item(&menu, "Remove", "bm.remove", id.to_variant());
        menu_on(&button, &menu);
        drag_from(&button, &format!("{MARK}{id}"));
        let now = self.now.clone();
        drop_on(&button, move |text, below| {
            let Some(moved) = text.strip_prefix(MARK).and_then(|n| n.parse::<i64>().ok()) else {
                return;
            };
            if moved == id {
                return;
            }
            let mut at = index + usize::from(below);
            // Taken out first: from above in the same category, one less.
            let from = now
                .borrow()
                .iter()
                .find(|c| c.id == category)
                .and_then(|c| c.bookmarks.iter().position(|b| b.id == moved));
            if from.is_some_and(|f| f < at) {
                at -= 1;
            }
            ask(BookmarkAsk::Move {
                id: moved,
                category,
                index: at as u32,
            });
        });
        button
    }
}

/// The sidebar's menu actions, by bookmark or category id.
fn actions(now: &Rc<RefCell<Vec<Category>>>) -> gio::SimpleActionGroup {
    let group = gio::SimpleActionGroup::new();
    let with_id = |name: &str, f: Rc<dyn Fn(i64)>| {
        let a = gio::SimpleAction::new(name, Some(glib::VariantTy::INT64));
        a.connect_activate(move |_, v| {
            if let Some(id) = v.and_then(|v| v.get::<i64>()) {
                f(id);
            }
        });
        group.add_action(&a);
    };
    with_id("open", Rc::new(|id| ask(BookmarkAsk::Open(id))));
    with_id("remove", Rc::new(|id| ask(BookmarkAsk::Remove(id))));
    with_id(
        "remove-category",
        Rc::new(|id| ask(BookmarkAsk::RemoveCategory(id))),
    );
    {
        let now = now.clone();
        with_id(
            "rename",
            Rc::new(move |id| {
                let label = now
                    .borrow()
                    .iter()
                    .flat_map(|c| c.bookmarks.iter())
                    .find(|b| b.id == id)
                    .map(|b| b.label.clone());
                if let Some(label) = label {
                    act(move |a| {
                        let parent = a.main_window();
                        name_dialog(parent.as_ref(), "Rename the bookmark", &label, move |label| {
                            ask(BookmarkAsk::Rename { id, label })
                        });
                    });
                }
            }),
        );
    }
    {
        let now = now.clone();
        with_id(
            "rename-category",
            Rc::new(move |id| {
                let name = now
                    .borrow()
                    .iter()
                    .find(|c| c.id == Some(id))
                    .map(|c| c.name.clone());
                if let Some(name) = name {
                    act(move |a| {
                        let parent = a.main_window();
                        name_dialog(parent.as_ref(), "Rename the category", &name, move |name| {
                            ask(BookmarkAsk::RenameCategory { id, name })
                        });
                    });
                }
            }),
        );
    }
    let pair = |name: &str, f: fn(i64, i64)| {
        let a = gio::SimpleAction::new(name, Some(glib::VariantTy::new("(xx)").expect("type")));
        a.connect_activate(move |_, v| {
            if let Some((x, y)) = v.and_then(|v| v.get::<(i64, i64)>()) {
                f(x, y);
            }
        });
        group.add_action(&a);
    };
    pair("move-to", |id, category| {
        ask(BookmarkAsk::Move {
            id,
            category: (category >= 0).then_some(category),
            index: u32::MAX,
        })
    });
    pair("category-to", |id, index| {
        ask(BookmarkAsk::MoveCategory {
            id,
            index: index.max(0) as u32,
        })
    });
    group
}

/// A menu item for an action with a target.
fn item(menu: &gio::Menu, text: &str, action: &str, target: glib::Variant) {
    let i = gio::MenuItem::new(Some(text), None);
    i.set_action_and_target_value(Some(action), Some(&target));
    menu.append_item(&i);
}

/// A right click, or the Menu key, opens `menu` at `w`.
fn menu_on(w: &impl IsA<gtk::Widget>, menu: &gio::Menu) {
    let w = w.as_ref().clone();
    let pop = gtk::PopoverMenu::from_model(Some(menu));
    pop.set_parent(&w);
    pop.set_has_arrow(false);
    pop.connect_show(|_| MENU_OPEN.with(|m| m.set(true)));
    pop.connect_closed(|_| MENU_OPEN.with(|m| m.set(false)));
    {
        let pop = pop.clone();
        w.connect_destroy(move |_| pop.unparent());
    }
    let click = gtk::GestureClick::builder().button(3).build();
    {
        let pop = pop.clone();
        click.connect_pressed(move |g, _, x, y| {
            g.set_state(gtk::EventSequenceState::Claimed);
            pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
            pop.popup();
        });
    }
    w.add_controller(click);
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, state| {
        let menu_key =
            key == gdk::Key::Menu || (key == gdk::Key::F10 && state.contains(gdk::ModifierType::SHIFT_MASK));
        if menu_key {
            pop.set_pointing_to(None);
            pop.popup();
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    w.add_controller(keys);
}

fn drag_from(w: &impl IsA<gtk::Widget>, what: &str) {
    let source = gtk::DragSource::builder().actions(gdk::DragAction::MOVE).build();
    let what = what.to_string();
    source.connect_prepare(move |_, _, _| Some(gdk::ContentProvider::for_value(&what.to_value())));
    w.add_controller(source);
}

/// Something dragged in the sidebar dropped on `w`: `on(text, below)`,
/// `below` when it landed on the lower half.
fn drop_on(w: &impl IsA<gtk::Widget>, on: impl Fn(&str, bool) + 'static) {
    let target = gtk::DropTarget::new(glib::Type::STRING, gdk::DragAction::MOVE);
    let on = Rc::new(on);
    target.connect_drop(move |t, value, _, y| {
        let on = on.clone();
        let Ok(text) = value.get::<String>() else {
            return false;
        };
        if !text.starts_with(MARK) && !text.starts_with(CATEGORY) {
            return false;
        }
        let below = t.widget().is_some_and(|w| y > f64::from(w.height()) / 2.0);
        // After the drop is over: the list is drawn again then.
        glib::idle_add_local_once(move || on(&text, below));
        true
    });
    w.add_controller(target);
}

/// Asks for a name (a new category's, or a new one for a bookmark or category).
pub fn name_dialog(parent: Option<&gtk::Window>, title: &str, now: &str, on: impl Fn(String) + 'static) {
    let body = column(8);
    pad(&body, 18);
    body.set_width_request(360);
    body.append(&label(title, &["title-4"]));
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
    let ok = {
        let (close, entry) = (close.clone(), entry.clone());
        worded(crate::gtk_ui::OK_ICON, "OK", "", move || {
            let name = entry.text().trim().to_string();
            if name.is_empty() {
                return;
            }
            close();
            on(name);
        })
    };
    ok.add_css_class("suggested-action");
    ok.set_sensitive(!now.trim().is_empty());
    {
        let ok = ok.clone();
        entry.connect_changed(move |e| ok.set_sensitive(!e.text().trim().is_empty()));
    }
    {
        let ok = ok.clone();
        entry.connect_activate(move |_| {
            if ok.is_sensitive() {
                ok.emit_clicked();
            }
        });
    }
    let cancel = worded(CANCEL_ICON, "Cancel", "", close.clone());
    body.append(&buttons(vec![cancel, ok]));
    let w = modal(parent, title, &body, close);
    entry.grab_focus();
    *holder.borrow_mut() = Some(w);
}
