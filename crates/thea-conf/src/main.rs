//! `thea-conf`, the board's configuration app (plan-m6.md §6.5, D-64): a
//! GTK4 window (Q8) over the board's folder, running or stopped.
//!
//! `thea-conf [board folder]`; without one it opens the last board used.

mod activity_page;
mod addons_page;
mod areas_page;
mod backups_page;
mod board_page;
mod documents_page;
mod jobs_page;
mod members_page;
mod messages_page;
mod profile_fields_page;
mod reports_page;
mod split;
mod starter_bookmarks_page;
mod stats_page;
mod templates_page;
mod ui;

use gtk::prelude::*;
use gtk::{gio, glib};
use gtk4 as gtk;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use thea_conf::board::{self, Board};
use thea_conf::pages::Page;
use thea_conf::whats_new;

/// The window's title (Q2).
const TITLE: &str = "TheaBBS Configuration";

/// What every page works on.
pub struct State {
    pub board: Option<Board>,
    pub window: gtk::ApplicationWindow,
    status: gtk::Label,
    subtitle: gtk::Label,
    stack: gtk::Stack,
}

impl std::fmt::Debug for State {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("State")
            .field("board", &self.board)
            .finish_non_exhaustive()
    }
}

pub type Shared = Rc<RefCell<State>>;

impl State {
    /// Says how the last change went, at the bottom of the window.
    pub fn say(&self, result: Result<String, String>) {
        match result {
            Ok(text) => {
                self.status.remove_css_class("error");
                self.status.set_text(&text);
            }
            Err(text) => {
                self.status.add_css_class("error");
                self.status.set_text(&text);
            }
        }
    }
}

fn main() -> glib::ExitCode {
    thea_server::shared_files::share_with_group();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--version" || a == "-V") {
        println!("thea-conf {}", env!("CARGO_PKG_VERSION"));
        return glib::ExitCode::SUCCESS;
    }
    if args.len() > 1 || args.first().is_some_and(|a| a.starts_with('-')) {
        eprintln!("usage: thea-conf [board folder]");
        std::process::exit(2);
    }
    // The board named, else the last one opened, else the packaged one.
    let start = args
        .first()
        .map(PathBuf::from)
        .or_else(board::last_board)
        .or_else(board::system_board);
    let app = gtk::Application::builder()
        .application_id("org.theabbs.Conf")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(move |app| {
        thea_canvas::gtk_view::use_mascot_icon("theabbs-conf");
        thea_icons::install();
        build(app, start.as_deref());
    });
    // The board folder was read above; GTK gets no arguments.
    app.run_with_args(&["thea-conf"])
}

fn build(app: &gtk::Application, start: Option<&Path>) {
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title(TITLE)
        .default_width(1180)
        .default_height(780)
        .build();

    let header = gtk::HeaderBar::new();
    let titles = gtk::Box::new(gtk::Orientation::Vertical, 0);
    titles.set_valign(gtk::Align::Center);
    let title = gtk::Label::new(Some(TITLE));
    title.add_css_class("title");
    let subtitle = gtk::Label::new(Some("No board open"));
    subtitle.add_css_class("subtitle");
    subtitle.add_css_class("dim-label");
    titles.append(&title);
    titles.append(&subtitle);
    header.set_title_widget(Some(&titles));
    let open = thea_icons::tool(
        "document-open-symbolic",
        "Open board…",
        "Open a board folder: the one holding thea-server.toml (Ctrl+O)",
    );
    header.pack_start(&open);
    // The main menu (D-114): What's new, and Check for updates.
    let menu = gio::Menu::new();
    menu.append(Some("What's new"), Some("win.whats-new"));
    menu.append(Some("Check for updates…"), Some("win.check-updates"));
    let main_menu = thea_icons::menu(
        "open-menu-symbolic",
        "Main menu",
        "What's new, and checking for updates",
        menu.upcast_ref(),
    );
    // F10 opens it, as the desktop's own apps do.
    main_menu.set_primary(true);
    header.pack_end(&main_menu);
    window.set_titlebar(Some(&header));

    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_hexpand(true);
    stack.set_vexpand(true);
    let sidebar = gtk::StackSidebar::new();
    sidebar.set_stack(&stack);
    sidebar.set_width_request(220);

    let status = gtk::Label::new(None);
    status.set_xalign(0.0);
    status.set_wrap(true);
    status.set_margin_start(12);
    status.set_margin_end(12);
    status.set_margin_top(6);
    status.set_margin_bottom(6);

    // A newer TheaBBS installed while the board runs (M9 step 9.2).
    let update_bar = gtk::Label::new(None);
    update_bar.set_xalign(0.0);
    update_bar.set_wrap(true);
    update_bar.add_css_class("warning");
    update_bar.set_margin_start(12);
    update_bar.set_margin_end(12);
    update_bar.set_margin_top(8);
    update_bar.set_margin_bottom(8);
    update_bar.set_visible(false);

    let body = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    body.append(&sidebar);
    body.append(&gtk::Separator::new(gtk::Orientation::Vertical));
    body.append(&stack);
    let all = gtk::Box::new(gtk::Orientation::Vertical, 0);
    all.append(&update_bar);
    all.append(&body);
    all.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    all.append(&status);
    window.set_child(Some(&all));

    let state: Shared = Rc::new(RefCell::new(State {
        board: None,
        window: window.clone(),
        status,
        subtitle,
        stack,
    }));
    {
        let state = state.clone();
        open.connect_clicked(move |_| choose_board(&state));
    }
    {
        // Ctrl+O, as the button's tooltip says.
        let keys = gtk::ShortcutController::new();
        keys.set_scope(gtk::ShortcutScope::Global);
        let open = open.clone();
        keys.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("<Control>o"),
            Some(gtk::CallbackAction::new(move |_, _| {
                open.emit_clicked();
                glib::Propagation::Stop
            })),
        ));
        window.add_controller(keys);
    }
    {
        let news = gio::SimpleAction::new("whats-new", None);
        let w = window.clone();
        news.connect_activate(move |_, _| show_news(&w, "What's new", &whats_new::this_version()));
        window.add_action(&news);
        // Asks GitHub only when chosen, and never for a walled garden (D-114).
        let check = gio::SimpleAction::new("check-updates", None);
        let (w, state) = (window.clone(), state.clone());
        check.connect_activate(move |_, _| {
            let walled = state.try_borrow().ok().is_some_and(|s| {
                s.board
                    .as_ref()
                    .is_some_and(|b| b.run(thea_server::join::walled_garden(&b.store)))
            });
            let blocked = walled.then(|| thea_update::WALLED_GARDEN.to_string());
            thea_update::check_for_updates(&w, "thea-conf", blocked);
        });
        window.add_action(&check);
    }
    match start {
        Some(dir) => open_board(&state, dir),
        None => fill_pages(&state),
    }
    {
        // A restore made elsewhere replaces the database under this window:
        // open the board again, so changes go to the board as it is now.
        let state = state.clone();
        glib::timeout_add_seconds_local(2, move || {
            let waiting = state
                .try_borrow()
                .ok()
                .and_then(|s| s.board.as_ref().and_then(update_waiting));
            match waiting {
                Some(version) => {
                    update_bar.set_text(&thea_server::update::message(&version));
                    update_bar.set_visible(true);
                }
                None => update_bar.set_visible(false),
            }
            let dir = state
                .try_borrow()
                .ok()
                .and_then(|s| s.board.as_ref().filter(|b| b.replaced()).map(|b| b.dir.clone()));
            if let Some(dir) = dir {
                open_board(&state, &dir);
                state.borrow().say(Ok(
                    "The board was restored from a backup elsewhere: this shows it as restored.".into(),
                ));
            }
            glib::ControlFlow::Continue
        });
    }
    window.present();
    // Once, on the first open of a newer version (M9 step 9.3).
    let since = whats_new::on_open();
    if !since.is_empty() {
        show_news(&window, "TheaBBS was updated", &since);
    }
}

/// The changelog's `sections` in a window of their own over `parent`.
fn show_news(parent: &gtk::ApplicationWindow, title: &str, sections: &[whats_new::Section]) {
    let text = gtk::Label::new(None);
    if sections.is_empty() {
        text.set_text("This version's changelog has no notes.");
    } else {
        text.set_markup(&whats_new::markup(sections));
    }
    text.set_xalign(0.0);
    text.set_yalign(0.0);
    text.set_wrap(true);
    text.set_margin_start(18);
    text.set_margin_end(18);
    text.set_margin_top(12);
    text.set_margin_bottom(12);
    let scroll = gtk::ScrolledWindow::builder()
        .child(&text)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .build();
    let close = thea_icons::tool("window-close-symbolic", "Close", "Close this window (Escape)");
    close.set_halign(gtk::Align::End);
    close.set_margin_end(12);
    close.set_margin_top(6);
    close.set_margin_bottom(12);
    let all = gtk::Box::new(gtk::Orientation::Vertical, 0);
    all.append(&scroll);
    all.append(&close);
    let win = gtk::Window::builder()
        .title(title)
        .transient_for(parent)
        .modal(true)
        .default_width(720)
        .default_height(560)
        .child(&all)
        .build();
    {
        let win = win.clone();
        close.connect_clicked(move |_| win.close());
    }
    {
        let keys = gtk::ShortcutController::new();
        keys.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("Escape"),
            Some(gtk::CallbackAction::new(|w, _| {
                if let Some(w) = w.downcast_ref::<gtk::Window>() {
                    w.close();
                }
                glib::Propagation::Stop
            })),
        ));
        win.add_controller(keys);
    }
    // Focus on Close, not the text, which would show it all selected.
    win.set_default_widget(Some(&close));
    win.present();
    close.grab_focus();
}

/// Asks for a board folder.
fn choose_board(state: &Shared) {
    let dialog = gtk::FileDialog::builder()
        .title("Open a board folder")
        .modal(true)
        .build();
    let window = state.borrow().window.clone();
    let state = state.clone();
    dialog.select_folder(Some(&window), None::<&gio::Cancellable>, move |picked| {
        if let Ok(Some(dir)) = picked.map(|f| f.path()) {
            open_board(&state, &dir);
        }
    });
}

/// Opens the board in `dir` and builds the pages for it.
pub fn open_board(state: &Shared, dir: &Path) {
    match Board::open(dir) {
        Ok(b) => {
            board::remember(&b.dir);
            let subtitle = format!("{} — {}", b.name(), b.dir.display());
            {
                let mut s = state.borrow_mut();
                s.subtitle.set_text(&subtitle);
                s.board = Some(b);
            }
            fill_pages(state);
            state
                .borrow()
                .say(Ok("Changes reach a running board within a second.".into()));
        }
        Err(e) => {
            fill_pages(state);
            state.borrow().say(Err(e));
        }
    }
}

/// One page as the board is now, or a welcome without a board.
fn build_page(state: &Shared, page: Page) -> gtk::Widget {
    if state.borrow().board.is_none() {
        return ui::placeholder("No board open", &board::no_board_hint());
    }
    match page {
        Page::Board => board_page::build(state),
        Page::Members => members_page::build(state),
        Page::Templates => templates_page::build(state),
        Page::Areas => areas_page::build(state),
        Page::Messages => messages_page::build(state),
        Page::Documents => documents_page::build(state),
        Page::Statistics => stats_page::build(state),
        Page::Activity => activity_page::build(state),
        Page::Scheduler => jobs_page::build(state),
        Page::Backups => backups_page::build(state),
        Page::Addons => addons_page::build(state),
    }
}

/// Builds `page` again into its place in the stack.
fn refill_page(state: &Shared, page: Page) {
    let stack = state.borrow().stack.clone();
    if let Some(holder) = stack.child_by_name(page.id()).and_downcast::<gtk::Box>() {
        while let Some(c) = holder.first_child() {
            holder.remove(&c);
        }
        let widget = build_page(state, page);
        widget.set_hexpand(true);
        widget.set_vexpand(true);
        holder.append(&widget);
    }
}

/// (Re)builds every page for the open board, or a welcome without one.
/// Each page sits in a holder of its own, so it can be built again each
/// time it is shown (the guide test's A14) without the sidebar changing.
pub fn fill_pages(state: &Shared) {
    let stack = state.borrow().stack.clone();
    if stack.first_child().is_none() {
        for page in Page::ALL {
            let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
            stack.add_titled(&holder, Some(page.id()), page.title());
        }
        let state = state.clone();
        stack.connect_visible_child_name_notify(move |s| {
            let Some(page) = s
                .visible_child_name()
                .and_then(|n| Page::ALL.into_iter().find(|p| p.id() == n.as_str()))
            else {
                return;
            };
            // Read again each time it is shown: thea-admin, the terminal or
            // the board itself may have changed things since.
            if let Ok(st) = state.try_borrow() {
                st.status.set_text("");
                st.status.remove_css_class("error");
            }
            refill_page(&state, page);
        });
    }
    for page in Page::ALL {
        refill_page(state, page);
    }
}

/// The newer version installed while the board runs, as the running board
/// noted it (M9 step 9.2); nothing while the board is stopped.
fn update_waiting(board: &Board) -> Option<String> {
    if !thea_server::lock::running(&board.dir) {
        return None;
    }
    let json = board
        .run(board.store.setting(thea_server::update::WAITING))
        .ok()??;
    // A JSON string ("0.9.0"), or null; versions need no escapes.
    let version = json.trim().strip_prefix('"')?.strip_suffix('"')?;
    (!version.is_empty()).then(|| version.to_string())
}
