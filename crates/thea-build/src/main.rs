//! `thea-build`, the screen builder (plan-m10.md, D-91): a GTK4 window on
//! the board's computer that makes and changes the board's screens.
//!
//! `thea-build [board folder] [screen]`; without a folder it opens the
//! board `thea-conf` had last, or the packaged one.

use gtk::prelude::*;
use gtk::{gio, glib};
use gtk4 as gtk;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;
use thea_build::doc::{Dirs, Document, valid_name};
use thea_build::geom;
use thea_build::tree::{self, ItemPath};
use thea_render::fonts::Fonts;
use thea_render::{Renderer, UiState};
use thea_screen::folder::Folder;
use thea_screen::samples::Samples;

mod boxes;
mod buttons;
mod canvas;
mod checking;
mod helpers;
mod icons;
mod itemlist;
mod look;
mod menus;
mod panel;
mod publishing;
mod seeing;
mod tools;
mod watch;

use canvas::{canvas_input, draw_canvas, grid_menu, keys};

const TITLE: &str = "TheaBBS Screen Builder";
/// Space around the canvas, in widget pixels: the rulers are in it.
const PAD: f64 = 32.0;
/// Drafts save by themselves this often while there are changes.
const AUTOSAVE: Duration = Duration::from_secs(20);
/// The zoom steps offered.
const ZOOMS: [(&str, f64); 9] = [
    ("Fit", 0.0),
    ("25 %", 0.25),
    ("33 %", 0.333),
    ("50 %", 0.5),
    ("67 %", 0.667),
    ("75 %", 0.75),
    ("100 %", 1.0),
    ("150 %", 1.5),
    ("200 %", 2.0),
];

/// What the window works on.
struct App {
    dirs: Dirs,
    folder: Folder,
    doc: Option<Document>,
    samples: Samples,
    renderer: Renderer,
    /// Canvas pixels per canvas unit; 0 fits the canvas to the window.
    zoom: f64,
    selection: Vec<ItemPath>,
    /// The drawn screen, kept until the screen or the size changes.
    picture: Option<(u64, (u32, u32), gtk::cairo::ImageSurface)>,
    /// Goes up with every change to what is drawn.
    generation: u64,
    /// What a drag on the canvas is doing.
    drag: Option<canvas::Drag>,
    /// Lines a drag has lined up with, shown while it lasts (canvas units).
    lines: (Vec<f64>, Vec<f64>),
    /// The rubber band, while one is dragged out.
    band: Option<thea_screen::types::Rect>,
    /// The toolbox's tool chosen, if not the pointer.
    tool: Option<thea_build::make::Tool>,
    /// The snap box chosen by its tab, if any (not an item).
    boxsel: Option<usize>,
    /// Where an item being dragged would snap, shown while it lasts.
    hint: Option<thea_screen::types::Rect>,
    /// What Copy or Cut took, for Paste on this screen or another.
    clip: Option<thea_build::arrange::Clip>,
    /// Pastes since the copy, so each steps further aside.
    pastes: i32,
    /// Space is held: the left button pans.
    space: bool,
    /// The Items list shows what is drawn on top first.
    newest_first: bool,
    /// When a double-click took a point out: the press under it is not a
    /// click on the canvas.
    took_point: Option<std::time::Instant>,
    /// When the open screen's draft is set to be published, if it is.
    set_for: Option<i64>,
    /// What was last seen on disk, to notice changes made elsewhere.
    stamp: watch::Stamp,
    /// The published screen was changed outside the builder while a draft
    /// of it was open: Publish asks first.
    changed_outside: bool,
    /// Who the screen is drawn for (See it as, 10.8).
    viewer: thea_build::seeas::Viewer,
    /// What the board says about flags and powers, read when the builder
    /// opens.
    board: thea_build::seeas::Board,
    /// What the viewer doesn't see is drawn faded (else not at all).
    faded: bool,
    /// Try it: buttons work; the screens gone through, for Back.
    trying: Option<Vec<String>>,
    /// The Tab order mode: how many items were clicked in turn so far.
    tab_mode: Option<u32>,
    /// The screen reader check's window, while open.
    checker: Option<gtk::Window>,
}

impl std::fmt::Debug for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("App")
            .field("dirs", &self.dirs)
            .finish_non_exhaustive()
    }
}

/// The widgets callbacks reach for.
#[derive(Debug, Clone)]
struct Ui {
    window: gtk::ApplicationWindow,
    subtitle: gtk::Label,
    screens: gtk::ListBox,
    items: gtk::ListBox,
    files: gtk::ListBox,
    toolbox: gtk::Box,
    info: gtk::Label,
    canvas: gtk::DrawingArea,
    scroll: gtk::ScrolledWindow,
    pointer: gtk::Label,
    status: gtk::Label,
    /// When the status line was last set: an old message goes at the
    /// next change (#117 A20).
    said_at: Rc<Cell<Option<std::time::Instant>>>,
    undo: gtk::Button,
    redo: gtk::Button,
    zoom: gtk::MenuButton,
    /// The zoom button's value: "Fit", "100 %".
    zoom_label: gtk::Label,
    save: gtk::Button,
    publish: gtk::Button,
    see_as: gtk::MenuButton,
    /// The As button's value: who the screen is drawn for.
    see_as_label: gtk::Label,
    try_it: gtk::ToggleButton,
    /// The Selected panel's fields.
    panel: panel::Panel,
    /// Set while the item list is filled or selected from code, so its
    /// own selection signal doesn't answer.
    quiet: Rc<std::cell::Cell<bool>>,
}

type Shared = Rc<RefCell<App>>;

fn main() -> glib::ExitCode {
    // Screens, drafts and layouts are the board's: closed to everyone else
    // on the computer, as the other programs keep them (#117 A20).
    thea_server::shared_files::share_with_group();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--version" || a == "-V") {
        println!("thea-build {}", env!("CARGO_PKG_VERSION"));
        return glib::ExitCode::SUCCESS;
    }
    if args.first().is_some_and(|a| a == "--help" || a == "-h") {
        println!(
            "usage: thea-build [board folder] [screen]\n\n\
             The TheaBBS screen builder: makes and changes the board's screens in a\n\
             window. Changes are saved as drafts, which members don't see, until\n\
             they are published. Without a board folder it opens the board\n\
             thea-conf had last, or the packaged one in /var/lib/theabbs."
        );
        return glib::ExitCode::SUCCESS;
    }
    if args.len() > 2 || args.first().is_some_and(|a| a.starts_with('-')) {
        eprintln!("usage: thea-build [board folder] [screen]");
        std::process::exit(2);
    }
    let board = args
        .first()
        .map(PathBuf::from)
        .or_else(thea_conf::board::last_board)
        .or_else(thea_conf::board::system_board);
    let Some(board) = board else {
        eprintln!("thea-build: which board? Name its folder: thea-build ~/myboard");
        std::process::exit(2);
    };
    let dirs = match Dirs::of_board(&board) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("thea-build: {e}");
            std::process::exit(1);
        }
    };
    let start = args.get(1).cloned();
    // One builder per board: a second start hands its screen to the first.
    let _lock = match watch::hold(&dirs, start.as_deref()) {
        Ok(Some(lock)) => lock,
        Ok(None) => {
            println!("thea-build: the builder is open for this board already; it is brought forward there.");
            return glib::ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("thea-build: {e}");
            std::process::exit(1);
        }
    };
    let fonts = match Fonts::bundled() {
        Ok(f) => f,
        Err(e) => {
            eprintln!("thea-build: the fonts: {e}");
            std::process::exit(1);
        }
    };
    let app = gtk::Application::builder()
        .application_id("org.theabbs.Build")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let state = Rc::new(RefCell::new(Some((dirs, fonts))));
    app.connect_activate(move |app| {
        let Some((dirs, fonts)) = state.borrow_mut().take() else {
            return;
        };
        thea_canvas::gtk_view::use_mascot_icon("theabbs-build");
        thea_icons::install();
        build(app, dirs, fonts, start.as_deref());
    });
    app.run_with_args(&["thea-build"])
}

fn build(app: &gtk::Application, dirs: Dirs, fonts: Fonts, start: Option<&str>) {
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title(TITLE)
        .build();
    let look = look::Look::load();
    window.set_default_size(look.width, look.height);
    if look.maximized {
        window.maximize();
    }

    // ----- header -----
    let header = gtk::HeaderBar::new();
    let titles = gtk::Box::new(gtk::Orientation::Vertical, 0);
    titles.set_valign(gtk::Align::Center);
    let title = gtk::Label::new(Some(TITLE));
    title.add_css_class("title");
    let subtitle = gtk::Label::new(Some("No screen open"));
    subtitle.add_css_class("subtitle");
    subtitle.add_css_class("dim-label");
    // Room for a long screen name and the time set (#117 A10); if it
    // still doesn't fit, the start goes, so the time stays.
    subtitle.set_ellipsize(gtk::pango::EllipsizeMode::Start);
    subtitle.set_max_width_chars(96);
    titles.append(&title);
    titles.append(&subtitle);
    header.set_title_widget(Some(&titles));
    let new = thea_icons::tool(
        "document-new-symbolic",
        "New screen…",
        "Make a new screen, blank or from a layout",
    );
    let save = thea_icons::tool(
        "document-save-symbolic",
        "Save draft",
        "Save your changes as a draft (Ctrl+S). Members don't see drafts.",
    );
    // Their tips say what they would undo, once a screen is open.
    let undo = thea_icons::tool("edit-undo-symbolic", "Undo", "Nothing to undo");
    let redo = thea_icons::tool("edit-redo-symbolic", "Redo", "Nothing to redo");
    let as_layout = thea_icons::tool(
        "thea-layout-symbolic",
        "Save as layout…",
        "Keep this screen, with its snap boxes, as a layout new screens can start from",
    );
    header.pack_start(&new);
    header.pack_start(&save);
    header.pack_start(&undo);
    header.pack_start(&redo);
    // Filled in once the app is made (menus.rs).
    let history = gtk::MenuButton::new();
    header.pack_start(&history);
    header.pack_start(&as_layout);
    let arrange = gtk::MenuButton::new();
    header.pack_start(&arrange);
    // Its value is the zoom now, whatever set it (the menu, Ctrl+wheel,
    // Ctrl+0, Ctrl+1).
    let (zoom, zoom_label) = buttons::value_menu(
        "thea-zoom-symbolic",
        "Zoom",
        "How big the screen is drawn (Ctrl+wheel; Ctrl+0 fits, Ctrl+1 is 100 %)",
    );
    zoom_label.set_text("Fit");
    {
        let menu = gio::Menu::new();
        for (name, f) in ZOOMS {
            menu.append(Some(name), Some(&format!("win.zoom::{f}")));
        }
        zoom.set_menu_model(Some(&menu));
    }
    // The main menu, rightmost as on the desktop (D-114).
    {
        let menu = gio::Menu::new();
        menu.append(Some("Check for updates…"), Some("win.check-updates"));
        let main_menu = thea_icons::menu(
            "open-menu-symbolic",
            "Main menu",
            "Checking for updates",
            menu.upcast_ref(),
        );
        // F10 opens it, as the desktop's own apps do.
        main_menu.set_primary(true);
        header.pack_end(&main_menu);
        // Asks GitHub only when chosen, and never for a walled garden.
        let check = gio::SimpleAction::new("check-updates", None);
        let w = window.clone();
        let config = dirs.board.join("thea-server.toml");
        check.connect_activate(move |_, _| {
            let blocked =
                thea_server::join::walled_garden_at(&config).then(|| thea_update::WALLED_GARDEN.to_string());
            thea_update::check_for_updates(&w, "thea-build", blocked);
        });
        window.add_action(&check);
    }
    // The Publish button, next, goes in once the app is made.
    let publish_slot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    header.pack_end(&publish_slot);
    header.pack_end(&zoom);
    window.set_titlebar(Some(&header));
    let header_end = header.clone();

    // ----- left: the board's screens -----
    let screens = gtk::ListBox::new();
    screens.add_css_class("navigation-sidebar");
    let toolbox = gtk::Box::new(gtk::Orientation::Vertical, 2);
    toolbox.set_margin_bottom(8);
    let left = gtk::Paned::new(gtk::Orientation::Vertical);
    left.set_start_child(Some(&side("Screens", &screens)));
    left.set_end_child(Some(&side("Toolbox", &toolbox)));
    left.set_position(look.screens);
    left.set_wide_handle(true);
    left.set_width_request(230);

    // ----- middle: the canvas -----
    let canvas = gtk::DrawingArea::new();
    canvas.set_focusable(true);
    canvas.set_halign(gtk::Align::Center);
    canvas.set_valign(gtk::Align::Center);
    let scroll = gtk::ScrolledWindow::builder()
        .child(&canvas)
        .hexpand(true)
        .vexpand(true)
        .build();
    {
        // A click in the gray around the screen takes the keys back from a
        // panel's field, so Ctrl+Z and the arrows work on the screen again.
        let click = gtk::GestureClick::new();
        click.set_button(0);
        let c = canvas.clone();
        click.connect_pressed(move |_, _, _, _| {
            c.grab_focus();
        });
        scroll.add_controller(click);
    }

    // ----- right: the items and the selected one -----
    let items = gtk::ListBox::new();
    items.add_css_class("navigation-sidebar");
    items.set_selection_mode(gtk::SelectionMode::Multiple);
    let info = gtk::Label::new(None);
    info.set_xalign(0.0);
    info.set_yalign(0.0);
    info.set_wrap(true);
    info.set_selectable(false);
    info.set_margin_start(12);
    info.set_margin_end(12);
    info.set_margin_top(6);
    let files = gtk::ListBox::new();
    files.add_css_class("navigation-sidebar");
    // A click chooses a file; a double-click puts it on the screen.
    files.set_activate_on_single_click(false);
    let tabs = gtk::Notebook::new();
    let items_scroll = gtk::ScrolledWindow::builder()
        .child(&items)
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    tabs.append_page(&items_scroll, Some(&gtk::Label::new(Some("Items"))));
    let right = gtk::Paned::new(gtk::Orientation::Vertical);
    right.set_start_child(Some(&tabs));
    let props_panel = panel::Panel::new(&info);
    right.set_end_child(Some(&side("Selected", &props_panel.root)));
    right.set_position(look.items);
    right.set_wide_handle(true);
    right.set_width_request(300);

    let middle = gtk::Paned::new(gtk::Orientation::Horizontal);
    middle.set_start_child(Some(&scroll));
    middle.set_end_child(Some(&right));
    middle.set_resize_end_child(false);
    middle.set_shrink_end_child(false);
    middle.set_wide_handle(true);
    {
        // The right dock's width comes back once the middle knows its own.
        let (placed, right_w) = (std::cell::Cell::new(false), look.right);
        middle.connect_max_position_notify(move |m| {
            if !placed.get() && m.width() > right_w {
                placed.set(true);
                m.set_position(m.width() - right_w);
            }
        });
    }
    let body = gtk::Paned::new(gtk::Orientation::Horizontal);
    body.set_start_child(Some(&left));
    body.set_end_child(Some(&middle));
    body.set_resize_start_child(false);
    body.set_shrink_start_child(false);
    body.set_wide_handle(true);
    body.set_position(look.left);

    // ----- status bar -----
    let status = gtk::Label::new(None);
    status.set_xalign(0.0);
    status.set_hexpand(true);
    status.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let pointer = gtk::Label::new(None);
    pointer.add_css_class("dim-label");
    pointer.add_css_class("monospace");
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 18);
    bar.set_margin_start(12);
    bar.set_margin_end(12);
    bar.set_margin_top(6);
    bar.set_margin_bottom(6);
    bar.append(&status);
    bar.append(&pointer);

    let all = gtk::Box::new(gtk::Orientation::Vertical, 0);
    all.append(&body);
    all.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    all.append(&bar);
    window.set_child(Some(&all));

    let (see_as, see_as_label) =
        buttons::value_menu("avatar-default-symbolic", "As", "Who the screen is drawn for");
    let ui = Ui {
        window: window.clone(),
        subtitle,
        screens,
        items,
        files,
        toolbox,
        info,
        canvas,
        scroll,
        pointer,
        status,
        said_at: Rc::default(),
        undo,
        redo,
        zoom: zoom.clone(),
        zoom_label,
        save,
        publish: thea_icons::tool(
            "thea-publish-symbolic",
            "Publish",
            "Check the screen and put it where members see it (Ctrl+Shift+P)",
        ),
        see_as,
        see_as_label,
        try_it: thea_icons::toggle(
            "media-playback-start-symbolic",
            "Try it",
            "See the screen as a member does, with no grid or boxes, and its buttons working: they go to other screens and set flags (Esc stops)",
        ),
        panel: props_panel,
        quiet: Rc::new(std::cell::Cell::new(false)),
    };
    let app = Rc::new(RefCell::new(App {
        folder: Folder::new(&dirs.screens),
        dirs,
        doc: None,
        samples: Samples::default(),
        renderer: Renderer::new(fonts),
        zoom: 0.0,
        selection: Vec::new(),
        picture: None,
        generation: 0,
        drag: None,
        lines: (Vec::new(), Vec::new()),
        band: None,
        tool: None,
        boxsel: None,
        hint: None,
        clip: None,
        pastes: 0,
        space: false,
        newest_first: look.newest_first,
        took_point: None,
        set_for: None,
        stamp: watch::Stamp::default(),
        changed_outside: false,
        viewer: thea_build::seeas::Viewer::nobody(),
        board: thea_build::seeas::Board::default(),
        faded: look.faded,
        trying: None,
        tab_mode: None,
        checker: None,
    }));

    fill_screens(&app, &ui);
    connect(&app, &ui, &new);
    publish_slot.append(&publishing::header(&app, &ui));
    header_end.pack_end(&grid_menu(&app, &ui));
    seeing::load_board(&app);
    header_end.pack_end(&seeing::header(&app, &ui));
    seeing::connect(&app, &ui);
    checking::install(&app, &ui);
    checking::connect(&app, &ui);
    let menu = menus::install(&app, &ui);
    menus::arrange_button(&arrange, &menu);
    menus::context_menu(&app, &ui, &menu);
    menus::history_button(&app, &ui, &history);
    panel::connect(&app, &ui);
    itemlist::connect(&app, &ui);
    {
        let (app, ui) = (app.clone(), ui.clone());
        as_layout.connect_clicked(move |_| ask_layout(&app, &ui));
    }
    tools::fill_toolbox(&app, &ui);
    tabs.append_page(
        &tools::files_panel(&app, &ui),
        Some(&gtk::Label::new(Some("Files"))),
    );
    draw_canvas(&app, &ui);
    canvas_input(&app, &ui);
    keys(&app, &ui);
    match start {
        Some(name) => {
            open(&app, &ui, name);
        }
        None => refresh(&app, &ui),
    }
    watch::start(&app, &ui);
    {
        let (app, ui) = (app.clone(), ui.clone());
        glib::timeout_add_local(AUTOSAVE, move || {
            if app.borrow().doc.as_ref().is_some_and(|d| d.dirty) {
                save_draft(&app, &ui, true);
            }
            glib::ControlFlow::Continue
        });
    }
    {
        // Closing never loses work: the draft is saved first.
        let (app, ui) = (app.clone(), ui.clone());
        let (body, middle, left, right) = (body.clone(), middle.clone(), left.clone(), right.clone());
        window.connect_close_request(move |w| {
            if app.borrow().doc.as_ref().is_some_and(|d| d.dirty) {
                save_draft(&app, &ui, true);
            }
            // The size and the docks as they were left, for next time.
            let (width, height) = w.default_size();
            look::Look {
                width,
                height,
                maximized: w.is_maximized(),
                left: body.position(),
                screens: left.position(),
                right: middle.width() - middle.position(),
                items: right.position(),
                newest_first: app.borrow().newest_first,
                faded: app.borrow().faded,
            }
            .save();
            glib::Propagation::Proceed
        });
    }
    ui.canvas.update_property(&[
        gtk::accessible::Property::Label("The screen being built"),
        gtk::accessible::Property::Description(
            "Arrow keys move the selected items, Tab goes to the next item, Delete removes them",
        ),
    ]);
    window.present();
}

/// A panel with a heading over `child`, scrolling.
/// A drop-down whose button cuts a long choice short with … at `chars`
/// wide (so neither a choice nor a narrow dock makes it wider); the list
/// shows the choices whole.
pub(crate) fn short_drop(choices: &[&str], chars: i32) -> gtk::DropDown {
    let drop = gtk::DropDown::from_strings(choices);
    let factory = |short: bool| {
        let f = gtk::SignalListItemFactory::new();
        f.connect_setup(move |_, item| {
            let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
                return;
            };
            let l = gtk::Label::new(None);
            l.set_xalign(0.0);
            if short {
                l.set_ellipsize(gtk::pango::EllipsizeMode::End);
                l.set_max_width_chars(chars);
                l.set_width_chars(chars.min(6));
            }
            item.set_child(Some(&l));
        });
        f.connect_bind(|_, item| {
            let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
                return;
            };
            if let (Some(l), Some(s)) = (
                item.child().and_downcast::<gtk::Label>(),
                item.item().and_downcast::<gtk::StringObject>(),
            ) {
                l.set_text(&s.string());
            }
        });
        f
    };
    drop.set_factory(Some(&factory(true)));
    drop.set_list_factory(Some(&factory(false)));
    drop
}

fn side(heading: &str, child: &impl IsA<gtk::Widget>) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let h = gtk::Label::new(Some(heading));
    h.add_css_class("heading");
    h.set_xalign(0.0);
    h.set_margin_start(12);
    h.set_margin_top(8);
    h.set_margin_bottom(4);
    b.append(&h);
    // Scrolling sideways if it must: a wide panel never widens the dock
    // by itself (the guide test's A12); the dock is as wide as it's set.
    let s = gtk::ScrolledWindow::builder()
        .child(child)
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .build();
    b.append(&s);
    b
}

fn say(ui: &Ui, result: Result<String, String>) {
    ui.said_at.set(Some(std::time::Instant::now()));
    match result {
        Ok(t) => {
            ui.status.remove_css_class("error");
            ui.status.set_text(&t);
        }
        Err(t) => {
            ui.status.add_css_class("error");
            ui.status.set_text(&t);
        }
    }
}

/// The board's screens, and drafts of screens not published yet.
fn screen_names(dirs: &Dirs) -> Vec<(String, bool)> {
    let published = Folder::new(&dirs.screens).screens();
    let drafts = Folder::new(&dirs.drafts).screens();
    let mut all: Vec<(String, bool)> = published
        .iter()
        .map(|n| (n.clone(), drafts.contains(n)))
        .collect();
    for d in drafts {
        if !published.contains(&d) {
            all.push((d, true));
        }
    }
    all.sort();
    all
}

fn fill_screens(app: &Shared, ui: &Ui) {
    while let Some(c) = ui.screens.first_child() {
        ui.screens.remove(&c);
    }
    let names = screen_names(&app.borrow().dirs);
    let open = app.borrow().doc.as_ref().map(|d| d.name.clone());
    for (name, draft) in names {
        let label = gtk::Label::new(Some(&if draft {
            format!("{name}  ·  draft")
        } else {
            name.clone()
        }));
        label.set_xalign(0.0);
        let row = gtk::ListBoxRow::new();
        row.set_child(Some(&label));
        row.set_widget_name(&name);
        ui.screens.append(&row);
        if open.as_deref() == Some(name.as_str()) {
            ui.screens.select_row(Some(&row));
        }
    }
    if open.is_none() {
        ui.screens.unselect_all();
    }
    watch::seen(app);
}

/// The screens the list shows now, as (name, is a draft).
fn listed_screens(ui: &Ui) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut row = ui.screens.first_child();
    while let Some(r) = row {
        let draft = r
            .first_child()
            .and_downcast::<gtk::Label>()
            .is_some_and(|l| l.text().ends_with("draft"));
        out.push((r.widget_name().to_string(), draft));
        row = r.next_sibling();
    }
    out
}

fn connect(app: &Shared, ui: &Ui, new: &gtk::Button) {
    {
        // Back to the builder: screens made by hand, by thea-admin or by
        // another builder show up at once (#117 A20).
        let (app, ui2) = (app.clone(), ui.clone());
        ui.window.connect_is_active_notify(move |w| {
            if w.is_active() && listed_screens(&ui2) != screen_names(&app.borrow().dirs) {
                fill_screens(&app, &ui2);
            }
        });
    }
    {
        let (app, ui2) = (app.clone(), ui.clone());
        ui.screens.connect_row_activated(move |_, row| {
            let name = row.widget_name().to_string();
            open(&app, &ui2, &name);
        });
    }
    {
        let (app, ui2) = (app.clone(), ui.clone());
        new.connect_clicked(move |_| ask_new(&app, &ui2));
    }
    {
        let (app, ui2) = (app.clone(), ui.clone());
        ui.save.connect_clicked(move |_| save_draft(&app, &ui2, false));
    }
    {
        let (app, ui2) = (app.clone(), ui.clone());
        ui.undo.connect_clicked(move |_| undo(&app, &ui2, true));
    }
    {
        let (app, ui2) = (app.clone(), ui.clone());
        ui.redo.connect_clicked(move |_| undo(&app, &ui2, false));
    }
    {
        let action = gio::SimpleAction::new("zoom", Some(glib::VariantTy::STRING));
        let (app, ui2) = (app.clone(), ui.clone());
        action.connect_activate(move |_, v| {
            if let Some(f) = v.and_then(|v| v.str()).and_then(|s| s.parse().ok()) {
                set_zoom(&app, &ui2, f);
            }
        });
        ui.window.add_action(&action);
    }
    {
        // A plain click selects that row alone (Ctrl or Shift add): the
        // rows' drag source would otherwise leave the others selected.
        let click = gtk::GestureClick::new();
        click.set_button(1);
        click.connect_released(|g, n, _, y| {
            let mods = g.current_event_state();
            if n != 1
                || mods.intersects(gtk::gdk::ModifierType::CONTROL_MASK | gtk::gdk::ModifierType::SHIFT_MASK)
            {
                return;
            }
            let Some(list) = g.widget().and_then(|w| w.downcast::<gtk::ListBox>().ok()) else {
                return;
            };
            let Some(row) = list.row_at_y(y as i32).filter(|r| r.is_selectable()) else {
                return;
            };
            glib::idle_add_local_once(move || {
                if list.selected_rows().len() > 1 || !row.is_selected() {
                    list.unselect_all();
                    list.select_row(Some(&row));
                }
            });
        });
        ui.items.add_controller(click);
    }
    {
        let (app, ui2) = (app.clone(), ui.clone());
        ui.items.connect_selected_rows_changed(move |list| {
            if ui2.quiet.get() {
                return;
            }
            let picked: Vec<ItemPath> = list
                .selected_rows()
                .iter()
                .filter_map(|r| path_of(&r.widget_name()))
                .collect();
            // In the order chosen, not the list's: "the first selected"
            // (Same size) is the one picked first.
            let mut a = app.borrow_mut();
            let mut order: Vec<ItemPath> = a
                .selection
                .iter()
                .filter(|p| picked.contains(p))
                .cloned()
                .collect();
            for p in picked {
                if !order.contains(&p) {
                    order.push(p);
                }
            }
            a.selection = order;
            drop(a);
            show_selection(&app, &ui2);
            ui2.canvas.queue_draw();
        });
    }
    {
        // The fitted size follows the window.
        let (app, ui2) = (app.clone(), ui.clone());
        ui.scroll
            .connect_notify_local(Some("width-request"), move |_, _| size_canvas(&app, &ui2));
    }
}

/// An item path as a row's widget name ("1.T0", "1.E2") and back.
fn name_of(path: &ItemPath) -> String {
    path.0
        .iter()
        .map(|s| {
            let l = match s.list {
                tree::List::Top => "",
                tree::List::Then => "T",
                tree::List::Else => "E",
            };
            format!("{l}{}", s.index)
        })
        .collect::<Vec<_>>()
        .join(".")
}

fn path_of(name: &str) -> Option<ItemPath> {
    let mut steps = Vec::new();
    for part in name.split('.') {
        let (list, num) = match part.chars().next()? {
            'T' => (tree::List::Then, &part[1..]),
            'E' => (tree::List::Else, &part[1..]),
            _ => (tree::List::Top, part),
        };
        steps.push(tree::Step {
            list,
            index: num.parse().ok()?,
        });
    }
    Some(ItemPath(steps))
}

/// Opens screen `name`, saving the open one's draft first. Says whether
/// it could be opened.
fn open(app: &Shared, ui: &Ui, name: &str) -> bool {
    if app.borrow().doc.as_ref().is_some_and(|d| d.dirty) {
        save_draft(app, ui, true);
    }
    let r = Document::open(&app.borrow().dirs, name);
    match r {
        Ok(doc) => {
            let note = match (doc.draft, doc.had_comments) {
                (true, _) if !app.borrow().dirs.published(name).exists() => {
                    format!("Opened your draft of {name}, not published yet: members don't see it.")
                }
                (true, _) if watch::draft_behind(&app.borrow().dirs, name) => format!(
                    "Opened your draft of {name}. The published screen was changed after this draft was last saved: Publish will ask before replacing it, and keeps it in Versions published…."
                ),
                (true, _) => format!("Opened your draft of {name}. Members still see the published screen."),
                (false, true) => format!(
                    "Opened {name}. Its screen.ron has comments, which saving here leaves out (notes on items stay); the published file keeps them until you publish."
                ),
                (false, false) => format!("Opened {name}. Changes go to a draft until you publish."),
            };
            {
                let mut a = app.borrow_mut();
                a.set_for = a.dirs.places().scheduled(name);
                a.changed_outside = false;
                a.doc = Some(doc);
                a.selection.clear();
                a.picture = None;
                a.generation += 1;
            }
            fill_screens(app, ui);
            refresh(app, ui);
            size_canvas(app, ui);
            say(ui, Ok(note));
            true
        }
        Err(e) => {
            // The list stays on the screen that is open.
            fill_screens(app, ui);
            publishing::offer_last_good(app, ui, name, &e);
            false
        }
    }
}

/// Asks for a new screen's name and opens it, blank.
/// What a new screen starts from.
#[derive(Debug, Clone)]
enum Start {
    Blank,
    /// One of the board's layouts, by name.
    Own(String),
    /// One TheaBBS comes with, by its place in the list.
    Builtin(usize),
}

/// Save as layout: the open screen kept in `screen-layouts/`.
fn ask_layout(app: &Shared, ui: &Ui) {
    let Some(current) = app.borrow().doc.as_ref().map(|d| d.name.replace('/', "-")) else {
        say(ui, Err("Open a screen first.".into()));
        return;
    };
    let entry = gtk::Entry::new();
    entry.set_text(&current);
    entry.set_activates_default(true);
    let note = gtk::Label::new(Some(
        "New screens can start from it (New screen…, Start from). Everything on this screen goes in: its background, items, pictures and snap boxes. Layouts are files in screen-layouts/ in the board folder, so they can be copied to other boards.",
    ));
    note.set_wrap(true);
    note.set_xalign(0.0);
    note.add_css_class("dim-label");
    let keep = thea_icons::worded("document-save-symbolic", "Save the layout");
    keep.add_css_class("suggested-action");
    let cancel = thea_icons::worded("window-close-symbolic", "Cancel");
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    buttons.append(&cancel);
    buttons.append(&keep);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_margin_start(16);
    body.set_margin_end(16);
    body.set_margin_top(16);
    body.set_margin_bottom(16);
    body.append(
        &gtk::Label::builder()
            .label("The layout's name")
            .xalign(0.0)
            .build(),
    );
    body.append(&entry);
    body.append(&note);
    body.append(&buttons);
    let dialog = gtk::Window::builder()
        .title("Save as layout")
        .transient_for(&ui.window)
        .modal(true)
        .default_width(460)
        .child(&body)
        .build();
    buttons::escape_closes(dialog.upcast_ref());
    dialog.set_default_widget(Some(&keep));
    {
        let dialog = dialog.clone();
        cancel.connect_clicked(move |_| dialog.close());
    }
    {
        let (app, ui, dialog, entry, note) = (
            app.clone(),
            ui.clone(),
            dialog.clone(),
            entry.clone(),
            note.clone(),
        );
        keep.connect_clicked(move |_| {
            // Spaces become _, as in change_password.
            let name = entry.text().split_whitespace().collect::<Vec<_>>().join("_");
            if !valid_name(&name) || name.contains('/') {
                note.add_css_class("error");
                note.set_text("Not a layout name: letters, digits, _ and -.");
                return;
            }
            let r = {
                let a = app.borrow();
                a.doc.as_ref().map(|d| d.save_layout(&a.dirs, &name))
            };
            match r {
                Some(Ok(path)) => {
                    let typed = entry.text().trim().to_string();
                    let renamed = if typed == name {
                        String::new()
                    } else {
                        format!(" (a layout name has no spaces: {typed:?} is kept as {name})")
                    };
                    say(
                        &ui,
                        Ok(format!(
                            "Saved the layout {name}{renamed}, in {}.",
                            path.display()
                        )),
                    );
                    dialog.close();
                }
                Some(Err(e)) => {
                    note.add_css_class("error");
                    note.set_text(&e);
                }
                None => dialog.close(),
            }
        });
    }
    dialog.present();
}

fn ask_new(app: &Shared, ui: &Ui) {
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("e.g. games or menus/games"));
    entry.set_activates_default(true);
    // Start from: blank, a layout of the board's, or one TheaBBS comes with.
    let own = app.borrow().dirs.layout_names();
    let mut starts: Vec<(String, Start)> = vec![("Blank".to_string(), Start::Blank)];
    starts.extend(
        own.into_iter()
            .map(|n| (format!("{n} (your layout)"), Start::Own(n))),
    );
    starts.extend(
        thea_build::layouts::BUILTIN
            .iter()
            .enumerate()
            .map(|(i, b)| (format!("{}: {}", b.name, b.about), Start::Builtin(i))),
    );
    let names: Vec<&str> = starts.iter().map(|(n, _)| n.as_str()).collect();
    // A long name is cut short, so choosing one doesn't widen the dialog
    // (and move its buttons).
    let from = short_drop(&names, 40);
    let note = gtk::Label::new(Some(
        "Lower-case letters, digits, _ and -, with / for a folder. It's a draft until you publish it.",
    ));
    note.add_css_class("dim-label");
    note.set_wrap(true);
    note.set_xalign(0.0);
    let make = thea_icons::worded("document-new-symbolic", "Make it");
    make.add_css_class("suggested-action");
    let cancel = thea_icons::worded("window-close-symbolic", "Cancel");
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    buttons.append(&cancel);
    buttons.append(&make);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_margin_start(16);
    body.set_margin_end(16);
    body.set_margin_top(16);
    body.set_margin_bottom(16);
    body.append(
        &gtk::Label::builder()
            .label("The new screen's name")
            .xalign(0.0)
            .build(),
    );
    body.append(&entry);
    let from_label = gtk::Label::new(Some("Start from"));
    from_label.set_xalign(0.0);
    from_label.set_mnemonic_widget(Some(&from));
    body.append(&from_label);
    body.append(&from);
    body.append(&note);
    body.append(&buttons);
    let dialog = gtk::Window::builder()
        .title("New screen")
        .transient_for(&ui.window)
        .modal(true)
        .default_width(420)
        .child(&body)
        .build();
    buttons::escape_closes(dialog.upcast_ref());
    dialog.set_default_widget(Some(&make));
    {
        let dialog = dialog.clone();
        cancel.connect_clicked(move |_| dialog.close());
    }
    {
        let (app, ui, dialog, entry, note, from) = (
            app.clone(),
            ui.clone(),
            dialog.clone(),
            entry.clone(),
            note.clone(),
            from.clone(),
        );
        make.connect_clicked(move |_| {
            // Names are lower case, and spaces become _ (as in
            // change_password): the note says so before anything is made.
            let typed = entry.text().trim().to_string();
            let name = typed.split_whitespace().collect::<Vec<_>>().join("_").to_lowercase();
            if !valid_name(&name) {
                note.add_css_class("error");
                note.set_text("Not a screen name: letters, digits, _ and -, with / for a folder.");
                return;
            }
            if name.len() > 64 {
                note.add_css_class("error");
                note.set_text("That name is too long: 64 letters at most.");
                return;
            }
            let exists = screen_names(&app.borrow().dirs).iter().any(|(n, _)| *n == name);
            if exists {
                note.add_css_class("error");
                note.set_text("There is a screen of that name already: pick it on the left to change it.");
                return;
            }
            if name != typed && note.text() != format!("It will be called {name}: press Make it again.") {
                note.remove_css_class("error");
                note.set_text(&format!("It will be called {name}: press Make it again."));
                return;
            }
            if app.borrow().doc.as_ref().is_some_and(|d| d.dirty) {
                save_draft(&app, &ui, true);
            }
            let start = starts
                .get(from.selected() as usize)
                .map_or(Start::Blank, |(_, s)| s.clone());
            let made = match &start {
                Start::Blank => Ok(Document::blank(&name)),
                Start::Own(l) => thea_screen::package::Package::load(&app.borrow().dirs.layout(l))
                    .map(|p| Document::from_layout(&name, p))
                    .map_err(|e| e.to_string()),
                Start::Builtin(i) => thea_build::layouts::BUILTIN[*i]
                    .package()
                    .map(|p| Document::from_layout(&name, p)),
            };
            let doc = match made {
                Ok(d) => d,
                Err(e) => {
                    note.add_css_class("error");
                    note.set_text(&format!("That layout can't be read: {e}"));
                    return;
                }
            };
            {
                let mut a = app.borrow_mut();
                a.doc = Some(doc);
                a.selection.clear();
                a.picture = None;
                a.generation += 1;
            }
            save_draft(&app, &ui, true);
            fill_screens(&app, &ui);
            refresh(&app, &ui);
            size_canvas(&app, &ui);
            say(
                &ui,
                Ok(match start {
                    Start::Blank => format!("Made {name}, blank. It's a draft until you publish it."),
                    _ => format!(
                        "Made {name} from a layout: drop buttons, pictures and text into its orange snap boxes. It's a draft until you publish it."
                    ),
                }),
            );
            dialog.close();
        });
    }
    dialog.present();
}

fn save_draft(app: &Shared, ui: &Ui, quietly: bool) {
    let dirs = app.borrow().dirs.clone();
    let r = {
        let mut a = app.borrow_mut();
        let Some(doc) = a.doc.as_mut() else { return };
        doc.save_draft(&dirs)
    };
    match r {
        Ok(_) if quietly => {}
        Ok(_) => {
            let published = app
                .borrow()
                .doc
                .as_ref()
                .is_some_and(|d| dirs.places().published(&d.name).exists());
            say(
                ui,
                Ok(if published {
                    "Saved as a draft. Members still see the published screen.".into()
                } else {
                    "Saved as a draft. Members see it once you publish it.".into()
                }),
            )
        }
        Err(e) => say(ui, Err(format!("Saving the draft: {e}"))),
    }
    // A draft set to be published goes as it is then: say so if a screen
    // reader would miss something now.
    let set_for = app.borrow().set_for;
    let missing = checking::needs(app).len();
    if let Some(at) = set_for
        && missing == 0
    {
        let found = publishing::open_problems(app);
        if !found.is_empty() {
            say(
                ui,
                Err(format!(
                    "This draft is set to be published on {}, but the board found {} in it: it stays a draft then unless {} fixed (Publish lists {}).",
                    publishing::when(at),
                    if found.len() == 1 {
                        "a problem".to_string()
                    } else {
                        format!("{} problems", found.len())
                    },
                    if found.len() == 1 { "it is" } else { "they are" },
                    if found.len() == 1 { "it" } else { "them" },
                )),
            );
        }
    }
    if let Some(at) = set_for
        && missing > 0
    {
        say(
            ui,
            Err(format!(
                "This draft is set to be published on {}, but {} for screen readers (Screen reader check…): the board won't publish it then until they have words.",
                publishing::when(at),
                if missing == 1 {
                    "1 thing needs words".to_string()
                } else {
                    format!("{missing} things need words")
                }
            )),
        );
    }
    update_buttons(app, ui);
    set_subtitle(app, ui);
    fill_screens(app, ui);
}

fn undo(app: &Shared, ui: &Ui, back: bool) {
    let what = {
        let mut a = app.borrow_mut();
        let Some(doc) = a.doc.as_mut() else { return };
        let before = doc.screen.clone();
        let w = if back { doc.undo() } else { doc.redo() };
        a.generation += 1;
        // The selection follows its items to where they are now (an item
        // gone leaves it); what came back is selected, as it was.
        if let Some(now) = a.doc.as_ref().map(|d| d.screen.clone()) {
            let back = tree::came_back(&before, &now);
            a.selection = if back.is_empty() {
                tree::follow_selection(&before, &now, &a.selection)
            } else {
                back
            };
        }
        w
    };
    if let Some(w) = what {
        say(ui, Ok(format!("{} {w}", if back { "Undid" } else { "Redid" })));
    }
    refresh(app, ui);
}

/// A message older than this goes when the screen changes again.
const STALE: std::time::Duration = std::time::Duration::from_secs(4);

/// Clears the status line if what it says is old news.
fn clear_stale(ui: &Ui) {
    if ui.said_at.get().is_some_and(|t| t.elapsed() > STALE) {
        ui.said_at.set(None);
        ui.status.remove_css_class("error");
        ui.status.set_text("");
    }
}

/// Everything shown again after the screen changed.
fn refresh(app: &Shared, ui: &Ui) {
    clear_stale(ui);
    itemlist::fill(app, ui);
    tools::fill_files(app, ui);
    show_selection(app, ui);
    update_buttons(app, ui);
    set_subtitle(app, ui);
    // Undo may have changed the canvas's size.
    size_canvas(app, ui);
    checking::follow(app, ui);
}

/// The line under the window's name: the screen and where it stands (the
/// board's folder is in its tooltip, so a time set always fits).
fn set_subtitle(app: &Shared, ui: &Ui) {
    let a = app.borrow();
    ui.subtitle.set_tooltip_text(Some(&format!(
        "Screens of the board in {}",
        a.dirs.screens.display()
    )));
    match &a.doc {
        Some(d) => {
            let mark = if d.dirty { " (changed)" } else { "" };
            let status = publishing::status(d.draft || d.dirty, a.set_for);
            ui.subtitle.set_text(&format!("{}{mark}{status}", d.name));
            ui.window.set_title(Some(&format!("{} — {TITLE}", d.name)));
        }
        None => {
            ui.subtitle.set_text("No screen open");
            ui.window.set_title(Some(TITLE));
        }
    }
}

fn update_buttons(app: &Shared, ui: &Ui) {
    let a = app.borrow();
    let doc = a.doc.as_ref();
    ui.save.set_sensitive(doc.is_some_and(|d| d.dirty));
    // Menu entries that would do nothing are grayed (#117 C13).
    let changed = doc.is_some_and(|d| d.draft || d.dirty);
    for (name, on) in [
        ("publish", changed),
        ("publish-at", changed),
        ("publish-cancel", a.set_for.is_some()),
        ("throw-away", changed),
        ("versions", doc.is_some()),
        ("delete-screen", doc.is_some()),
    ] {
        if let Some(action) = ui.window.lookup_action(name).and_downcast::<gio::SimpleAction>() {
            action.set_enabled(on);
        }
    }
    ui.undo.set_sensitive(doc.and_then(Document::undo_name).is_some());
    ui.redo.set_sensitive(doc.and_then(Document::redo_name).is_some());
    thea_icons::name_it(
        &ui.undo,
        "Undo",
        &match doc.and_then(Document::undo_name) {
            Some(w) => format!("Undo {w} (Ctrl+Z)"),
            None => "Nothing to undo".into(),
        },
    );
    thea_icons::name_it(
        &ui.redo,
        "Redo",
        &match doc.and_then(Document::redo_name) {
            Some(w) => format!("Redo {w} (Ctrl+Shift+Z)"),
            None => "Nothing to redo".into(),
        },
    );
}

/// Selects in the item list what the canvas selected.
fn sync_item_list(app: &Shared, ui: &Ui) {
    ui.quiet.set(true);
    let selected: Vec<String> = app.borrow().selection.iter().map(name_of).collect();
    let mut first = None;
    let mut child = ui.items.first_child();
    while let Some(c) = child {
        if let Ok(row) = c.clone().downcast::<gtk::ListBoxRow>() {
            let name = row.widget_name().to_string();
            if row.is_selectable() {
                if selected.contains(&name) {
                    ui.items.select_row(Some(&row));
                    first.get_or_insert(row);
                } else {
                    ui.items.unselect_row(&row);
                }
            }
        }
        child = c.next_sibling();
    }
    ui.quiet.set(false);
    if let Some(row) = first {
        scroll_to(&ui.items, &row);
    }
}

/// Scrolls the list so `row` is in sight, if it isn't.
fn scroll_to(list: &gtk::ListBox, row: &gtk::ListBoxRow) {
    // A list just filled again is laid out (and put back where it was
    // scrolled) a moment later: wait for that, a few tries at most.
    let (list, row) = (list.clone(), row.clone());
    let tries = std::cell::Cell::new(0);
    // Low priority: after the list's own idle putting its scroll back.
    glib::timeout_add_local_full(Duration::from_millis(20), glib::Priority::LOW, move || {
        tries.set(tries.get() + 1);
        if row.height() == 0 && tries.get() < 10 {
            return glib::ControlFlow::Continue;
        }
        scroll_now(&list, &row);
        glib::ControlFlow::Break
    });
}

fn scroll_now(list: &gtk::ListBox, row: &gtk::ListBoxRow) {
    let Some(scroll) = list.ancestor(gtk::ScrolledWindow::static_type()) else {
        return;
    };
    let Ok(scroll) = scroll.downcast::<gtk::ScrolledWindow>() else {
        return;
    };
    let Some(at) = row.compute_point(list, &gtk::graphene::Point::new(0.0, 0.0)) else {
        return;
    };
    let adj = scroll.vadjustment();
    let (top, h) = (f64::from(at.y()), f64::from(row.height()));
    if top < adj.value() || top + h > adj.value() + adj.page_size() {
        adj.set_value((top - adj.page_size() / 3.0).max(0.0));
    }
}

/// The "Selected" panel, and which edit and arrange actions can be used.
fn show_selection(app: &Shared, ui: &Ui) {
    show_info(app, ui);
    menus::update(app, ui);
    panel::show(app, ui);
}

fn show_info(app: &Shared, ui: &Ui) {
    let a = app.borrow();
    let Some(doc) = &a.doc else {
        ui.info.set_text("Open a screen on the left, or make a new one.");
        return;
    };
    if let Some(text) = a.boxsel.and_then(|i| boxes::describe(&a, i)) {
        ui.info.set_text(&text);
        return;
    }
    let text = match a.selection.as_slice() {
        [] => {
            format!(
                "The screen's settings ({} items). Click an item on the canvas or in the list above to change it instead.",
                tree::paths(&doc.screen).len()
            )
        }
        [one] => match tree::item(&doc.screen, one) {
            Some(item) => {
                let place = geom::bounds(item).map_or("No place of its own on the canvas".to_string(), |r| {
                    format!("At {}, {}  ·  {} × {}", r.0, r.1, r.2, r.3)
                });
                format!("{}\n{place}", tree::title(item))
            }
            None => String::new(),
        },
        many => {
            let around = geom::union(geom::bounds_of(&doc.screen, many));
            match around {
                Some(r) => format!(
                    "{} items\nTogether at {}, {}  ·  {} × {}",
                    many.len(),
                    r.0,
                    r.1,
                    r.2,
                    r.3
                ),
                None => format!("{} items", many.len()),
            }
        }
    };
    ui.info.set_text(&text);
}

/// Canvas pixels per canvas unit now.
fn scale_now(app: &App, ui: &Ui) -> f64 {
    if app.zoom > 0.0 {
        return app.zoom;
    }
    let Some(doc) = &app.doc else { return 1.0 };
    let (cw, ch) = doc.screen.canvas();
    let (w, h) = (f64::from(ui.scroll.width()), f64::from(ui.scroll.height()));
    if w < 10.0 || h < 10.0 {
        return 0.5;
    }
    ((w - 2.0 * PAD) / f64::from(cw))
        .min((h - 2.0 * PAD) / f64::from(ch))
        .max(0.05)
}

/// Zooms to `zoom` (0 fits the window) and says so on the zoom button.
fn set_zoom(app: &Shared, ui: &Ui, zoom: f64) {
    {
        let mut a = app.borrow_mut();
        a.zoom = zoom;
        a.picture = None;
    }
    // Near enough to a named zoom: its name, so the button and the menu agree.
    let label = match ZOOMS.iter().find(|(_, f)| (*f - zoom).abs() < 0.01) {
        Some((name, _)) => (*name).to_string(),
        None => format!("{} %", (zoom * 100.0).round()),
    };
    ui.zoom_label.set_text(&label);
    thea_icons::name_it(
        &ui.zoom,
        "Zoom",
        &format!("Now {label}. How big the screen is drawn (Ctrl+wheel; Ctrl+0 fits, Ctrl+1 is 100 %)"),
    );
    size_canvas(app, ui);
}

fn size_canvas(app: &Shared, ui: &Ui) {
    let a = app.borrow();
    let Some(doc) = &a.doc else { return };
    let (cw, ch) = doc.screen.canvas();
    let s = scale_now(&a, ui);
    ui.canvas
        .set_content_width((f64::from(cw) * s + 2.0 * PAD).round() as i32);
    ui.canvas
        .set_content_height((f64::from(ch) * s + 2.0 * PAD).round() as i32);
    drop(a);
    ui.canvas.queue_draw();
}

/// The screen drawn at `size` device pixels, from the cache when nothing
/// changed.
fn picture(app: &mut App, size: (u32, u32)) -> Option<gtk::cairo::ImageSurface> {
    if let Some((generation, s, pic)) = &app.picture
        && *generation == app.generation
        && *s == size
    {
        return Some(pic.clone());
    }
    let doc = app.doc.as_ref()?;
    let resolution = thea_screen::resolve::resolve(
        &doc.name,
        &if app.trying.is_some() {
            doc.as_members_see_it()
        } else {
            doc.shared()
        },
        &app.samples,
        &app.folder,
    );
    let frame = app
        .renderer
        .render(&resolution.screen, &resolution.assets, size, &UiState::default())?;
    let mut surface = thea_canvas::gtk_view::surface_of(&frame.pixmap)?;
    // What this viewer doesn't see, faded over it (See it as, 10.8).
    let doc = app.doc.as_ref()?;
    let ghost = (app.faded && app.trying.is_none())
        .then(|| tree::not_showing(&doc.screen, &app.samples, &|p| doc.hidden(p)))
        .flatten();
    if let Some(ghost) = ghost {
        let pkg = Arc::new(thea_screen::package::Package {
            source: String::new(),
            screen: ghost,
            assets: doc.assets.clone(),
            builder: None,
        });
        let r = thea_screen::resolve::resolve(&doc.name, &pkg, &app.samples, &app.folder);
        if let Some(over) = app
            .renderer
            .render(&r.screen, &r.assets, size, &UiState::default())
            .and_then(|f| thea_canvas::gtk_view::surface_of(&f.pixmap))
            && let Ok(both) =
                gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, size.0 as i32, size.1 as i32)
            && let Ok(cr) = gtk::cairo::Context::new(&both)
        {
            if cr.set_source_surface(&surface, 0.0, 0.0).is_ok() {
                let _ = cr.paint();
            }
            if cr.set_source_surface(&over, 0.0, 0.0).is_ok() {
                let _ = cr.paint_with_alpha(FADED);
            }
            drop(cr);
            surface = both;
        }
    }
    app.picture = Some((app.generation, size, surface.clone()));
    Some(surface)
}

/// How strongly what the viewer doesn't see shows through.
const FADED: f64 = 0.3;
