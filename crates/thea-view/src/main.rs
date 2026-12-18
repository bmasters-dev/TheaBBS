//! Opens screen packages and draws them, for screen authors (docs/plan-m0-m1.md §1.3).
//!
//! `thea-view <screen folder> [start screen]`, or `thea-view path/to/x.screen`.
//! Redraws on resize and whenever a file in the folder is saved. GTK4 (D-65).

mod viewer;

use gtk::prelude::*;
use gtk::{gio, glib};
use gtk4 as gtk;
use std::cell::{OnceCell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::time::Duration;
use thea_canvas::gtk_view::{ScreenArea, menu_model};
use thea_canvas::{Input, ScreenView, transition};
use thea_render::Renderer;
use thea_render::fonts::Fonts;
use thea_screen::Folder;
use thea_screen::resolve::RMenu;
use thea_screen::samples;
use viewer::{Dialog, Viewer};

const WATCH_EVERY: Duration = Duration::from_millis(500);
/// The side panel's width.
const PANEL: i32 = 320;

fn main() -> glib::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--version" || a == "-V") {
        println!("thea-view {}", env!("CARGO_PKG_VERSION"));
        return glib::ExitCode::SUCCESS;
    }
    if args.is_empty() || args.len() > 2 || args[0].starts_with('-') {
        eprintln!("usage: thea-view <screen folder> [start screen]\n       thea-view <path/to/name.screen>");
        std::process::exit(2);
    }
    let (root, start) = where_to_start(Path::new(&args[0]), args.get(1).map(String::as_str));
    let fonts = match Fonts::bundled() {
        Ok(f) => f,
        Err(e) => {
            eprintln!("thea-view: cannot load the bundled fonts: {e}");
            std::process::exit(1);
        }
    };
    let app = gtk::Application::builder()
        .application_id("org.theabbs.View")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.set_accels_for_action("win.back", &["<Alt>Left"]);
    app.set_accels_for_action("win.forward", &["<Alt>Right"]);
    app.set_accels_for_action("win.home", &["<Alt>Home"]);
    app.set_accels_for_action("win.reload", &["<Control>r"]);
    let parts = RefCell::new(Some((
        Viewer::new(Folder::new(&root), &start),
        Renderer::new(fonts),
    )));
    app.connect_activate(move |app| {
        thea_canvas::gtk_view::use_mascot_icon("theabbs-view");
        if let Some((viewer, renderer)) = parts.borrow_mut().take() {
            build(app, viewer, renderer);
        }
    });
    // The folder and screen were read above; GTK gets no arguments.
    app.run_with_args(&["thea-view"])
}

/// The folder and first screen from the command line.
fn where_to_start(path: &Path, start: Option<&str>) -> (PathBuf, String) {
    if let Some(stem) = path
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_suffix(".screen"))
    {
        let root = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let root = if root.as_os_str().is_empty() {
            PathBuf::from(".")
        } else {
            root
        };
        return (root, start.unwrap_or(stem).to_string());
    }
    let folder = Folder::new(path);
    let start = start.map(str::to_string).unwrap_or_else(|| {
        let all = folder.screens();
        ["sign_in", "welcome", "main"]
            .iter()
            .find(|n| all.iter().any(|s| s == *n))
            .map(|n| n.to_string())
            .or_else(|| all.first().cloned())
            .unwrap_or_else(|| "welcome".into())
    });
    (path.to_path_buf(), start)
}

/// The window's parts that change.
struct Ui {
    window: gtk::ApplicationWindow,
    screens: gtk::StringList,
    pick: gtk::DropDown,
    menubar: gtk::PopoverMenuBar,
    no_menus: gtk::Label,
    info: gtk::Box,
    conditions: gtk::Box,
    flags: gtk::Box,
    show_samples: gtk::CheckButton,
    rest: gtk::Box,
    links: gtk::Box,
    notes: gtk::Box,
}

/// What the parts of the window last showed, so they are only rebuilt
/// when it changes (rebuilding a text box would lose the typing).
#[derive(Default, PartialEq)]
struct Drawn {
    generation: Option<u64>,
    screens: Vec<String>,
    menus: Option<Vec<RMenu>>,
    flags: Option<Vec<String>>,
    rest: Option<(bool, Vec<String>)>,
    notes: Option<Vec<String>>,
}

struct App {
    viewer: Viewer,
    area: ScreenArea,
    ui: Ui,
    /// The viewer's generation and moves the view last showed.
    seen: (u64, u64),
    watched: u64,
    screens: Vec<String>,
    drawn: Drawn,
    dialog_open: bool,
    me: Weak<RefCell<App>>,
}

type Shared = Rc<RefCell<App>>;

/// Runs `f` on the app and brings the window up to date, unless the app is
/// busy already (a widget changed while the window was being updated).
fn with(app: &Weak<RefCell<App>>, f: impl FnOnce(&mut App)) {
    let Some(app) = app.upgrade() else { return };
    let Ok(mut a) = app.try_borrow_mut() else { return };
    f(&mut a);
    a.update();
}

fn button(label: &str, tip: &str) -> gtk::Button {
    let b = gtk::Button::with_label(label);
    if !tip.is_empty() {
        b.set_tooltip_text(Some(tip));
    }
    b
}

fn label(text: &str, classes: &[&str]) -> gtk::Label {
    let l = gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .selectable(true)
        .build();
    for c in classes {
        l.add_css_class(c);
    }
    l
}

fn column() -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, 4)
}

fn empty(b: &gtk::Box) {
    while let Some(c) = b.first_child() {
        b.remove(&c);
    }
}

fn build(gapp: &gtk::Application, viewer: Viewer, renderer: Renderer) {
    let window = gtk::ApplicationWindow::builder()
        .application(gapp)
        .title("thea-view")
        .default_width(1280)
        .default_height(800)
        .build();
    let slot: Rc<OnceCell<Weak<RefCell<App>>>> = Rc::new(OnceCell::new());
    let area = {
        let slot = slot.clone();
        ScreenArea::new(ScreenView::new(renderer), move |inputs| {
            if let Some(app) = slot.get() {
                with(app, |a| a.input(inputs));
            }
        })
    };

    // Toolbar.
    let back = button("Back", "Alt+Left");
    let forward = button("Forward", "Alt+Right");
    let home = button("Home", "Alt+Home");
    let reload = button("Reload", "Ctrl+R; saving a file reloads too");
    let screens = gtk::StringList::new(&[]);
    let pick = gtk::DropDown::builder().model(&screens).build();
    pick.set_tooltip_text(Some("Go to a screen in this folder"));
    let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    toolbar.set_margin_start(6);
    toolbar.set_margin_end(6);
    toolbar.set_margin_top(6);
    for w in [&back, &forward, &home, &reload] {
        toolbar.append(w);
    }
    toolbar.append(&gtk::Separator::new(gtk::Orientation::Vertical));
    toolbar.append(&pick);

    // The screen's own menus. Always there, so the picture keeps its size
    // from screen to screen (transitions need both pictures the same size).
    let menubar = gtk::PopoverMenuBar::from_model(None::<&gio::MenuModel>);
    let no_menus = label("no menus", &["dim-label"]);
    no_menus.set_selectable(false);
    no_menus.set_margin_start(8);
    let menus = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    menus.set_height_request(34);
    menus.append(&menubar);
    menus.append(&no_menus);

    // Side panel.
    let panel = column();
    panel.set_margin_start(10);
    panel.set_margin_end(10);
    panel.set_margin_top(10);
    panel.set_margin_bottom(10);
    let info = column();
    let mouse = label("mouse  off the canvas", &["monospace"]);
    let conditions = column();
    let flags = column();
    let show_samples = gtk::CheckButton::with_label("Sample values in placeholders");
    let rest = column();
    let links = column();
    let transitions = gtk::StringList::new(&["Preview transition…"]);
    let kinds = transition::all();
    for t in &kinds {
        transitions.append(&format!("{t:?}"));
    }
    let preview = gtk::DropDown::builder().model(&transitions).build();
    let notes_head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    notes_head.append(&label("Notes", &["heading"]));
    let clear_notes = button("Clear", "");
    clear_notes.add_css_class("flat");
    notes_head.append(&clear_notes);
    let notes = column();
    let sep = || gtk::Separator::new(gtk::Orientation::Horizontal);
    panel.append(&info);
    panel.append(&sep());
    panel.append(&mouse);
    panel.append(&sep());
    panel.append(&conditions);
    panel.append(&flags);
    panel.append(&sep());
    panel.append(&show_samples);
    panel.append(&rest);
    panel.append(&sep());
    panel.append(&links);
    panel.append(&sep());
    panel.append(&preview);
    panel.append(&sep());
    panel.append(&notes_head);
    panel.append(&notes);
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&panel)
        .width_request(PANEL)
        .build();

    let paned = gtk::Paned::builder()
        .orientation(gtk::Orientation::Horizontal)
        .start_child(&area.widget)
        .end_child(&scroll)
        .resize_end_child(false)
        .shrink_end_child(false)
        .shrink_start_child(false)
        .position(1280 - PANEL)
        .vexpand(true)
        .build();
    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page.append(&toolbar);
    page.append(&menus);
    page.append(&paned);
    window.set_child(Some(&page));

    let watched = viewer.folder.fingerprint();
    let app: Shared = Rc::new_cyclic(|me| {
        RefCell::new(App {
            viewer,
            area: area.clone(),
            ui: Ui {
                window: window.clone(),
                screens,
                pick: pick.clone(),
                menubar,
                no_menus,
                info,
                conditions,
                flags,
                show_samples: show_samples.clone(),
                rest,
                links,
                notes,
            },
            seen: (u64::MAX, 0),
            watched,
            screens: Vec::new(),
            drawn: Drawn::default(),
            dialog_open: false,
            me: me.clone(),
        })
    });
    let _ = slot.set(Rc::downgrade(&app));
    let weak = Rc::downgrade(&app);
    {
        let mut a = app.borrow_mut();
        a.screens = a.viewer.folder.screens();
        a.seen.1 = a.viewer.moves;
    }

    // Window actions, for the toolbar and the shortcuts.
    let act = |name: &str, f: fn(&mut App)| {
        let a = gio::SimpleAction::new(name, None);
        let weak = weak.clone();
        a.connect_activate(move |_, _| with(&weak, f));
        window.add_action(&a);
    };
    act("back", |a| a.viewer.back());
    act("forward", |a| a.viewer.forward());
    act("home", |a| a.viewer.go_home());
    act("reload", |a| a.viewer.reload());
    back.set_action_name(Some("win.back"));
    forward.set_action_name(Some("win.forward"));
    home.set_action_name(Some("win.home"));
    reload.set_action_name(Some("win.reload"));
    let chosen = gio::SimpleAction::new("screen-menu", Some(glib::VariantTy::UINT32));
    {
        let weak = weak.clone();
        chosen.connect_activate(move |_, v| {
            if let Some(c) = v.and_then(|v| v.get::<u32>()) {
                with(&weak, |a| a.viewer.press(c));
            }
        });
    }
    window.add_action(&chosen);

    {
        let weak = weak.clone();
        pick.connect_selected_notify(move |d| {
            let i = d.selected();
            with(&weak, |a| {
                if let Some(s) = a.screens.get(i as usize).cloned()
                    && s != a.viewer.name()
                {
                    a.viewer.goto(&s);
                }
            });
        });
    }
    {
        let weak = weak.clone();
        show_samples.connect_toggled(move |c| {
            let on = c.is_active();
            with(&weak, |a| a.viewer.show_samples(on));
        });
    }
    {
        let area = area.clone();
        preview.connect_selected_notify(move |d| {
            let i = d.selected() as usize;
            if i > 0 {
                if let Some(kind) = kinds.get(i - 1) {
                    area.view.borrow_mut().preview(*kind, 900);
                    area.refresh();
                }
                d.set_selected(0);
            }
        });
    }
    {
        let weak = weak.clone();
        clear_notes.connect_clicked(move |_| with(&weak, |a| a.viewer.notes.clear()));
    }
    {
        let motion = gtk::EventControllerMotion::new();
        let (v, m) = (area.view.clone(), mouse.clone());
        let show = move || {
            m.set_text(&match v.borrow().mouse {
                Some((x, y)) => format!("mouse  x {x:.0}  y {y:.0}"),
                None => "mouse  off the canvas".to_string(),
            })
        };
        motion.connect_motion(move |_, _, _| show());
        let m = mouse.clone();
        motion.connect_leave(move |_| m.set_text("mouse  off the canvas"));
        area.widget.add_controller(motion);
    }
    {
        let weak = weak.clone();
        glib::timeout_add_local(WATCH_EVERY, move || {
            if weak.upgrade().is_none() {
                return glib::ControlFlow::Break;
            }
            with(&weak, App::watch);
            glib::ControlFlow::Continue
        });
    }

    app.borrow_mut().update();
    // Everything else holds the app weakly; the window keeps it while open.
    window.connect_destroy(move |_| drop(app.clone()));
    window.present();
    area.widget.grab_focus();
}

impl App {
    fn watch(&mut self) {
        let now = self.viewer.folder.fingerprint();
        if now != self.watched {
            self.watched = now;
            self.screens = self.viewer.folder.screens();
            self.viewer.reload();
        }
    }

    fn input(&mut self, inputs: Vec<Input>) {
        for i in inputs {
            match i {
                Input::Press(c) | Input::AnyKey { control: c, .. } => self.viewer.press(c),
                // The video is in a board's library: it plays in the terminal (D-113).
                Input::Video { .. } => {}
            }
            // A press can open a message; the rest wait until it is answered.
            if self.viewer.dialog.is_some() {
                break;
            }
        }
    }

    /// Hands the viewer's screen to the view, and brings the window's
    /// other parts up to date, after anything happened.
    fn update(&mut self) {
        self.sync();
        self.toolbar();
        self.side_panel();
        self.dialog();
    }

    fn sync(&mut self) {
        let now = (self.viewer.generation, self.viewer.moves);
        let mut view = self.area.view.borrow_mut();
        if now != self.seen {
            let moved = now.1 != self.seen.1;
            self.seen = now;
            match &self.viewer.shown {
                Ok(s) => view.set(s.resolution.screen.clone(), s.resolution.assets.clone(), moved),
                Err((_, e)) => view.clear(Some(format!("This screen did not load:\n\n{e}"))),
            }
        }
        for (c, on) in std::mem::take(&mut self.viewer.selects) {
            view.select(c, on);
        }
        drop(view);
        self.area.refresh();
    }

    fn toolbar(&mut self) {
        let ui = &self.ui;
        let enable = |name: &str, on: bool| {
            if let Some(a) = ui.window.lookup_action(name)
                && let Ok(a) = a.downcast::<gio::SimpleAction>()
            {
                a.set_enabled(on);
            }
        };
        enable("back", self.viewer.can_go_back());
        enable("forward", self.viewer.can_go_forward());
        if self.drawn.screens != self.screens {
            let names: Vec<&str> = self.screens.iter().map(String::as_str).collect();
            ui.screens.splice(0, ui.screens.n_items(), &names);
            self.drawn.screens = self.screens.clone();
        }
        let at = self
            .screens
            .iter()
            .position(|s| s == self.viewer.name())
            .map_or(gtk::INVALID_LIST_POSITION, |i| i as u32);
        if ui.pick.selected() != at {
            ui.pick.set_selected(at);
        }
        let menus = match &self.viewer.shown {
            Ok(s) => s.resolution.screen.menus.clone(),
            Err(_) => Vec::new(),
        };
        if self.drawn.menus.as_ref() != Some(&menus) {
            ui.menubar
                .set_menu_model(Some(&menu_model(&menus, "win.screen-menu")));
            ui.no_menus.set_visible(menus.is_empty());
            self.drawn.menus = Some(menus);
        }
    }

    fn side_panel(&mut self) {
        let weak = self.me.clone();
        let ui = &self.ui;
        let (conds, names, placeholders, links, timers) = match &self.viewer.shown {
            Ok(s) => (
                s.conditions.clone(),
                s.names.clone(),
                s.placeholders.clone(),
                s.links.clone(),
                s.resolution.timers.clone(),
            ),
            Err(_) => Default::default(),
        };
        if self.drawn.generation != Some(self.viewer.generation) {
            self.drawn.generation = Some(self.viewer.generation);
            empty(&ui.info);
            match &self.viewer.shown {
                Err((name, e)) => {
                    ui.info.append(&label(name, &["title-4"]));
                    ui.info.append(&label(e, &["error"]));
                }
                Ok(s) => {
                    let title = &s.resolution.screen.title;
                    ui.info.append(&label(
                        if title.is_empty() { &s.name } else { title },
                        &["title-4"],
                    ));
                    ui.info.append(&label(
                        &format!(
                            "{}  ·  canvas {} × {}  ·  {} assets",
                            s.name,
                            s.resolution.screen.canvas.0,
                            s.resolution.screen.canvas.1,
                            s.package.assets.len()
                        ),
                        &[],
                    ));
                    ui.info.append(&label(
                        &self.viewer.folder.root().display().to_string(),
                        &["dim-label"],
                    ));
                    for p in &s.problems {
                        ui.info.append(&label(p, &["error"]));
                    }
                    let (names, other): (Vec<&String>, Vec<&String>) = s
                        .resolution
                        .warnings
                        .iter()
                        .partition(|w| w.starts_with("unknown placeholder"));
                    for w in other {
                        ui.info.append(&label(w, &["warning"]));
                    }
                    if !names.is_empty() {
                        ui.info.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
                        ui.info
                            .append(&label("Placeholders (shown as their names)", &["heading"]));
                        for n in names {
                            ui.info.append(&label(
                                n.trim_start_matches("unknown placeholder").trim(),
                                &["monospace"],
                            ));
                        }
                    }
                }
            }
            empty(&ui.conditions);
            ui.conditions.append(&label("Conditions", &["heading"]));
            if conds.is_empty() {
                ui.conditions.append(&label("none", &["dim-label"]));
            }
            for c in &conds {
                ui.conditions.append(&label(c, &["monospace", "dim-label"]));
            }
            empty(&ui.links);
            ui.links.append(&label("Goes to", &["heading"]));
            if links.is_empty() {
                ui.links.append(&label("nowhere", &["dim-label"]));
            }
            for (l, exists) in links {
                if exists {
                    let b = gtk::Button::with_label(&l);
                    b.add_css_class("flat");
                    b.set_halign(gtk::Align::Start);
                    let weak = weak.clone();
                    b.connect_clicked(move |_| with(&weak, |a| a.viewer.goto(&l)));
                    ui.links.append(&b);
                } else {
                    ui.links.append(&label(&format!("{l} (missing)"), &["error"]));
                }
            }
            if !timers.is_empty() {
                ui.links
                    .append(&gtk::Separator::new(gtk::Orientation::Horizontal));
                ui.links.append(&label("Timers", &["heading"]));
                for t in timers {
                    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                    row.append(&label(&format!("after {} s", t.after), &[]));
                    let run = button("Run now", "");
                    let weak = weak.clone();
                    run.connect_clicked(move |_| with(&weak, |a| a.viewer.run(&t.actions)));
                    row.append(&run);
                    ui.links.append(&row);
                }
            }
        }
        if self.drawn.flags.as_ref() != Some(&names) {
            empty(&ui.flags);
            self.sample_rows(&self.ui.flags, &names);
            self.drawn.flags = Some(names.clone());
        }
        let show = self.viewer.samples.show;
        if ui.show_samples.is_active() != show {
            ui.show_samples.set_active(show);
        }
        let rest: Vec<String> = placeholders.into_iter().filter(|p| !names.contains(p)).collect();
        let rest = (show, rest);
        if self.drawn.rest.as_ref() != Some(&rest) {
            empty(&self.ui.rest);
            if show {
                self.sample_rows(&self.ui.rest, &rest.1);
            }
            self.drawn.rest = Some(rest);
        }
        if self.drawn.notes.as_ref() != Some(&self.viewer.notes) {
            empty(&self.ui.notes);
            for n in self.viewer.notes.iter().rev().take(30) {
                self.ui.notes.append(&label(n, &[]));
            }
            self.drawn.notes = Some(self.viewer.notes.clone());
        }
    }

    /// A tick box or a text box for each name, to try the screen out.
    fn sample_rows(&self, into: &gtk::Box, names: &[String]) {
        for n in names {
            let weak = self.me.clone();
            let name = n.clone();
            match samples::kind(n) {
                samples::Kind::Tick => {
                    let on = self.viewer.samples.ticks.get(n).copied().unwrap_or(false);
                    let tick = gtk::CheckButton::builder().active(on).build();
                    let l = label(n, &["monospace"]);
                    l.set_selectable(false);
                    tick.set_child(Some(&l));
                    tick.connect_toggled(move |c| {
                        let on = c.is_active();
                        with(&weak, |a| a.viewer.set_tick(&name, on));
                    });
                    into.append(&tick);
                }
                samples::Kind::Text => {
                    let text = self.viewer.samples.text.get(n).cloned().unwrap_or_default();
                    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                    let l = label(n, &["monospace"]);
                    l.set_wrap(false);
                    row.append(&l);
                    let entry = gtk::Entry::builder()
                        .text(text)
                        .placeholder_text("blank")
                        .hexpand(true)
                        .width_chars(12)
                        .build();
                    entry.connect_changed(move |e| {
                        let t = e.text().to_string();
                        with(&weak, |a| a.viewer.set_sample(&name, &t));
                    });
                    row.append(&entry);
                    into.append(&row);
                }
            }
        }
    }

    /// The viewer's message or question, as a dialog over the window.
    fn dialog(&mut self) {
        let Some(d) = self.viewer.dialog.clone() else {
            return;
        };
        if self.dialog_open {
            return;
        }
        self.dialog_open = true;
        let (text, buttons): (&str, &[&str]) = match &d {
            Dialog::Message(text) => (text, &["OK"]),
            Dialog::Confirm { text, .. } => (text, &["Yes", "No"]),
        };
        let alert = gtk::AlertDialog::builder()
            .message(text)
            .buttons(buttons)
            .default_button(0)
            .cancel_button(buttons.len() as i32 - 1)
            .modal(true)
            .build();
        let weak = self.me.clone();
        alert.choose(Some(&self.ui.window), None::<&gio::Cancellable>, move |r| {
            let yes = matches!(r, Ok(0));
            with(&weak, |a| {
                a.dialog_open = false;
                if matches!(d, Dialog::Message(_)) {
                    a.viewer.dialog = None;
                    a.viewer.generation += 1;
                } else {
                    a.viewer.answer(yes);
                }
            });
            if let Some(app) = weak.upgrade() {
                let a = app.borrow();
                a.area.widget.grab_focus();
            }
        });
    }
}
