//! `thea-build`, the screen builder (plan-m10.md, D-91): a GTK4 window on
//! the board's computer that makes and changes the board's screens.
//!
//! `thea-build [board folder] [screen]`; without a folder it opens the
//! board `thea-conf` had last, or the packaged one.

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4 as gtk;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use thea_build::doc::{Dirs, Document, valid_name};
use thea_build::geom;
use thea_build::tree::{self, ItemPath};
use thea_render::fonts::Fonts;
use thea_render::{Renderer, UiState};
use thea_screen::folder::Folder;
use thea_screen::samples::Samples;

const TITLE: &str = "TheaBBS Screen Builder";
/// Space around the canvas, in widget pixels.
const PAD: f64 = 24.0;
/// The grab handles' size, in widget pixels.
const HANDLE: f64 = 7.0;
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
    info: gtk::Label,
    canvas: gtk::DrawingArea,
    scroll: gtk::ScrolledWindow,
    pointer: gtk::Label,
    status: gtk::Label,
    undo: gtk::Button,
    redo: gtk::Button,
    save: gtk::Button,
    /// Set while the item list is filled or selected from code, so its
    /// own selection signal doesn't answer.
    quiet: Rc<std::cell::Cell<bool>>,
}

type Shared = Rc<RefCell<App>>;

fn main() -> glib::ExitCode {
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
        thea_canvas::gtk_view::use_mascot_icon();
        build(app, dirs, fonts, start.as_deref());
    });
    app.run_with_args(&["thea-build"])
}

fn build(app: &gtk::Application, dirs: Dirs, fonts: Fonts, start: Option<&str>) {
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title(TITLE)
        .default_width(1400)
        .default_height(860)
        .build();

    // ----- header -----
    let header = gtk::HeaderBar::new();
    let titles = gtk::Box::new(gtk::Orientation::Vertical, 0);
    titles.set_valign(gtk::Align::Center);
    let title = gtk::Label::new(Some(TITLE));
    title.add_css_class("title");
    let subtitle = gtk::Label::new(Some("No screen open"));
    subtitle.add_css_class("subtitle");
    subtitle.add_css_class("dim-label");
    titles.append(&title);
    titles.append(&subtitle);
    header.set_title_widget(Some(&titles));
    let new = gtk::Button::with_label("New screen…");
    new.set_tooltip_text(Some("Make a new screen, starting blank"));
    let save = gtk::Button::with_label("Save draft");
    save.set_tooltip_text(Some(
        "Save your changes as a draft (Ctrl+S). Members don't see drafts.",
    ));
    let undo = gtk::Button::from_icon_name("edit-undo-symbolic");
    let redo = gtk::Button::from_icon_name("edit-redo-symbolic");
    header.pack_start(&new);
    header.pack_start(&save);
    header.pack_start(&undo);
    header.pack_start(&redo);
    let zoom = gtk::DropDown::from_strings(&ZOOMS.map(|(n, _)| n));
    zoom.set_tooltip_text(Some("Zoom (Ctrl+wheel)"));
    header.pack_end(&zoom);
    window.set_titlebar(Some(&header));

    // ----- left: the board's screens -----
    let screens = gtk::ListBox::new();
    screens.add_css_class("navigation-sidebar");
    let left = side("Screens", &screens);
    left.set_width_request(200);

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
    let right = gtk::Paned::new(gtk::Orientation::Vertical);
    right.set_start_child(Some(&side("Items", &items)));
    right.set_end_child(Some(&side("Selected", &info)));
    right.set_position(460);
    right.set_width_request(300);

    let middle = gtk::Paned::new(gtk::Orientation::Horizontal);
    middle.set_start_child(Some(&scroll));
    middle.set_end_child(Some(&right));
    middle.set_resize_end_child(false);
    middle.set_shrink_end_child(false);
    let body = gtk::Paned::new(gtk::Orientation::Horizontal);
    body.set_start_child(Some(&left));
    body.set_end_child(Some(&middle));
    body.set_resize_start_child(false);
    body.set_shrink_start_child(false);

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

    let ui = Ui {
        window: window.clone(),
        subtitle,
        screens,
        items,
        info,
        canvas,
        scroll,
        pointer,
        status,
        undo,
        redo,
        save,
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
    }));

    fill_screens(&app, &ui);
    connect(&app, &ui, &new, &zoom);
    draw_canvas(&app, &ui);
    canvas_input(&app, &ui);
    keys(&app, &ui);
    match start {
        Some(name) => open(&app, &ui, name),
        None => refresh(&app, &ui),
    }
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
        window.connect_close_request(move |_| {
            if app.borrow().doc.as_ref().is_some_and(|d| d.dirty) {
                save_draft(&app, &ui, true);
            }
            glib::Propagation::Proceed
        });
    }
    window.present();
}

/// A panel with a heading over `child`, scrolling.
fn side(heading: &str, child: &impl IsA<gtk::Widget>) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let h = gtk::Label::new(Some(heading));
    h.add_css_class("heading");
    h.set_xalign(0.0);
    h.set_margin_start(12);
    h.set_margin_top(8);
    h.set_margin_bottom(4);
    b.append(&h);
    let s = gtk::ScrolledWindow::builder()
        .child(child)
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    b.append(&s);
    b
}

fn say(ui: &Ui, result: Result<String, String>) {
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
}

fn connect(app: &Shared, ui: &Ui, new: &gtk::Button, zoom: &gtk::DropDown) {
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
        let (app, ui2) = (app.clone(), ui.clone());
        zoom.connect_selected_notify(move |z| {
            let i = z.selected() as usize;
            app.borrow_mut().zoom = ZOOMS.get(i).map_or(0.0, |(_, f)| *f);
            app.borrow_mut().picture = None;
            size_canvas(&app, &ui2);
        });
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
            app.borrow_mut().selection = picked;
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

/// Opens screen `name`, saving the open one's draft first.
fn open(app: &Shared, ui: &Ui, name: &str) {
    if app.borrow().doc.as_ref().is_some_and(|d| d.dirty) {
        save_draft(app, ui, true);
    }
    let r = Document::open(&app.borrow().dirs, name);
    match r {
        Ok(doc) => {
            let note = match (doc.draft, doc.had_comments) {
                (true, _) => format!("Opened your draft of {name}. Members still see the published screen."),
                (false, true) => format!(
                    "Opened {name}. Its screen.ron has comments, which saving here leaves out (notes on items stay); the published file keeps them until you publish."
                ),
                (false, false) => format!("Opened {name}. Changes go to a draft until you publish."),
            };
            {
                let mut a = app.borrow_mut();
                a.doc = Some(doc);
                a.selection.clear();
                a.picture = None;
                a.generation += 1;
            }
            fill_screens(app, ui);
            refresh(app, ui);
            size_canvas(app, ui);
            say(ui, Ok(note));
        }
        Err(e) => say(ui, Err(format!("{name}: {e}"))),
    }
}

/// Asks for a new screen's name and opens it, blank.
fn ask_new(app: &Shared, ui: &Ui) {
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("e.g. games or menus/games"));
    entry.set_activates_default(true);
    let note = gtk::Label::new(Some(
        "Letters, digits, _ and -, with / for a folder. It's a draft until you publish it.",
    ));
    note.add_css_class("dim-label");
    note.set_wrap(true);
    note.set_xalign(0.0);
    let make = gtk::Button::with_label("Make it");
    make.add_css_class("suggested-action");
    let cancel = gtk::Button::with_label("Cancel");
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    buttons.append(&cancel);
    buttons.append(&make);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_margin_start(16);
    body.set_margin_end(16);
    body.set_margin_top(16);
    body.set_margin_bottom(16);
    body.append(&gtk::Label::new(Some("The new screen's name")));
    body.append(&entry);
    body.append(&note);
    body.append(&buttons);
    let dialog = gtk::Window::builder()
        .title("New screen")
        .transient_for(&ui.window)
        .modal(true)
        .default_width(420)
        .child(&body)
        .build();
    dialog.set_default_widget(Some(&make));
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
        make.connect_clicked(move |_| {
            let name = entry.text().trim().to_string();
            if !valid_name(&name) {
                note.add_css_class("error");
                note.set_text("Not a screen name: letters, digits, _ and -, with / for a folder.");
                return;
            }
            let exists = screen_names(&app.borrow().dirs).iter().any(|(n, _)| *n == name);
            if exists {
                note.add_css_class("error");
                note.set_text("There is a screen of that name already: pick it on the left to change it.");
                return;
            }
            if app.borrow().doc.as_ref().is_some_and(|d| d.dirty) {
                save_draft(&app, &ui, true);
            }
            {
                let mut a = app.borrow_mut();
                a.doc = Some(Document::blank(&name));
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
                Ok(format!("Made {name}, blank. It's a draft until you publish it.")),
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
        Ok(_) => say(
            ui,
            Ok("Saved as a draft. Members still see the published screen.".into()),
        ),
        Err(e) => say(ui, Err(format!("Saving the draft: {e}"))),
    }
    update_buttons(app, ui);
    fill_screens(app, ui);
}

fn undo(app: &Shared, ui: &Ui, back: bool) {
    let what = {
        let mut a = app.borrow_mut();
        let Some(doc) = a.doc.as_mut() else { return };
        let w = if back { doc.undo() } else { doc.redo() };
        a.generation += 1;
        // An item selected may be gone: keep only those still there.
        let screen = a.doc.as_ref().map(|d| d.screen.clone());
        if let Some(s) = screen {
            a.selection.retain(|p| tree::item(&s, p).is_some());
        }
        w
    };
    if let Some(w) = what {
        say(ui, Ok(format!("{} {w}", if back { "Undid" } else { "Redid" })));
    }
    refresh(app, ui);
}

/// Everything shown again after the screen changed.
fn refresh(app: &Shared, ui: &Ui) {
    fill_items(app, ui);
    show_selection(app, ui);
    update_buttons(app, ui);
    let a = app.borrow();
    match &a.doc {
        Some(d) => {
            let mark = if d.dirty { " (changed)" } else { "" };
            ui.subtitle
                .set_text(&format!("{}{mark} — {}", d.name, a.dirs.screens.display()));
            ui.window.set_title(Some(&format!("{} — {TITLE}", d.name)));
        }
        None => ui
            .subtitle
            .set_text(&format!("No screen open — {}", a.dirs.screens.display())),
    }
    drop(a);
    ui.canvas.queue_draw();
}

fn update_buttons(app: &Shared, ui: &Ui) {
    let a = app.borrow();
    let doc = a.doc.as_ref();
    ui.save.set_sensitive(doc.is_some_and(|d| d.dirty));
    ui.undo.set_sensitive(doc.and_then(Document::undo_name).is_some());
    ui.redo.set_sensitive(doc.and_then(Document::redo_name).is_some());
    ui.undo
        .set_tooltip_text(Some(&match doc.and_then(Document::undo_name) {
            Some(w) => format!("Undo {w} (Ctrl+Z)"),
            None => "Nothing to undo".into(),
        }));
    ui.redo
        .set_tooltip_text(Some(&match doc.and_then(Document::redo_name) {
            Some(w) => format!("Redo {w} (Ctrl+Shift+Z)"),
            None => "Nothing to redo".into(),
        }));
}

/// The item list: every item in drawing order, groups indented.
fn fill_items(app: &Shared, ui: &Ui) {
    ui.quiet.set(true);
    while let Some(c) = ui.items.first_child() {
        ui.items.remove(&c);
    }
    let a = app.borrow();
    if let Some(doc) = &a.doc {
        for row in tree::rows(&doc.screen) {
            let label = gtk::Label::new(Some(&row.title));
            label.set_xalign(0.0);
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            label.set_margin_start(6 + 16 * row.path.depth() as i32);
            let r = gtk::ListBoxRow::new();
            r.set_child(Some(&label));
            if row.heading {
                label.add_css_class("dim-label");
                r.set_selectable(false);
                r.set_activatable(false);
            } else {
                r.set_widget_name(&name_of(&row.path));
                if !tree::shows(&doc.screen, &row.path, &a.samples) {
                    label.add_css_class("dim-label");
                    r.set_tooltip_text(Some("Not shown with the sample values now chosen"));
                }
            }
            ui.items.append(&r);
            if a.selection.contains(&row.path) && !row.heading {
                ui.items.select_row(Some(&r));
            }
        }
    }
    drop(a);
    ui.quiet.set(false);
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

/// The "Selected" panel and the status bar's size readout.
fn show_selection(app: &Shared, ui: &Ui) {
    let a = app.borrow();
    let Some(doc) = &a.doc else {
        ui.info.set_text("Open a screen on the left, or make a new one.");
        return;
    };
    let text = match a.selection.as_slice() {
        [] => {
            let (w, h) = doc.screen.canvas();
            let title = if doc.screen.title.is_empty() {
                "(no title)"
            } else {
                &doc.screen.title
            };
            format!(
                "The screen: {title}\nCanvas {w} × {h}\n{} items\n\nClick an item on the canvas or in the list above.",
                tree::rows(&doc.screen).iter().filter(|r| !r.heading).count()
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
    let resolution = thea_screen::resolve::resolve(&doc.name, &doc.shared(), &app.samples, &app.folder);
    let frame = app
        .renderer
        .render(&resolution.screen, &resolution.assets, size, &UiState::default())?;
    let surface = thea_canvas::gtk_view::surface_of(&frame.pixmap)?;
    app.picture = Some((app.generation, size, surface.clone()));
    Some(surface)
}

fn draw_canvas(app: &Shared, ui: &Ui) {
    let (app, ui2) = (app.clone(), ui.clone());
    ui.canvas.set_draw_func(move |area, cr, _, _| {
        let mut a = app.borrow_mut();
        let Some(doc) = &a.doc else {
            return;
        };
        let (cw, ch) = doc.screen.canvas();
        let s = scale_now(&a, &ui2);
        let dev = f64::from(area.scale_factor().max(1));
        let (pw, ph) = (f64::from(cw) * s, f64::from(ch) * s);
        // A shadow under the canvas, then the screen.
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.25);
        cr.rectangle(PAD + 4.0, PAD + 4.0, pw, ph);
        let _ = cr.fill();
        let size = (
            (pw * dev).round().max(1.0) as u32,
            (ph * dev).round().max(1.0) as u32,
        );
        if let Some(pic) = picture(&mut a, size) {
            cr.save().ok();
            cr.translate(PAD, PAD);
            cr.scale(1.0 / dev, 1.0 / dev);
            if cr.set_source_surface(&pic, 0.0, 0.0).is_ok() {
                let _ = cr.paint();
            }
            cr.restore().ok();
        }
        let Some(doc) = &a.doc else { return };
        // The grid.
        let grid = doc.extras.grid;
        if grid.show && grid.size > 0 && f64::from(grid.size) * s >= 6.0 {
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.12);
            cr.set_line_width(1.0);
            let step = f64::from(grid.size) * s;
            let mut x = step;
            while x < pw {
                cr.move_to((PAD + x).round() + 0.5, PAD);
                cr.line_to((PAD + x).round() + 0.5, PAD + ph);
                x += step;
            }
            let mut y = step;
            while y < ph {
                cr.move_to(PAD, (PAD + y).round() + 0.5);
                cr.line_to(PAD + pw, (PAD + y).round() + 0.5);
                y += step;
            }
            let _ = cr.stroke();
        }
        // The canvas edge.
        cr.set_source_rgba(0.5, 0.5, 0.5, 0.8);
        cr.set_line_width(1.0);
        cr.rectangle(PAD - 0.5, PAD - 0.5, pw + 1.0, ph + 1.0);
        let _ = cr.stroke();
        // The selection: a box round each item, the grab handles round all.
        let to = |r: thea_screen::types::Rect| {
            let r = geom::normal(r);
            (
                PAD + f64::from(r.0) * s,
                PAD + f64::from(r.1) * s,
                f64::from(r.2) * s,
                f64::from(r.3) * s,
            )
        };
        let boxes = geom::bounds_of(&doc.screen, &a.selection);
        cr.set_line_width(1.0);
        for r in &boxes {
            let (x, y, w, h) = to(*r);
            cr.set_source_rgba(0.2, 0.6, 1.0, 1.0);
            cr.set_dash(&[4.0, 3.0], 0.0);
            cr.rectangle(x.round() + 0.5, y.round() + 0.5, w.round(), h.round());
            let _ = cr.stroke();
        }
        cr.set_dash(&[], 0.0);
        if let Some(all) = geom::union(boxes) {
            let (x, y, w, h) = to(all);
            for (hx, hy) in handles(x, y, w, h) {
                cr.rectangle(hx - HANDLE / 2.0, hy - HANDLE / 2.0, HANDLE, HANDLE);
                cr.set_source_rgb(1.0, 1.0, 1.0);
                let _ = cr.fill_preserve();
                cr.set_source_rgb(0.2, 0.6, 1.0);
                let _ = cr.stroke();
            }
        }
    });
}

/// The eight grab handles' centers round a box: corners and sides.
fn handles(x: f64, y: f64, w: f64, h: f64) -> [(f64, f64); 8] {
    let (mx, my, x1, y1) = (x + w / 2.0, y + h / 2.0, x + w, y + h);
    [
        (x, y),
        (mx, y),
        (x1, y),
        (x1, my),
        (x1, y1),
        (mx, y1),
        (x, y1),
        (x, my),
    ]
}

/// Widget pixels to canvas units.
fn to_canvas(app: &App, ui: &Ui, x: f64, y: f64) -> (f64, f64) {
    let s = scale_now(app, ui);
    ((x - PAD) / s, (y - PAD) / s)
}

fn canvas_input(app: &Shared, ui: &Ui) {
    let click = gtk::GestureClick::builder().button(gdk::BUTTON_PRIMARY).build();
    {
        let (app, ui2) = (app.clone(), ui.clone());
        click.connect_pressed(move |g, _, x, y| {
            ui2.canvas.grab_focus();
            let add = g
                .current_event_state()
                .intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK);
            let picked = {
                let a = app.borrow();
                let Some(doc) = &a.doc else { return };
                let at = to_canvas(&a, &ui2, x, y);
                geom::pick(&doc.screen, &a.samples, at, false, &|_| false)
            };
            {
                let mut a = app.borrow_mut();
                match (picked, add) {
                    (Some(p), true) => {
                        if let Some(i) = a.selection.iter().position(|s| *s == p) {
                            a.selection.remove(i);
                        } else {
                            a.selection.push(p);
                        }
                    }
                    (Some(p), false) => a.selection = vec![p],
                    (None, true) => {}
                    (None, false) => a.selection.clear(),
                }
            }
            sync_item_list(&app, &ui2);
            show_selection(&app, &ui2);
            ui2.canvas.queue_draw();
        });
    }
    ui.canvas.add_controller(click);

    let motion = gtk::EventControllerMotion::new();
    {
        let (app, ui2) = (app.clone(), ui.clone());
        motion.connect_motion(move |_, x, y| {
            let a = app.borrow();
            if a.doc.is_none() {
                return;
            }
            let (cx, cy) = to_canvas(&a, &ui2, x, y);
            ui2.pointer
                .set_text(&format!("{:>5}, {:>5}", cx.round() as i64, cy.round() as i64));
        });
    }
    {
        let ui2 = ui.clone();
        motion.connect_leave(move |_| ui2.pointer.set_text(""));
    }
    ui.canvas.add_controller(motion);

    // Ctrl+wheel zooms.
    let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    {
        let (app, ui2) = (app.clone(), ui.clone());
        wheel.connect_scroll(move |c, _, dy| {
            if !c.current_event_state().contains(gdk::ModifierType::CONTROL_MASK) {
                return glib::Propagation::Proceed;
            }
            {
                let mut a = app.borrow_mut();
                let now = scale_now(&a, &ui2);
                let next = if dy < 0.0 { now * 1.15 } else { now / 1.15 };
                a.zoom = next.clamp(0.05, 8.0);
                a.picture = None;
            }
            size_canvas(&app, &ui2);
            glib::Propagation::Stop
        });
    }
    ui.canvas.add_controller(wheel);

    // Fit follows the window's size.
    {
        let (app, ui2) = (app.clone(), ui.clone());
        ui.scroll.connect_realize(move |_| size_canvas(&app, &ui2));
    }
    {
        let (app, ui2) = (app.clone(), ui.clone());
        let last = Rc::new(std::cell::Cell::new((0, 0)));
        ui.scroll.add_tick_callback(move |w, _| {
            let now = (w.width(), w.height());
            if now != last.get() {
                last.set(now);
                if app.borrow().zoom == 0.0 {
                    size_canvas(&app, &ui2);
                }
            }
            glib::ControlFlow::Continue
        });
    }
}

fn keys(app: &Shared, ui: &Ui) {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let (app, ui2) = (app.clone(), ui.clone());
    keys.connect_key_pressed(move |_, key, _, mods| {
        let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
        let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
        // Typing in a box keeps its own keys.
        if GtkWindowExt::focus(&ui2.window).is_some_and(|f| f.is::<gtk::Text>()) {
            return glib::Propagation::Proceed;
        }
        match (key, ctrl, shift) {
            (gdk::Key::z | gdk::Key::Z, true, false) => undo(&app, &ui2, true),
            (gdk::Key::z | gdk::Key::Z, true, true) | (gdk::Key::y | gdk::Key::Y, true, _) => {
                undo(&app, &ui2, false)
            }
            (gdk::Key::s | gdk::Key::S, true, _) => save_draft(&app, &ui2, false),
            (gdk::Key::Escape, false, _) => {
                app.borrow_mut().selection.clear();
                sync_item_list(&app, &ui2);
                show_selection(&app, &ui2);
                ui2.canvas.queue_draw();
            }
            (gdk::Key::_0, true, _) => {
                app.borrow_mut().zoom = 0.0;
                size_canvas(&app, &ui2);
            }
            (gdk::Key::_1, true, _) => {
                app.borrow_mut().zoom = 1.0;
                app.borrow_mut().picture = None;
                size_canvas(&app, &ui2);
            }
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    });
    ui.window.add_controller(keys);
}
