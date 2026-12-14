//! `thea-conf`, the board's configuration app (plan-m6.md §6.5, D-64): a
//! GTK4 window (Q8) over the board's folder, running or stopped.
//!
//! `thea-conf [board folder]`; without one it opens the last board used.

mod activity_page;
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
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--version" || a == "-V") {
        println!("thea-conf {}", env!("CARGO_PKG_VERSION"));
        return glib::ExitCode::SUCCESS;
    }
    if args.len() > 1 || args.first().is_some_and(|a| a.starts_with('-')) {
        eprintln!("usage: thea-conf [board folder]");
        std::process::exit(2);
    }
    let start = args.first().map(PathBuf::from).or_else(board::last_board);
    let app = gtk::Application::builder()
        .application_id("org.theabbs.Conf")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(move |app| {
        thea_canvas::gtk_view::use_mascot_icon();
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
    let open = gtk::Button::with_label("Open board…");
    open.set_tooltip_text(Some("Open a board folder: the one holding thea-server.toml"));
    header.pack_start(&open);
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

    let body = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    body.append(&sidebar);
    body.append(&gtk::Separator::new(gtk::Orientation::Vertical));
    body.append(&stack);
    let all = gtk::Box::new(gtk::Orientation::Vertical, 0);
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
    match start {
        Some(dir) => open_board(&state, dir),
        None => fill_pages(&state),
    }
    {
        // A restore made elsewhere replaces the database under this window:
        // open the board again, so changes go to the board as it is now.
        let state = state.clone();
        glib::timeout_add_seconds_local(2, move || {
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

/// (Re)builds every page for the open board, or a welcome without one.
pub fn fill_pages(state: &Shared) {
    let stack = state.borrow().stack.clone();
    let shown = stack.visible_child_name();
    while let Some(child) = stack.first_child() {
        stack.remove(&child);
    }
    let has_board = state.borrow().board.is_some();
    for page in Page::ALL {
        let widget = if !has_board {
            ui::placeholder(
                "No board open",
                "Open a board folder with “Open board…”. Make a new board with TheaBBS.sh, or `thea-admin init <folder>`.",
            )
        } else {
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
            }
        };
        stack.add_titled(&widget, Some(page.id()), page.title());
    }
    if let Some(name) = shown {
        stack.set_visible_child_name(&name);
    }
}
