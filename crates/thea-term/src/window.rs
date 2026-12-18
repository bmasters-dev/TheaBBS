//! The main window (terminal.md §1): the board list, or the board's
//! screen with the menu bar and status bar; and the questions asked over
//! it (the board's dialogs, a dropped line, a changed key, unsent text,
//! pages). GTK4 (D-65).

use crate::gtk_ui::{
    CANCEL_ICON, DELETE_ICON, OK_ICON, act, buttons, column, empty, label, line, modal, pad, row, set_label,
    text_of, tool, worded,
};
use crate::live::{CHAT_ANSWERS, chat_request_words, kind_label};
use crate::{App, Entry, ago, board_problem};
use gtk::prelude::*;
use gtk::{gio, glib};
use gtk4 as gtk;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;
use thea_canvas::gtk_view::{ScreenArea, append_menus};
use thea_canvas::{Input, ScreenView};
use thea_proto::msg::{DialogKind, Nav};
use thea_render::Renderer;
use thea_screen::resolve::{RItem, RMenu};

/// The main window's widgets.
pub struct MainUi {
    pub window: gtk::ApplicationWindow,
    pub area: ScreenArea,
    stack: gtk::Stack,
    list: BoardList,
    menubar: gtk::PopoverMenuBar,
    status: StatusBar,
    toasts: gtk::Box,
    /// The menus last put in the menu bar.
    drawn_menus: Option<MenuFacts>,
    drawn_toasts: Vec<String>,
    /// Question windows now open, by what they ask.
    questions: BTreeMap<String, gtk::Window>,
    keys: crate::keys::KeysUi,
    /// The bookmarks sidebar (D-118), in a revealer that sits beside the
    /// screen or over it.
    sidebar: crate::bookmarks::Sidebar,
    sides: gtk::Paned,
    overlay: gtk::Overlay,
    peek: Rc<Peek>,
    style_drawn: Option<crate::bookmarks::Style>,
    /// The screen, with add-ons' windows laid over their boxes (D-119).
    screen_layer: gtk::Overlay,
    /// The boxed add-ons laid over it now.
    boxes: Vec<gtk::Widget>,
}

/// Auto-hide: the sidebar comes out when the pointer reaches the strip at
/// the window's left edge, and goes when the pointer leaves it.
struct Peek {
    out: Cell<bool>,
    auto: Cell<bool>,
    holder: gtk::Revealer,
    edge: gtk::Box,
    motion: gtk::EventControllerMotion,
}

impl Peek {
    fn set(&self, out: bool) {
        self.out.set(out);
        self.holder.set_reveal_child(out);
        // Hidden, it takes no clicks from the screen under it.
        self.holder.set_can_target(out);
        self.edge.set_visible(!out);
    }

    /// Hides it a moment after the pointer left, if it is still away and
    /// no menu of the sidebar is open.
    fn hide_soon(self: &Rc<Self>) {
        let me = Rc::downgrade(self);
        glib::timeout_add_local_once(std::time::Duration::from_millis(350), move || {
            let Some(me) = me.upgrade() else { return };
            if !me.auto.get() || !me.out.get() || me.motion.contains_pointer() {
                return;
            }
            if crate::bookmarks::menu_open() {
                me.hide_soon();
            } else {
                me.set(false);
            }
        });
    }
}

/// What the menu bar shows, to rebuild it only when that changes.
#[derive(PartialEq)]
struct MenuFacts {
    online: bool,
    screen: Vec<RMenu>,
    windows: Vec<(u32, String)>,
    keys: bool,
    admin: Vec<thea_proto::admin::AdminPage>,
    bookmarks: bool,
}

impl MainUi {
    pub fn new(gapp: &gtk::Application, renderer: Renderer) -> MainUi {
        let window = gtk::ApplicationWindow::builder()
            .application(gapp)
            .title("thea-term")
            .default_width(1280)
            .default_height(800)
            .build();
        let area = ScreenArea::new(ScreenView::new(renderer), |inputs: Vec<Input>| {
            act(|a| a.screen_input(inputs))
        });
        {
            // The board lays its screens out for the canvas size.
            area.widget.connect_resize(|w, width, height| {
                let s = w.scale_factor().max(1);
                let size = ((width * s).max(1) as u32, (height * s).max(1) as u32);
                act(|a| a.resized(size));
            });
        }
        actions(&window);
        window.connect_close_request(|_| {
            let mut keep = false;
            act(|a| keep = a.quit_requested());
            if keep {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });

        let list = BoardList::new();
        let menubar = gtk::PopoverMenuBar::from_model(None::<&gio::MenuModel>);
        let status = StatusBar::new();
        let toasts = toast_box();
        let screen_layer = gtk::Overlay::builder().child(&area.widget).build();
        let overlay = gtk::Overlay::builder().child(&screen_layer).build();
        overlay.add_overlay(&toasts);
        // The bookmarks on the left; the screen shrinks beside them.
        let sidebar = crate::bookmarks::Sidebar::new();
        let framed = row(0);
        sidebar.widget.add_css_class("background");
        framed.append(&sidebar.widget);
        framed.append(&gtk::Separator::new(gtk::Orientation::Vertical));
        let holder = gtk::Revealer::builder()
            .transition_type(gtk::RevealerTransitionType::SlideRight)
            .transition_duration(150)
            .reveal_child(true)
            .child(&framed)
            .visible(false)
            .build();
        let edge = row(0);
        edge.set_width_request(6);
        edge.set_halign(gtk::Align::Start);
        edge.set_visible(false);
        overlay.add_overlay(&edge);
        let motion = gtk::EventControllerMotion::new();
        framed.add_controller(motion.clone());
        let peek = Rc::new(Peek {
            out: Cell::new(false),
            auto: Cell::new(false),
            holder: holder.clone(),
            edge: edge.clone(),
            motion: motion.clone(),
        });
        {
            let p = Rc::downgrade(&peek);
            let reach = gtk::EventControllerMotion::new();
            reach.connect_enter(move |_, _, _| {
                if let Some(p) = p.upgrade()
                    && p.auto.get()
                {
                    p.set(true);
                }
            });
            edge.add_controller(reach);
        }
        {
            let p = Rc::downgrade(&peek);
            motion.connect_leave(move |_| {
                if let Some(p) = p.upgrade() {
                    p.hide_soon();
                }
            });
        }
        let sides = gtk::Paned::builder()
            .orientation(gtk::Orientation::Horizontal)
            .start_child(&holder)
            .end_child(&overlay)
            .resize_start_child(false)
            .shrink_start_child(false)
            .shrink_end_child(false)
            .position(240)
            .vexpand(true)
            .build();
        let online = column(0);
        online.append(&sides);
        online.append(&status.bar);
        let stack = gtk::Stack::builder().vexpand(true).build();
        stack.add_named(&list.page, Some("list"));
        stack.add_named(&online, Some("online"));
        // The menu bar is there before a call too: Window → Try the editor.
        let whole = column(0);
        whole.append(&menubar);
        whole.append(&stack);
        window.set_child(Some(&whole));
        {
            // Full screen is the board's screen alone: no menu bar, no status bar.
            let bar = status.bar.clone();
            window.connect_fullscreened_notify(move |w| {
                let shown = !w.is_fullscreen();
                if let Some(menu) = whole.first_child() {
                    menu.set_visible(shown);
                }
                bar.set_visible(shown);
            });
        }
        MainUi {
            window,
            area,
            stack,
            list,
            menubar,
            status,
            toasts,
            drawn_menus: None,
            drawn_toasts: Vec::new(),
            questions: BTreeMap::new(),
            keys: crate::keys::KeysUi::default(),
            sidebar,
            sides,
            overlay,
            peek,
            style_drawn: None,
            screen_layer,
            boxes: Vec::new(),
        }
    }

    /// Brings the window up to date with the app.
    pub fn refresh(&mut self, app: &mut App) {
        let title = app.title();
        if self.window.title().as_deref() != Some(title.as_str()) {
            self.window.set_title(Some(&title));
        }
        let page = if app.online.is_some() { "online" } else { "list" };
        if self.stack.visible_child_name().as_deref() != Some(page) {
            self.stack.set_visible_child_name(page);
            if page == "online" {
                self.area.widget.grab_focus();
            }
        }
        self.menus(app);
        if let Some(a) = self.window.lookup_action("sounds")
            && a.state().and_then(|v| v.get::<bool>()) != Some(app.sounds.on)
        {
            a.change_state(&app.sounds.on.to_variant());
        }
        self.sidebar
            .refresh(app.online.as_ref().and_then(|o| o.bookmarks.as_ref()));
        self.place_sidebar(app);
        if app.online.is_none() {
            self.list.refresh(app);
        } else {
            self.status.refresh(app);
            self.toasts(app);
        }
        self.area.refresh();
        self.place_boxes(app);
        self.questions(app);
        let parent: gtk::Window = self.window.clone().upcast();
        match &mut app.online {
            Some(o) => self.keys.refresh(o.keys.as_mut(), &o.board_name, &parent),
            None => self.keys.refresh(None, "", &parent),
        }
    }

    /// Lays each boxed add-on's window over its box on the screen (D-119),
    /// scaled as the screen is; one whose box isn't on the screen shown
    /// waits hidden (the board closes it, or the screen is on its way).
    fn place_boxes(&mut self, app: &App) {
        let wanted: Vec<(String, gtk::Widget)> = app
            .online
            .as_ref()
            .map(|o| {
                o.slots
                    .values()
                    .filter_map(|w| w.boxed().map(|(n, b)| (n.to_string(), b.clone())))
                    .collect()
            })
            .unwrap_or_default();
        for old in std::mem::take(&mut self.boxes) {
            if !wanted.iter().any(|(_, w)| *w == old)
                && old
                    .parent()
                    .is_some_and(|p| p == *self.screen_layer.upcast_ref::<gtk::Widget>())
            {
                self.screen_layer.remove_overlay(&old);
            }
        }
        let view = self.area.view.borrow();
        let screen = view.screen();
        let (ww, wh) = (self.area.widget.width() as f32, self.area.widget.height() as f32);
        for (name, widget) in wanted {
            if widget.parent().is_none() {
                self.screen_layer.add_overlay(&widget);
            }
            let rect = screen.and_then(|s| {
                s.items.iter().find_map(|i| match i {
                    RItem::AddOn { rect, name: n } if *n == name => Some((s.canvas, *rect)),
                    _ => None,
                })
            });
            match rect {
                Some((canvas, r)) if ww > 0.0 && wh > 0.0 => {
                    let (cw, ch) = (canvas.0.max(1) as f32, canvas.1.max(1) as f32);
                    let scale = (ww / cw).min(wh / ch);
                    let (ox, oy) = ((ww - cw * scale) / 2.0, (wh - ch * scale) / 2.0);
                    let px = |v: i32| (v as f32 * scale).round() as i32;
                    widget.set_margin_start((ox.round() as i32) + px(r.0));
                    widget.set_margin_top((oy.round() as i32) + px(r.1));
                    widget.set_size_request(px(r.2).max(1), px(r.3).max(1));
                    widget.set_visible(true);
                }
                _ => widget.set_visible(false),
            }
            self.boxes.push(widget);
        }
    }

    /// Puts the sidebar beside the screen or over it, shown or not.
    fn place_sidebar(&mut self, app: &mut App) {
        use crate::bookmarks::Style;
        let prefs = app.bookmarks;
        if let Some(a) = self.window.lookup_action("bookmarks")
            && a.state().and_then(|v| v.get::<bool>()) != Some(prefs.shown)
        {
            a.change_state(&prefs.shown.to_variant());
        }
        if let Some(a) = self.window.lookup_action("bookmarks-style")
            && a.state().and_then(|v| v.get::<String>()).as_deref() != Some(prefs.style.id())
        {
            a.change_state(&prefs.style.id().to_variant());
        }
        let holder = self.peek.holder.clone();
        if self.style_drawn != Some(prefs.style) {
            let beside = prefs.style == Style::Beside;
            let in_pane = holder
                .parent()
                .is_some_and(|p| p == *self.sides.upcast_ref::<gtk::Widget>());
            if beside && !in_pane {
                self.overlay.remove_overlay(&holder);
                if let Some(c) = holder.child() {
                    c.set_width_request(-1);
                }
                holder.set_halign(gtk::Align::Fill);
                self.sides.set_start_child(Some(&holder));
            } else if !beside && in_pane {
                self.sides.set_start_child(None::<&gtk::Widget>);
                holder.set_halign(gtk::Align::Start);
                // As wide over the screen as it starts beside it.
                if let Some(c) = holder.child() {
                    c.set_width_request(self.sides.position().max(200));
                }
                self.overlay.add_overlay(&holder);
            }
            self.peek.auto.set(prefs.style == Style::AutoHide);
            self.peek.set(false);
            self.style_drawn = Some(prefs.style);
        }
        let there = app.has_bookmarks() && !self.window.is_fullscreen();
        match prefs.style {
            Style::Beside => {
                holder.set_reveal_child(true);
                holder.set_can_target(true);
                self.peek.edge.set_visible(false);
                set_visible(&holder, there && prefs.shown);
            }
            Style::Over => {
                self.peek.edge.set_visible(false);
                set_visible(&holder, there);
                if holder.reveals_child() != prefs.shown {
                    holder.set_reveal_child(prefs.shown);
                    holder.set_can_target(prefs.shown);
                }
            }
            Style::AutoHide => {
                if let Some(out) = app.peek_bookmarks.take() {
                    self.peek.set(out);
                }
                set_visible(&holder, there);
                set_visible(&self.peek.edge, there && !self.peek.out.get());
            }
        }
    }

    fn menus(&mut self, app: &App) {
        let facts = match &app.online {
            Some(o) => MenuFacts {
                online: true,
                screen: app.view.borrow().menus().to_vec(),
                windows: o.slots.iter().map(|(c, w)| (*c, w.title.clone())).collect(),
                keys: o.keys.is_some(),
                admin: app.admin_pages(),
                bookmarks: o.bookmarks.is_some(),
            },
            None => MenuFacts {
                online: false,
                screen: Vec::new(),
                windows: Vec::new(),
                keys: false,
                admin: Vec::new(),
                bookmarks: false,
            },
        };
        if self.drawn_menus.as_ref() == Some(&facts) {
            return;
        }
        let bar = gio::Menu::new();
        let terminal = gio::Menu::new();
        if facts.online {
            terminal.append(Some("_Disconnect"), Some("win.disconnect"));
        }
        let settings = gio::Menu::new();
        settings.append(Some("Play _sounds"), Some("win.sounds"));
        let styles = gio::Menu::new();
        for s in crate::bookmarks::Style::ALL {
            let item = gio::MenuItem::new(Some(s.words()), None);
            item.set_action_and_target_value(Some("win.bookmarks-style"), Some(&s.id().to_variant()));
            styles.append_item(&item);
        }
        settings.append_submenu(Some("_Bookmarks sidebar"), &styles);
        terminal.append_section(None, &settings);
        bar.append_submenu(Some("_Terminal"), &terminal);
        if facts.online {
            let go = gio::Menu::new();
            go.append(Some("_Back"), Some("win.back"));
            go.append(Some("_Forward"), Some("win.forward"));
            go.append(Some("_Home"), Some("win.home"));
            if facts.bookmarks {
                let marks = gio::Menu::new();
                marks.append(Some("Bookmark this _screen"), Some("win.bookmark"));
                marks.append(Some("Book_marks"), Some("win.bookmarks"));
                go.append_section(None, &marks);
            }
            bar.append_submenu(Some("_Go"), &go);
        }
        if !facts.admin.is_empty() {
            let admin = gio::Menu::new();
            for (i, p) in thea_proto::admin::AdminPage::ALL.iter().enumerate() {
                if facts.admin.contains(p) {
                    let item = gio::MenuItem::new(Some(p.title()), None);
                    item.set_action_and_target_value(Some("win.sysop"), Some(&(i as u32).to_variant()));
                    admin.append_item(&item);
                }
            }
            bar.append_submenu(Some("_Admin"), &admin);
        }
        let windows = gio::Menu::new();
        let tools = gio::Menu::new();
        tools.append(Some("Try the _editor"), Some("win.try-editor"));
        if facts.keys {
            tools.append(Some("_Keys and safety numbers"), Some("win.keys"));
        }
        windows.append_section(None, &tools);
        let open = gio::Menu::new();
        if !facts.online {
            // Nothing more to list before a call.
        } else if facts.windows.is_empty() {
            // An item with no action shows grayed out.
            open.append(Some("No windows open"), Some("win.nothing"));
        } else {
            open.append(Some("Bring all to the _front"), Some("win.raise-all"));
        }
        windows.append_section(None, &open);
        let each = gio::Menu::new();
        for (c, title) in &facts.windows {
            let item = gio::MenuItem::new(Some(&title.replace('_', "__")), None);
            item.set_action_and_target_value(Some("win.raise"), Some(&c.to_variant()));
            each.append_item(&item);
        }
        windows.append_section(None, &each);
        let screen = gio::Menu::new();
        screen.append(Some("_Full screen"), Some("win.full-screen"));
        windows.prepend_section(None, &screen);
        bar.append_submenu(Some("_Window"), &windows);
        append_menus(&bar, &facts.screen, "win.screen-menu");
        // Last, after the board's own menus, as Help usually is (D-114).
        let help = gio::Menu::new();
        help.append(Some("Check for _updates…"), Some("win.check-updates"));
        bar.append_submenu(Some("_Help"), &help);
        // A new bar in place of the old one, not a new model for it: GTK
        // 4.18 keeps a pointer to the item under the mouse when the bar's
        // items are rebuilt, and crashed when the mouse then moved on (the
        // guide test's A2, after a window was closed with the mouse over
        // the menu bar). An old bar taken away as a whole is safe.
        let new = gtk::PopoverMenuBar::from_model(Some(&bar));
        new.set_visible(!self.window.is_fullscreen());
        if let Some(parent) = self.menubar.parent().and_downcast::<gtk::Box>() {
            parent.insert_child_after(&new, self.menubar.prev_sibling().as_ref());
            parent.remove(&self.menubar);
        }
        self.menubar = new;
        self.drawn_menus = Some(facts);
    }

    fn toasts(&mut self, app: &mut App) {
        let Some(o) = &mut app.online else { return };
        let now = o.live.toasts();
        draw_toasts(&self.toasts, &now, &mut self.drawn_toasts);
    }

    /// Opens the questions the app is asking, closes the ones it no longer is.
    fn questions(&mut self, app: &mut App) {
        let mut wanted: Vec<(String, MakeWindow)> = Vec::new();
        if let Some(p) = &app.key_prompt {
            let name = app
                .boards
                .list
                .get(p.board)
                .map(|e| e.name.clone())
                .unwrap_or_default();
            let (before, now) = (p.pinned.to_string(), p.shown.to_string());
            wanted.push((
                format!("key {}", p.board),
                Box::new(move |parent| key_warning(parent, &name, &before, &now)),
            ));
        }
        if let Some((what, title, doing, window)) = app.leave_question() {
            wanted.push((
                format!("leave {what} {title} {doing}"),
                Box::new(move |parent| not_sent(window.as_ref().unwrap_or(parent), &what, &title, doing)),
            ));
        }
        if let Some(o) = &app.online {
            if let Some(reason) = o.lost.clone() {
                wanted.push((
                    format!("lost {reason}"),
                    Box::new(move |parent| line_dropped(parent, &reason)),
                ));
            } else if let Some((_, kind)) = o.dialog.clone() {
                let name = o.board_name.clone();
                wanted.push((
                    format!("dialog {}", o.dialog_seq),
                    Box::new(move |parent| board_dialog(parent, &name, &kind)),
                ));
            }
            if let Some(p) = o.live.page().cloned() {
                wanted.push((
                    format!("page {}", p.page),
                    Box::new(move |parent| chat_request_window(parent, &p)),
                ));
            }
        }
        let keep: Vec<&String> = wanted.iter().map(|(k, _)| k).collect();
        self.questions.retain(|k, w| {
            let stay = keep.contains(&k);
            if !stay {
                w.destroy();
            }
            // One that went with the window it was over (closed while it
            // asked) opens again over another.
            stay && w.is_visible()
        });
        for (k, make) in wanted {
            if !self.questions.contains_key(&k) {
                let parent = self.in_use();
                self.questions.insert(k, make(&parent));
            }
        }
    }
}

impl MainUi {
    /// The window a question opens over: the one in use (Mail, when it is
    /// Mail that asks; Transfers, when the line drops while it is in
    /// front), or the main window when none of the board's windows is (#72).
    fn in_use(&self) -> gtk::Window {
        let main: &gtk::Window = self.window.upcast_ref();
        self.window
            .application()
            .and_then(|a| a.active_window())
            .filter(|w| w.is_visible() && !w.is_modal() && !self.questions.values().any(|q| q == w))
            .unwrap_or_else(|| main.clone())
    }
}

/// Shows or hides `w`, only when that changes.
fn set_visible(w: &impl IsA<gtk::Widget>, on: bool) {
    if w.is_visible() != on {
        w.set_visible(on);
    }
}

/// Opens a question's window over the window in use.
type MakeWindow = Box<dyn FnOnce(&gtk::Window) -> gtk::Window>;

/// The window's actions: menus and shortcuts.
fn actions(window: &gtk::ApplicationWindow) {
    let plain = |name: &str, f: fn(&mut App)| {
        let a = gio::SimpleAction::new(name, None);
        a.connect_activate(move |_, _| act(f));
        window.add_action(&a);
    };
    plain("disconnect", App::disconnect);
    plain("back", |a| a.navigate(Nav::Back));
    plain("forward", |a| a.navigate(Nav::Forward));
    plain("home", |a| a.navigate(Nav::Home));
    plain("raise-all", |a| a.raise(None));
    plain("bookmark", |a| {
        a.bookmarks(thea_proto::bookmarks::BookmarkAsk::Here)
    });
    {
        // A check in the menu: its state follows the setting (see refresh).
        let a = gio::SimpleAction::new_stateful("bookmarks", None, &true.to_variant());
        a.connect_activate(|_, _| act(App::toggle_bookmarks));
        a.connect_change_state(|a, v| {
            if let Some(v) = v {
                a.set_state(v);
            }
        });
        window.add_action(&a);
    }
    plain("try-editor", App::open_try_editor);
    plain("keys", App::open_keys);
    {
        // Asks GitHub only when chosen (D-114).
        let a = gio::SimpleAction::new("check-updates", None);
        let w = window.clone();
        a.connect_activate(move |_, _| thea_update::check_for_updates(&w, "thea-term", None));
        window.add_action(&a);
    }
    // A check in the menu: its state follows the setting (see refresh).
    let sounds = gio::SimpleAction::new_stateful("sounds", None, &true.to_variant());
    sounds.connect_activate(|a, _| {
        let on = !a.state().and_then(|v| v.get::<bool>()).unwrap_or(true);
        a.set_state(&on.to_variant());
        act(App::toggle_sounds);
    });
    sounds.connect_change_state(|a, v| {
        if let Some(v) = v {
            a.set_state(v);
        }
    });
    window.add_action(&sounds);
    // Terminal → Bookmarks sidebar: a choice of three; its state follows
    // the setting (see place_sidebar).
    let style = gio::SimpleAction::new_stateful(
        "bookmarks-style",
        Some(glib::VariantTy::STRING),
        &crate::bookmarks::Style::Beside.id().to_variant(),
    );
    style.connect_activate(|_, v| {
        if let Some(s) = v
            .and_then(|v| v.get::<String>())
            .and_then(|id| crate::bookmarks::Style::from_id(&id))
        {
            act(|a| a.bookmarks_style(s));
        }
    });
    style.connect_change_state(|a, v| {
        if let Some(v) = v {
            a.set_state(v);
        }
    });
    window.add_action(&style);
    // F11: the board's screen fills the whole display, and back.
    let full = gio::SimpleAction::new_stateful("full-screen", None, &false.to_variant());
    {
        let w = window.downgrade();
        full.connect_activate(move |_, _| {
            let Some(w) = w.upgrade() else { return };
            if w.is_fullscreen() {
                w.unfullscreen();
            } else {
                w.fullscreen();
            }
        });
    }
    {
        let full = full.clone();
        window.connect_fullscreened_notify(move |w| full.set_state(&w.is_fullscreen().to_variant()));
    }
    window.add_action(&full);
    let with_number = |name: &str, f: fn(&mut App, u32)| {
        let a = gio::SimpleAction::new(name, Some(glib::VariantTy::UINT32));
        a.connect_activate(move |_, v| {
            if let Some(n) = v.and_then(|v| v.get::<u32>()) {
                act(|a| f(a, n));
            }
        });
        window.add_action(&a);
    };
    with_number("screen-menu", App::menu_chosen);
    with_number("raise", |a, c| a.raise(Some(c)));
    with_number("sysop", App::open_admin);
}

// ----- the board list --------------------------------------------------------

struct BoardList {
    page: gtk::ScrolledWindow,
    notice: gtk::Label,
    grid: gtk::Grid,
    none: gtk::Label,
    /// Add, Export and Import.
    add: gtk::Box,
    editor_box: gtk::Box,
    editor: Option<BoardEditor>,
    /// What the grid shows, to rebuild it only when that changes.
    drawn: String,
}

struct BoardEditor {
    index: Option<usize>,
    save: gtk::Button,
    problem: gtk::Label,
}

/// The file filter for shared board lists.
fn board_lists() -> gio::ListStore {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("Board lists"));
    filter.add_pattern("*.theaboards");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    filters
}

/// Export…: the list's names and addresses, in a file (terminal.md §2).
fn export_boards(parent: Option<gtk::Window>) {
    let mut text = None;
    act(|a| {
        if a.boards.list.is_empty() {
            a.notice("There are no boards to export yet.", false);
        } else {
            text = Some(crate::boards::export(&a.boards.list));
        }
    });
    let Some(text) = text else { return };
    let dialog = gtk::FileDialog::builder()
        .title("Export the board list")
        .modal(true)
        .initial_name("boards.theaboards")
        .filters(&board_lists())
        .build();
    dialog.save(parent.as_ref(), None::<&gio::Cancellable>, move |r| {
        let file = match r {
            Ok(file) => file,
            Err(e) if e.matches(gtk::DialogError::Dismissed) => return,
            Err(e) => return act(|a| a.notice(format!("The file chooser did not open: {e}."), true)),
        };
        let Some(path) = file.path() else { return };
        let words = match std::fs::write(&path, text) {
            Ok(()) => (
                format!(
                    "Saved the list in {}: names and addresses only.",
                    path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()
                ),
                false,
            ),
            Err(e) => (format!("The list could not be saved: {e}."), true),
        };
        act(|a| a.notice(words.0, words.1));
    });
}

/// Import…: adds the boards of a shared list that aren't on this one yet.
fn import_boards(parent: Option<gtk::Window>) {
    let dialog = gtk::FileDialog::builder()
        .title("Import a board list")
        .modal(true)
        .filters(&board_lists())
        .build();
    dialog.open(parent.as_ref(), None::<&gio::Cancellable>, move |r| {
        let file = match r {
            Ok(file) => file,
            Err(e) if e.matches(gtk::DialogError::Dismissed) => return,
            Err(e) => return act(|a| a.notice(format!("The file chooser did not open: {e}."), true)),
        };
        let Some(path) = file.path() else { return };
        let read = std::fs::metadata(&path)
            .map_err(|e| e.to_string())
            .and_then(|m| {
                if m.len() > crate::boards::MAX_SHARED_BYTES {
                    Err("That file is too big to be a board list.".to_string())
                } else {
                    std::fs::read_to_string(&path).map_err(|_| "That file isn't a board list.".to_string())
                }
            })
            .and_then(|t| crate::boards::import(&t));
        act(|a| match read {
            Err(why) => a.notice(why, true),
            Ok(found) if found.is_empty() => a.notice("That list has no boards in it.", false),
            Ok(found) => {
                let (added, there) = a.boards.add_new(found);
                let mut words = match added {
                    0 => "Nothing new: every board in that list is on yours already.".to_string(),
                    1 => "Added 1 board.".to_string(),
                    n => format!("Added {n} boards."),
                };
                if added > 0 && there > 0 {
                    let was = if there == 1 { "was" } else { "were" };
                    words.push_str(&format!(" {there} {was} on your list already."));
                }
                match a.boards.save() {
                    Ok(()) => a.notice(words, false),
                    Err(e) => a.notice(format!("The list could not be saved: {e}."), true),
                }
            }
        });
    });
}

impl BoardList {
    fn new() -> BoardList {
        let body = column(8);
        pad(&body, 24);
        body.append(&label("Boards", &["title-1"]));
        let notice = label("", &[]);
        body.append(&notice);
        let grid = gtk::Grid::builder().row_spacing(6).column_spacing(16).build();
        grid.set_margin_top(8);
        body.append(&grid);
        let none = label("No boards yet. Add one with its address.", &["dim-label"]);
        body.append(&none);
        let add = row(6);
        add.append(&tool("list-add-symbolic", "Add a board", "", || {
            act(|a| a.list.editing = Some((None, Entry::default())))
        }));
        let export = tool(
            "document-save-as-symbolic",
            "Export…",
            "Save the list's names and addresses in a file to give a friend; sign-ins and keys stay here",
            || {},
        );
        export.connect_clicked(|b| export_boards(b.root().and_downcast::<gtk::Window>()));
        add.append(&export);
        let import = tool(
            "document-open-symbolic",
            "Import…",
            "Add the boards in a list someone exported",
            || {},
        );
        import.connect_clicked(|b| import_boards(b.root().and_downcast::<gtk::Window>()));
        add.append(&import);
        add.set_halign(gtk::Align::Start);
        add.set_margin_top(8);
        body.append(&add);
        let editor_box = column(8);
        body.append(&editor_box);
        let page = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&body)
            .vexpand(true)
            .build();
        BoardList {
            page,
            notice,
            grid,
            none,
            add,
            editor_box,
            editor: None,
            drawn: String::new(),
        }
    }

    fn refresh(&mut self, app: &App) {
        match &app.list.notice {
            Some((text, bad)) => {
                self.notice.set_text(text);
                self.notice.set_visible(true);
                if *bad {
                    self.notice.add_css_class("error");
                } else {
                    self.notice.remove_css_class("error");
                }
            }
            // Kept in place, empty, so the list below never moves (#74).
            None => {
                self.notice.set_text(" ");
                self.notice.set_visible(true);
            }
        }
        self.none.set_visible(app.boards.list.is_empty());
        self.add.set_visible(app.list.editing.is_none());
        // "Last visit" ages by the minute.
        let drawn = format!(
            "{:?} {:?} {}",
            app.boards.list,
            app.list.removing,
            crate::now() / 60
        );
        if drawn != self.drawn {
            self.rows(app);
            self.drawn = drawn;
        }
        self.editor(app);
    }

    fn rows(&self, app: &App) {
        while let Some(c) = self.grid.first_child() {
            self.grid.remove(&c);
        }
        if app.boards.list.is_empty() {
            return;
        }
        for (x, h) in ["Board", "Address", "Last visit", "Key"].iter().enumerate() {
            self.grid.attach(&label(h, &["heading"]), x as i32, 0, 1, 1);
        }
        for (i, e) in app.boards.list.iter().enumerate() {
            let y = i as i32 + 1;
            let name = label(&e.name, &["heading"]);
            if !e.notes.is_empty() {
                name.set_tooltip_text(Some(&e.notes));
            }
            let twice = gtk::GestureClick::new();
            twice.connect_pressed(move |_, n, _, _| {
                if n == 2 {
                    act(|a| a.call(i));
                }
            });
            name.add_controller(twice);
            self.grid.attach(&name, 0, y, 1, 1);
            self.grid.attach(&label(&e.address, &["monospace"]), 1, y, 1, 1);
            // Fixed widths, so the buttons stay put as "Last visit"
            // changes from "just now" to "3 days ago" (#58).
            let visit = label(&ago(e.last_visit), &[]);
            visit.set_width_request(130);
            self.grid.attach(&visit, 2, y, 1, 1);
            let key = match &e.pin {
                Some(p) => {
                    let l = label(&p[..p.len().min(14)], &["monospace"]);
                    l.set_tooltip_text(Some(p));
                    l
                }
                None if e.by_name => {
                    let l = label("checked by name", &["dim-label"]);
                    l.set_tooltip_text(Some(
                        "This board has a certificate for its name, checked the usual way on every visit, so it can renew its key without a warning",
                    ));
                    l
                }
                None => label("not yet seen", &["dim-label"]),
            };
            key.set_width_request(130);
            self.grid.attach(&key, 3, y, 1, 1);
            let b = row(4);
            b.append(&tool(
                "call-start-symbolic",
                "Connect",
                "Double-click the name too",
                move || act(|a| a.call(i)),
            ));
            if e.token.is_some() {
                b.append(&tool(
                    "system-switch-user-symbolic",
                    "Someone else",
                    "Sign in with another username this time; this computer still remembers yours",
                    move || act(|a| a.call_as_someone_else(i)),
                ));
            }
            let entry = e.clone();
            b.append(&tool("document-edit-symbolic", "Edit", "", move || {
                let entry = entry.clone();
                act(|a| a.list.editing = Some((Some(i), entry)))
            }));
            if app.list.removing == Some(i) {
                // The question, in place: its buttons keep their words.
                let really = worded(DELETE_ICON, "Really remove", "", move || {
                    act(|a| a.remove_board(i))
                });
                really.add_css_class("destructive-action");
                b.append(&really);
                b.append(&worded("edit-undo-symbolic", "Keep", "", || {
                    act(|a| a.list.removing = None)
                }));
            } else {
                b.append(&tool(DELETE_ICON, "Remove", "Asks first", move || {
                    act(|a| a.list.removing = Some(i))
                }));
            }
            self.grid.attach(&b, 4, y, 1, 1);
        }
    }

    fn editor(&mut self, app: &App) {
        let Some((index, entry)) = &app.list.editing else {
            if self.editor.take().is_some() {
                empty(&self.editor_box);
            }
            return;
        };
        if self.editor.as_ref().is_none_or(|ed| ed.index != *index) {
            empty(&self.editor_box);
            self.editor = Some(BoardEditor::build(&self.editor_box, *index, entry));
        }
        if let Some(ed) = &self.editor {
            let problem = board_problem(entry);
            ed.save.set_sensitive(problem.is_none());
            ed.problem.set_text(problem.as_deref().unwrap_or(""));
        }
    }
}

impl BoardEditor {
    fn build(into: &gtk::Box, index: Option<usize>, entry: &Entry) -> BoardEditor {
        into.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        into.append(&label(
            if index.is_some() {
                "Edit board"
            } else {
                "Add a board"
            },
            &["heading"],
        ));
        let grid = gtk::Grid::builder().row_spacing(6).column_spacing(12).build();
        let field = |y: i32, name: &str, w: &gtk::Widget| {
            let l = label(name, &[]);
            l.set_valign(gtk::Align::Start);
            l.set_margin_top(6);
            grid.attach(&l, 0, y, 1, 1);
            grid.attach(w, 1, y, 1, 1);
        };
        let name = gtk::Entry::builder().text(&entry.name).width_chars(40).build();
        name.connect_changed(|e| {
            let t = e.text().to_string();
            act(|a| {
                if let Some((_, en)) = &mut a.list.editing {
                    en.name = t;
                }
            })
        });
        field(0, "Name", name.upcast_ref());
        let address = gtk::Entry::builder()
            .text(&entry.address)
            .placeholder_text("host or host:port")
            .width_chars(40)
            .build();
        address.connect_changed(|e| {
            let t = e.text().to_string();
            act(|a| {
                if let Some((_, en)) = &mut a.list.editing {
                    en.address = t;
                }
            })
        });
        field(1, "Address", address.upcast_ref());
        let notes = gtk::TextView::builder()
            .wrap_mode(gtk::WrapMode::WordChar)
            .accepts_tab(false)
            .build();
        notes.buffer().set_text(&entry.notes);
        notes.buffer().connect_changed(|b| {
            let t = b.text(&b.start_iter(), &b.end_iter(), false).to_string();
            act(|a| {
                if let Some((_, en)) = &mut a.list.editing {
                    en.notes = t;
                }
            })
        });
        let frame = gtk::Frame::builder()
            .child(
                &gtk::ScrolledWindow::builder()
                    .child(&notes)
                    .min_content_height(64)
                    .build(),
            )
            .build();
        field(2, "Notes", frame.upcast_ref());
        into.append(&grid);
        let save = tool("document-save-symbolic", "Save", "", || act(App::save_board));
        save.add_css_class("suggested-action");
        let problem = label("", &["dim-label"]);
        let r = row(4);
        r.append(&save);
        r.append(&tool(CANCEL_ICON, "Cancel", "", || {
            act(|a| a.list.editing = None)
        }));
        r.append(&problem);
        into.append(&r);
        name.grab_focus();
        BoardEditor { index, save, problem }
    }
}

// ----- the status bar --------------------------------------------------------

struct StatusBar {
    bar: gtk::Box,
    board: gtk::Label,
    user: gtk::Label,
    screen: gtk::Label,
    live: gtk::Label,
    mail: gtk::Label,
    keys: gtk::Label,
    busy: gtk::ToggleButton,
    status: gtk::Label,
}

impl StatusBar {
    fn new() -> StatusBar {
        let bar = row(10);
        pad(&bar, 4);
        bar.set_margin_start(10);
        bar.set_margin_end(10);
        let board = line("", &["heading"]);
        let user = line("", &[]);
        let screen = line("", &[]);
        let live = line("", &[]);
        live.set_hexpand(true);
        let mail = line("", &["heading"]);
        let keys = line("", &["dim-label"]);
        let busy = thea_icons::toggle(
            "notifications-disabled-symbolic",
            "Do not disturb",
            "Turn chat requests away while this is on",
        );
        busy.add_css_class("flat");
        busy.connect_clicked(|_| act(App::toggle_do_not_disturb));
        let status = line("", &["dim-label"]);
        let sep = || gtk::Separator::new(gtk::Orientation::Vertical);
        bar.append(&board);
        bar.append(&sep());
        bar.append(&user);
        bar.append(&sep());
        bar.append(&screen);
        // The latest notice, with its separator, only when there is one.
        let live_box = row(10);
        live_box.append(&sep());
        live_box.append(&live);
        live_box.set_hexpand(true);
        bar.append(&live_box);
        bar.append(&mail);
        bar.append(&keys);
        bar.append(&busy);
        bar.append(&status);
        live.add_css_class("italic");
        StatusBar {
            bar,
            board,
            user,
            screen,
            live,
            mail,
            keys,
            busy,
            status,
        }
    }

    fn refresh(&self, app: &App) {
        let Some(o) = &app.online else { return };
        set_label(&self.board, &o.board_name);
        set_label(&self.user, o.user.as_deref().unwrap_or("not signed in"));
        set_label(
            &self.screen,
            &app.view
                .borrow()
                .screen()
                .map(|s| s.title.clone())
                .unwrap_or_default(),
        );
        let live = o.live.status_line().unwrap_or_default();
        set_label(&self.live, &live);
        if let Some(b) = self.live.parent() {
            b.set_opacity(if live.is_empty() { 0.0 } else { 1.0 });
        }
        let mail = match o.unread_mail {
            0 => String::new(),
            1 => "1 new letter".to_string(),
            n => format!("{n} new letters"),
        };
        set_label(&self.mail, &mail);
        self.mail.set_visible(!mail.is_empty());
        let keys = o
            .keys
            .as_ref()
            .map(|k| k.status().to_string())
            .unwrap_or_default();
        set_label(&self.keys, &keys);
        self.keys.set_visible(!keys.is_empty());
        // Guests can't be asked to chat (T12): "Guest" is the board's name
        // for one, and no member may take it.
        self.busy
            .set_visible(o.user.as_deref().is_some_and(|u| u != "Guest"));
        if self.busy.is_active() != o.live.busy {
            self.busy.set_active(o.live.busy);
        }
        set_label(&self.status, &o.status);
    }
}

// ----- questions -------------------------------------------------------------

/// A question window's body: lines of text, then the buttons.
fn question(
    parent: &gtk::Window,
    title: &str,
    lines: &[gtk::Widget],
    buttons_row: gtk::Box,
    cancel: impl Fn() + 'static,
) -> gtk::Window {
    let body = column(8);
    pad(&body, 18);
    body.set_width_request(380);
    for l in lines {
        body.append(l);
    }
    body.append(&buttons_row);
    modal(Some(parent), title, &body, cancel)
}

fn board_dialog(parent: &gtk::Window, board: &str, kind: &DialogKind) -> gtk::Window {
    match kind {
        DialogKind::Message(text) => {
            let ok = worded(OK_ICON, "OK", "", || act(|a| a.answer_dialog(true)));
            let w = question(
                parent,
                board,
                &[label(text, &[]).upcast()],
                buttons(vec![ok.clone()]),
                || act(|a| a.answer_dialog(true)),
            );
            w.set_default_widget(Some(&ok));
            ok.grab_focus();
            w
        }
        DialogKind::Confirm(text) => {
            let yes = worded(OK_ICON, "Yes", "", || act(|a| a.answer_dialog(true)));
            let no = worded(CANCEL_ICON, "No", "", || act(|a| a.answer_dialog(false)));
            let w = question(
                parent,
                board,
                &[label(text, &[]).upcast()],
                buttons(vec![no, yes.clone()]),
                || act(|a| a.answer_dialog(false)),
            );
            yes.grab_focus();
            w
        }
        DialogKind::Ask { text, max } => {
            let max = (*max as usize).min(10_000);
            let view = gtk::TextView::builder()
                .wrap_mode(gtk::WrapMode::WordChar)
                .accepts_tab(false)
                .build();
            view.buffer().connect_changed(move |b| {
                // At most `max` characters.
                let t = b.text(&b.start_iter(), &b.end_iter(), false);
                if t.chars().count() > max {
                    let cut: String = t.chars().take(max).collect();
                    b.set_text(&cut);
                }
            });
            let scroll = gtk::ScrolledWindow::builder()
                .child(&view)
                .min_content_height(90)
                .min_content_width(420)
                .build();
            let frame = gtk::Frame::builder().child(&scroll).build();
            let v = view.clone();
            let send = worded("mail-send-symbolic", "Send", "", move || {
                let t = text_of(&v);
                act(|a| a.reply_dialog(t))
            });
            send.add_css_class("suggested-action");
            let cancel = worded(CANCEL_ICON, "Cancel", "", || act(|a| a.answer_dialog(false)));
            let w = question(
                parent,
                board,
                &[label(text, &[]).upcast(), frame.upcast()],
                buttons(vec![cancel, send]),
                || act(|a| a.answer_dialog(false)),
            );
            view.grab_focus();
            w
        }
    }
}

fn line_dropped(parent: &gtk::Window, reason: &str) -> gtk::Window {
    let again = worded("call-start-symbolic", "Connect again", "", || act(App::redial));
    again.add_css_class("suggested-action");
    let list = worded("go-previous-symbolic", "Back to the board list", "", || {
        act(App::give_up)
    });
    let w = question(
        parent,
        "The line dropped",
        &[
            label(reason, &[]).upcast(),
            label(
                "Come back soon, and the board takes you back to where you were. Later, or after the board restarts, you sign in again.",
                &[],
            )
            .upcast(),
        ],
        buttons(vec![list, again.clone()]),
        || {},
    );
    again.grab_focus();
    w
}

fn key_warning(parent: &gtk::Window, name: &str, before: &str, now: &str) -> gtk::Window {
    let away = worded("call-stop-symbolic", "Don't connect", "", || {
        act(|a| a.key_answer(false))
    });
    let trust = worded("dialog-password-symbolic", "Trust the new key", "", || {
        act(|a| a.key_answer(true))
    });
    trust.add_css_class("destructive-action");
    let w = question(
        parent,
        "Warning: this board's key has changed",
        &[
            label(
                &format!(
                    "{name} showed a different key from the one it had before. Someone may be pretending to be the board."
                ),
                &["error", "title-4"],
            )
            .upcast(),
            label(
                "Only go on if the admin has told you the key changed, and the new key below is the one they gave you.",
                &[],
            )
            .upcast(),
            label(&format!("Before: {before}"), &["monospace"]).upcast(),
            label(&format!("Now:    {now}"), &["monospace"]).upcast(),
        ],
        buttons(vec![trust, away.clone()]),
        || act(|a| a.key_answer(false)),
    );
    away.grab_focus();
    w
}

fn not_sent(parent: &gtk::Window, what: &str, title: &str, doing: &str) -> gtk::Window {
    let back = worded("go-previous-symbolic", "Go back to it", "", || {
        act(|a| a.leave_answer(false))
    });
    let go = worded(DELETE_ICON, "Throw it away", "", || act(|a| a.leave_answer(true)));
    go.add_css_class("destructive-action");
    let w = question(
        parent,
        "Not sent yet",
        &[
            label("Not sent yet", &["title-3"]).upcast(),
            label(
                &format!("You have {what} in {title} that you haven't sent. {doing} throws it away."),
                &[],
            )
            .upcast(),
        ],
        buttons(vec![go, back.clone()]),
        || act(|a| a.leave_answer(false)),
    );
    back.grab_focus();
    w
}

fn chat_request_window(parent: &gtk::Window, p: &crate::live::ChatAsk) -> gtk::Window {
    let (title, lines) = chat_request_words(p);
    let page = p.page;
    let list: Vec<gtk::Button> = CHAT_ANSWERS
        .iter()
        .map(|(text, tip, answer)| {
            let answer = *answer;
            worded(crate::live::chat_answer_icon(answer), text, tip, move || {
                act(|a| a.answer_chat_request(page, answer))
            })
        })
        .collect();
    let lines: Vec<gtk::Widget> = lines.iter().map(|l| label(l, &[]).upcast()).collect();
    let w = question(parent, title, &lines, buttons(list), || {});
    // A page does not stop the member using the board meanwhile.
    w.set_modal(false);
    w
}

/// The box notices pop up in, at a window's top right, over its contents.
pub fn toast_box() -> gtk::Box {
    let toasts = column(6);
    toasts.set_halign(gtk::Align::End);
    toasts.set_valign(gtk::Align::Start);
    toasts.set_margin_top(8);
    toasts.set_margin_end(16);
    toasts.set_width_request(360);
    toasts
}

/// Puts `now`'s notices in `holder`, newest on top, unless they are the
/// ones `drawn` there already. Clicking one dismisses it everywhere.
pub fn draw_toasts(holder: &gtk::Box, now: &[thea_proto::live::Notice], drawn: &mut Vec<String>) {
    let keys: Vec<String> = now.iter().map(|n| format!("{:?}{}", n.kind, n.text)).collect();
    if keys == *drawn {
        return;
    }
    empty(holder);
    for (i, n) in now.iter().enumerate().rev() {
        let body = column(2);
        body.append(&label(kind_label(n.kind), &["heading"]));
        body.append(&label(&n.text, &[]));
        pad(&body, 6);
        let b = gtk::Button::builder()
            .child(&body)
            .tooltip_text("Click to dismiss")
            .build();
        b.add_css_class("osd");
        b.connect_clicked(move |_| {
            act(|a| {
                if let Some(o) = &mut a.online {
                    o.live.dismiss(i);
                }
            })
        });
        holder.append(&b);
    }
    *drawn = keys;
}
