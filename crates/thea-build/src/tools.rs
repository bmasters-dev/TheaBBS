//! Making things in the window (plan-m10.md 10.4): the toolbox, new items
//! drawn or dropped on the canvas, picture and sound files added to the
//! screen, words changed in place, and the Files tab.

use super::icons::Icon;
use super::{PAD, Shared, Ui, refresh, say, scale_now, screen_names};
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4 as gtk;
use std::path::{Path, PathBuf};
use thea_build::geom;
use thea_build::make::{self, FileKind, How, Tool};
use thea_build::tree::{self, ItemPath};
use thea_build::web;
use thea_screen::types::{Item, Rect};

/// The largest file taken into a screen; the whole package may be 64 MiB.
const MAX_FILE: u64 = 32 * 1024 * 1024;

const POINTER: &str = "Pointer";

/// Fills the toolbox: the pointer, then each group of tools.
pub fn fill_toolbox(app: &Shared, ui: &Ui) {
    let pointer = square(Icon::Pointer, "Pointer", "Select, move and resize (Esc)");
    pointer.set_widget_name(POINTER);
    pointer.set_active(true);
    let top = flow();
    top.set_margin_top(4);
    top.insert(&pointer, -1);
    // The snap box sits by the pointer: it arranges rather than makes.
    let snapbox = square(
        Icon::Tool(Tool::SnapBox),
        Tool::SnapBox.name(),
        Tool::SnapBox.tip(),
    );
    snapbox.set_widget_name(&Tool::SnapBox.key());
    snapbox.set_group(Some(&pointer));
    top.insert(&snapbox, -1);
    ui.toolbox.append(&top);
    {
        let (app, ui2) = (app.clone(), ui.clone());
        snapbox.connect_toggled(move |b| {
            if b.is_active() {
                app.borrow_mut().tool = Some(Tool::SnapBox);
                say(
                    &ui2,
                    Ok("Drag out a snap box on the canvas; buttons, pictures and text dropped in it snap to it. Esc goes back to the pointer.".into()),
                );
            }
        });
    }
    {
        let (app, ui2) = (app.clone(), ui.clone());
        pointer.connect_toggled(move |b| {
            if b.is_active() {
                app.borrow_mut().tool = None;
                ui2.canvas.set_cursor_from_name(None);
            }
        });
    }
    for (heading, tools) in Tool::GROUPS {
        let h = gtk::Label::new(Some(heading));
        h.add_css_class("dim-label");
        h.set_xalign(0.0);
        h.set_margin_start(10);
        h.set_margin_top(4);
        ui.toolbox.append(&h);
        let flow = flow();
        for tool in tools.iter().copied() {
            let b = square(Icon::Tool(tool), tool.name(), tool.tip());
            b.set_widget_name(&tool.key());
            b.set_group(Some(&pointer));
            flow.insert(&b, -1);
            let (app, ui2) = (app.clone(), ui.clone());
            b.connect_toggled(move |b| {
                if !b.is_active() {
                    return;
                }
                match tool.how() {
                    How::Draw => {
                        app.borrow_mut().tool = Some(tool);
                        say(
                            &ui2,
                            Ok(format!(
                                "To add {}, drag out a box on the canvas, or click for its usual size. Esc goes back to the pointer.",
                                tool.noun()
                            )),
                        );
                    }
                    How::Now => {
                        // Done at once; the pointer comes back.
                        let (app, ui3) = (app.clone(), ui2.clone());
                        glib::idle_add_local_once(move || {
                            set_tool(&app, &ui3, None);
                            now(&app, &ui3, tool);
                        });
                    }
                }
            });
            if tool.how() == How::Draw {
                // Or dragged out of the toolbox onto the canvas.
                let source = gtk::DragSource::new();
                source.set_actions(gdk::DragAction::COPY);
                let key = format!("tool:{}", tool.key());
                source.connect_prepare(move |_, _, _| Some(gdk::ContentProvider::for_value(&key.to_value())));
                b.add_controller(source);
            }
        }
        ui.toolbox.append(&flow);
    }
}

/// A row of square toolbox buttons, four across or more.
fn flow() -> gtk::FlowBox {
    let flow = gtk::FlowBox::new();
    flow.set_selection_mode(gtk::SelectionMode::None);
    flow.set_homogeneous(true);
    flow.set_min_children_per_line(4);
    // More across when the dock is wide enough (#145 B25).
    flow.set_max_children_per_line(6);
    flow.set_column_spacing(2);
    flow.set_row_spacing(2);
    flow.set_margin_start(8);
    flow.set_margin_end(8);
    flow
}

/// A square toolbox button: its icon, its name and what it does in the
/// tooltip, and its name for screen readers.
fn square(icon: Icon, name: &str, tip: &str) -> gtk::ToggleButton {
    let b = gtk::ToggleButton::new();
    b.set_child(Some(&super::icons::face(icon)));
    b.set_size_request(44, 44);
    b.set_halign(gtk::Align::Center);
    b.set_valign(gtk::Align::Center);
    thea_icons::name_it(&b, name, tip);
    b
}

/// Chooses a tool (None: the pointer) and shows it pressed.
pub fn set_tool(app: &Shared, ui: &Ui, tool: Option<Tool>) {
    app.borrow_mut().tool = tool;
    let name = tool.map_or(POINTER.to_string(), Tool::key);
    let mut next = ui.toolbox.first_child();
    while let Some(w) = next {
        next = w.next_sibling();
        let mut stack = vec![w];
        while let Some(w) = stack.pop() {
            if let Some(b) = w.downcast_ref::<gtk::ToggleButton>()
                && b.widget_name() == name
            {
                b.set_active(true);
                return;
            }
            let mut c = w.first_child();
            while let Some(child) = c {
                c = child.next_sibling();
                stack.push(child);
            }
        }
    }
}

/// The tools with no place on the canvas.
fn now(app: &Shared, ui: &Ui, tool: Tool) {
    if app.borrow().doc.is_none() {
        say(ui, Err("Open a screen first.".into()));
        return;
    }
    match tool {
        Tool::Sound => {
            let (app, ui2) = (app.clone(), ui.clone());
            choose_file(ui, "Choose a sound", Some(FileKind::Sound), move |path| {
                if let Some(name) = take_file(&app, &ui2, &path, Some(FileKind::Sound)) {
                    add(&app, &ui2, make::sound(&name), "Add a sound");
                }
            });
        }
        Tool::Include => ask_include(app, ui),
        Tool::Condition => ask_condition(app, ui),
        _ => {}
    }
}

/// Makes the item `tool` draws in `rect`: for a picture, once its file is
/// chosen; text is then changed in place. A line drawn `falling` (dragged
/// down and right, or up and left) goes from the top left down.
pub fn draw(app: &Shared, ui: &Ui, tool: Tool, rect: Rect, falling: bool) {
    set_tool(app, ui, None);
    let made = app
        .borrow()
        .doc
        .as_ref()
        .and_then(|d| make::make(tool, rect, &d.screen));
    let Some(mut item) = made else { return };
    if falling
        && let thea_screen::types::Item::Line { points, .. } = &mut item
        && points.len() == 2
    {
        let (a, b) = (points[0].1, points[1].1);
        points[0].1 = b;
        points[1].1 = a;
    }
    let what = format!("Add {}", tool.noun());
    if tool.wants_picture() {
        let (app, ui2) = (app.clone(), ui.clone());
        choose_file(ui, "Choose a picture", Some(FileKind::Picture), move |path| {
            if let Some(name) = take_file(&app, &ui2, &path, Some(FileKind::Picture)) {
                let mut item = item;
                make::set_picture(&mut item, &name);
                add(&app, &ui2, item, &what);
            }
        });
        return;
    }
    let words = make::words(&item).is_some();
    let path = add(app, ui, item, &what);
    if words && let Some(path) = path {
        edit_words(app, ui, &path);
    }
}

/// Puts `item` on top of the screen as one undo step and selects it.
fn add(app: &Shared, ui: &Ui, item: Item, what: &str) -> Option<ItemPath> {
    let path = {
        let mut a = app.borrow_mut();
        let super::App { doc, samples, .. } = &mut *a;
        let doc = doc.as_mut()?;
        let path = make::on_top(&doc.screen);
        // Made in a snap box: into its cell at once.
        let mut item = item;
        // The cell is the one clicked in, not the one the new item's
        // middle reaches (it hangs right and down from the pointer: #117).
        if let Some(now) = geom::bounds(&item)
            && let Some(into) = {
                let n = geom::normal(now);
                let at_click = (n.0 - n.2 / 2, n.1 - n.3 / 2, n.2, n.3);
                thea_build::snap::target(&doc.extras.boxes, &doc.screen, samples, &item, at_click, &[])
            }
        {
            thea_build::edit::fit_item(&mut item, geom::normal(now), into);
        }
        doc.change(what, |s| s.items.push(item));
        a.selection = vec![path.clone()];
        a.generation += 1;
        path
    };
    refresh(app, ui);
    super::sync_item_list(app, ui);
    say(
        ui,
        Ok(format!(
            "{}. Ctrl+Z takes it back.",
            what.replacen("Add ", "Added ", 1)
        )),
    );
    Some(path)
}

/// Reads a file from the computer into the screen; says its name there.
pub fn take_file(app: &Shared, ui: &Ui, path: &Path, want: Option<FileKind>) -> Option<String> {
    let from = path.to_string_lossy();
    let shown = path
        .file_name()
        .map_or(from.to_string(), |n| n.to_string_lossy().to_string());
    let Some(kind) = FileKind::of(&from) else {
        say(
            ui,
            Err(format!(
                "{shown}: a screen holds pictures (PNG, JPEG, GIF, WebP, BMP) and sounds (Ogg, WAV, MP3, FLAC)."
            )),
        );
        return None;
    };
    if kind == FileKind::Font {
        say(
            ui,
            Err(format!(
                "{shown}: a screen's own fonts aren't drawn yet. Choose one of the faces under Typeface instead."
            )),
        );
        return None;
    }
    if want.is_some_and(|w| w != kind) {
        say(
            ui,
            Err(format!(
                "{shown} is a {}, not a {}.",
                kind.word(),
                want.map_or("", FileKind::word)
            )),
        );
        return None;
    }
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    if size > MAX_FILE {
        say(
            ui,
            Err(format!("{shown} is larger than {} MiB.", MAX_FILE / 1024 / 1024)),
        );
        return None;
    }
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            say(ui, Err(format!("{shown}: {e}")));
            return None;
        }
    };
    take_bytes(app, ui, &from, &shown, kind, bytes)
}

/// Adds `bytes`, a file of `kind` called `from` (`shown` in messages), to
/// the screen's files once it has checked them; the name it has there.
fn take_bytes(
    app: &Shared,
    ui: &Ui,
    from: &str,
    shown: &str,
    kind: FileKind,
    bytes: Vec<u8>,
) -> Option<String> {
    if kind == FileKind::Sound && !make::is_sound(&bytes) {
        say(
            ui,
            Err(format!(
                "{shown} isn't a sound file the board knows (Ogg, WAV, MP3, FLAC)."
            )),
        );
        return None;
    }
    if kind == FileKind::Picture && make::picture_size(&bytes).is_none() {
        say(ui, Err(format!("{shown} isn't a picture the board can show.")));
        return None;
    }
    let mut a = app.borrow_mut();
    let doc = a.doc.as_mut()?;
    // The same file again is the same name, not a second copy.
    if let Some((name, _)) = doc.assets.iter().find(|(_, b)| **b == bytes) {
        return Some(name.clone());
    }
    let name = make::file_name(from, &doc.assets)?;
    doc.change_files(&format!("Add {name}"), |_, assets| {
        assets.insert(name.clone(), bytes);
    });
    a.generation += 1;
    Some(name)
}

/// Opens the file chooser; `then` gets the file picked.
pub fn choose_file(ui: &Ui, title: &str, kind: Option<FileKind>, then: impl FnOnce(PathBuf) + 'static) {
    let dialog = gtk::FileDialog::builder().title(title).modal(true).build();
    if let Some(kind) = kind {
        let filter = gtk::FileFilter::new();
        let exts: &[&str] = match kind {
            FileKind::Picture => &["png", "jpg", "jpeg", "gif", "webp", "bmp"],
            FileKind::Sound => &["ogg", "wav", "mp3", "flac"],
            FileKind::Font => &["ttf", "otf"],
        };
        filter.set_name(Some(&format!("{}s", kind.word())));
        for e in exts {
            filter.add_suffix(e);
        }
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        dialog.set_filters(Some(&filters));
        dialog.set_default_filter(Some(&filter));
    }
    dialog.open(Some(&ui.window), None::<&gio::Cancellable>, move |r| {
        if let Ok(file) = r
            && let Some(path) = file.path()
        {
            then(path);
        }
    });
}

/// Something dropped on the canvas at `at` (canvas units): files from the
/// file manager, or a tool from the toolbox.
pub fn dropped(app: &Shared, ui: &Ui, value: &glib::Value, at: (f64, f64)) -> bool {
    if let Ok(list) = value.get::<gdk::FileList>() {
        let mut offset = 0;
        for file in list.files() {
            let here = (at.0 as i32 + offset, at.1 as i32 + offset);
            offset += 30;
            match file.path() {
                Some(path) => drop_file(app, ui, &path, here),
                // A web browser's picture: its address.
                None => match web::address(&file.uri()) {
                    Some(address) => drop_address(app, ui, address, here),
                    None => say(
                        ui,
                        Err("Only files on this computer and pictures on the web can be added.".into()),
                    ),
                },
            }
        }
        return true;
    }
    if let Ok(text) = value.get::<String>()
        && let Some(address) = web::address(&text)
    {
        drop_address(app, ui, address, (at.0 as i32, at.1 as i32));
        return true;
    }
    // A picture handed over as itself, by a program that has no file of it.
    if let Ok(texture) = value.get::<gdk::Texture>() {
        let bytes = texture.save_to_png_bytes().to_vec();
        if let Some(name) = take_bytes(app, ui, "picture.png", "The picture", FileKind::Picture, bytes) {
            place_picture(app, ui, &name, Some((at.0 as i32, at.1 as i32)));
        }
        return true;
    }
    if let Ok(text) = value.get::<String>()
        && let Some(tool) = text.strip_prefix("tool:").and_then(Tool::from_key)
    {
        let (w, h) = tool.usual_size();
        let mut rect = (at.0 as i32 - w / 2, at.1 as i32 - h / 2, w, h);
        snap_corner(app, &mut rect);
        draw(app, ui, tool, rect, false);
        return true;
    }
    false
}

/// A web browser's HTML for what was dropped: the picture in it, if it
/// names one by a full address.
pub fn dropped_html(app: &Shared, ui: &Ui, html: &[u8], at: (f64, f64)) -> bool {
    match web::picture_in_html(&web::html_text(html)) {
        Some(address) => {
            drop_address(app, ui, address, (at.0 as i32, at.1 as i32));
            true
        }
        None => false,
    }
}

/// Moves a new box's corner onto the grid when snapping to it.
pub fn snap_corner(app: &Shared, rect: &mut Rect) {
    if let Some(d) = &app.borrow().doc
        && d.extras.grid.snap
    {
        let g = d.extras.grid.size;
        rect.0 = thea_build::edit::to_grid(f64::from(rect.0), g) as i32;
        rect.1 = thea_build::edit::to_grid(f64::from(rect.1), g) as i32;
    }
}

/// A picture dropped from a web browser: fetched (away from the window,
/// which stays in use), checked like a file, and put where it fell, on
/// the screen it was dropped on.
fn drop_address(app: &Shared, ui: &Ui, address: String, at: (i32, i32)) {
    let Some(screen) = app.borrow().doc.as_ref().map(|d| d.name.clone()) else {
        return;
    };
    if web::is_remote(&address) {
        say(ui, Ok("Fetching the picture…".into()));
    }
    let (app, ui) = (app.clone(), ui.clone());
    glib::spawn_future_local(async move {
        let fetched = gio::spawn_blocking(move || {
            let bytes = if web::is_remote(&address) {
                thea_update::fetch(&address, MAX_FILE)?
            } else {
                web::data_bytes(&address, MAX_FILE as usize)?
            };
            let name = web::name_for(&address, &bytes)?;
            Ok::<_, String>((name, bytes))
        })
        .await
        .unwrap_or_else(|_| Err("Fetching it stopped.".into()));
        let (name, bytes) = match fetched {
            Ok(f) => f,
            Err(e) => return say(&ui, Err(format!("The picture wasn't added: {e}"))),
        };
        if app.borrow().doc.as_ref().is_none_or(|d| d.name != screen) {
            return say(
                &ui,
                Err(format!(
                    "{name} came after you had left {screen}, so it wasn't added."
                )),
            );
        }
        if let Some(name) = take_bytes(&app, &ui, &name, &name, FileKind::Picture, bytes) {
            place_picture(&app, &ui, &name, Some(at));
        }
    });
}

/// A file dropped on the canvas: a picture where it fell, at its own size
/// (smaller if it would cover most of the screen), or a sound.
fn drop_file(app: &Shared, ui: &Ui, path: &Path, at: (i32, i32)) {
    let Some(name) = take_file(app, ui, path, None) else {
        return;
    };
    match FileKind::of(&name) {
        Some(FileKind::Picture) => place_picture(app, ui, &name, Some(at)),
        Some(FileKind::Sound) => {
            add(app, ui, make::sound(&name), "Add a sound");
        }
        _ => {
            refresh(app, ui);
            say(ui, Ok(format!("Added {name} to the screen's files.")));
        }
    }
}

/// Puts the picture `name` (already one of the screen's files) on the
/// canvas at `at`, or in the middle.
fn place_picture(app: &Shared, ui: &Ui, name: &str, at: Option<(i32, i32)>) {
    let rect = {
        let a = app.borrow();
        let Some(doc) = &a.doc else { return };
        let (cw, ch) = doc.screen.canvas();
        let natural = doc
            .assets
            .get(name)
            .and_then(|b| make::picture_size(b))
            .unwrap_or((400, 300));
        let (w, h) = make::fit_inside(natural, (cw * 3 / 5, ch * 3 / 5));
        let (mut x, mut y) = at.unwrap_or((cw as i32 / 2 - w / 2, ch as i32 / 2 - h / 2));
        // On the grid, as everything else lands, and on the canvas.
        if doc.extras.grid.snap {
            let g = doc.extras.grid.size;
            x = thea_build::edit::to_grid(f64::from(x), g) as i32;
            y = thea_build::edit::to_grid(f64::from(y), g) as i32;
        }
        (
            thea_build::edit::keep_on(x, w, cw),
            thea_build::edit::keep_on(y, h, ch),
            w,
            h,
        )
    };
    let made = app
        .borrow()
        .doc
        .as_ref()
        .and_then(|d| make::make(Tool::Picture, rect, &d.screen));
    if let Some(mut item) = made {
        make::set_picture(&mut item, name);
        add(app, ui, item, "Add a picture");
    }
}

/// Changes a text's words or a button's caption, in a box over it.
pub fn edit_words(app: &Shared, ui: &Ui, path: &ItemPath) {
    let (words, rect) = {
        let a = app.borrow();
        let Some(doc) = &a.doc else { return };
        let Some(item) = tree::item(&doc.screen, path) else {
            return;
        };
        let Some(words) = make::words(item) else {
            return;
        };
        let Some(r) = geom::bounds(item) else { return };
        let s = scale_now(&a, ui);
        let r = geom::normal(r);
        let px = gdk::Rectangle::new(
            (PAD + f64::from(r.0) * s) as i32,
            (PAD + f64::from(r.1) * s) as i32,
            (f64::from(r.2) * s).max(1.0) as i32,
            (f64::from(r.3) * s).max(1.0) as i32,
        );
        (words.to_string(), px)
    };
    let many_lines = words.contains('\n');
    let body = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let entry = gtk::Entry::new();
    let view = gtk::TextView::new();
    if many_lines {
        view.buffer().set_text(&words);
        view.set_wrap_mode(gtk::WrapMode::WordChar);
        let sw = gtk::ScrolledWindow::builder()
            .child(&view)
            .min_content_width(360)
            .min_content_height(120)
            .build();
        body.append(&sw);
    } else {
        entry.set_text(&words);
        entry.set_width_chars(32);
        body.append(&entry);
    }
    let hint = gtk::Label::new(Some(if many_lines {
        "Ctrl+Enter or click away to keep it; Esc to leave it as it was."
    } else {
        "Enter or click away to keep it; Esc to leave it as it was."
    }));
    hint.add_css_class("dim-label");
    hint.set_xalign(0.0);
    body.append(&hint);
    let pop = gtk::Popover::new();
    pop.set_child(Some(&body));
    pop.set_parent(&ui.canvas);
    pop.set_pointing_to(Some(&rect));
    pop.set_position(gtk::PositionType::Bottom);
    let cancelled = std::rc::Rc::new(std::cell::Cell::new(false));
    {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let (pop2, cancelled) = (pop.clone(), cancelled.clone());
        keys.connect_key_pressed(move |_, key, _, mods| {
            if key == gdk::Key::Escape {
                cancelled.set(true);
                pop2.popdown();
                return glib::Propagation::Stop;
            }
            if many_lines
                && mods.contains(gdk::ModifierType::CONTROL_MASK)
                && matches!(key, gdk::Key::Return | gdk::Key::KP_Enter)
            {
                pop2.popdown();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        pop.add_controller(keys);
    }
    {
        let pop2 = pop.clone();
        entry.connect_activate(move |_| pop2.popdown());
    }
    {
        let (app, ui2, path, entry) = (app.clone(), ui.clone(), path.clone(), entry.clone());
        pop.connect_closed(move |p| {
            let now = if many_lines {
                let b = view.buffer();
                b.text(&b.start_iter(), &b.end_iter(), false).to_string()
            } else {
                entry.text().to_string()
            };
            if !cancelled.get() && now != words {
                let changed = {
                    let mut a = app.borrow_mut();
                    let changed = a.doc.as_mut().is_some_and(|d| {
                        d.change("Change words", |s| {
                            if let Some(item) = tree::item_mut(s, &path) {
                                make::set_words(item, &now);
                            }
                        })
                    });
                    a.generation += 1;
                    changed
                };
                if changed {
                    refresh(&app, &ui2);
                }
            }
            // Taken off the canvas once it has finished closing.
            let p = p.clone();
            let canvas = ui2.canvas.clone();
            glib::idle_add_local_once(move || {
                p.unparent();
                canvas.grab_focus();
            });
        });
    }
    pop.popup();
    if many_lines {
        let _ = pop.child().map(|c| c.grab_focus());
    } else {
        entry.grab_focus();
        entry.select_region(0, -1);
    }
}

/// A small window asking one thing; `ok` gets it and says whether it may close.
fn ask(
    ui: &Ui,
    title: &str,
    question: &str,
    field: &gtk::Widget,
    (icon, button): (&str, &str),
    ok: impl Fn() -> bool + 'static,
) {
    let note = gtk::Label::new(Some(question));
    note.set_wrap(true);
    note.set_xalign(0.0);
    let go = thea_icons::worded(icon, button);
    go.add_css_class("suggested-action");
    let cancel = thea_icons::worded("window-close-symbolic", "Cancel");
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    buttons.append(&cancel);
    buttons.append(&go);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_margin_start(16);
    body.set_margin_end(16);
    body.set_margin_top(16);
    body.set_margin_bottom(16);
    body.append(&note);
    body.append(field);
    body.append(&buttons);
    let dialog = gtk::Window::builder()
        .title(title)
        .transient_for(&ui.window)
        .modal(true)
        .default_width(440)
        .child(&body)
        .build();
    dialog.set_default_widget(Some(&go));
    super::buttons::escape_closes(&dialog);
    {
        let dialog = dialog.clone();
        cancel.connect_clicked(move |_| dialog.close());
    }
    {
        let dialog = dialog.clone();
        go.connect_clicked(move |_| {
            if ok() {
                dialog.close();
            }
        });
    }
    dialog.present();
}

/// Include: another screen's items (most often a part, such as a footer).
fn ask_include(app: &Shared, ui: &Ui) {
    let (names, me) = {
        let a = app.borrow();
        let me = a.doc.as_ref().map(|d| d.name.clone()).unwrap_or_default();
        let mut names: Vec<String> = screen_names(&a.dirs)
            .into_iter()
            .map(|(n, _)| n)
            .filter(|n| *n != me)
            .collect();
        // Parts first: they are made to be included.
        names.sort_by_key(|n| (!n.starts_with("parts/"), n.clone()));
        (names, me)
    };
    if names.is_empty() {
        say(ui, Err("There is no other screen to include.".into()));
        return;
    }
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let pick = gtk::DropDown::from_strings(&refs);
    let (app, ui2) = (app.clone(), ui.clone());
    let p2 = pick.clone();
    ask(
        ui,
        "Include a screen",
        &format!("Which screen's items to draw on {me}? Changes to it show here too."),
        pick.upcast_ref(),
        ("list-add-symbolic", "Include"),
        move || {
            let Some(name) = names.get(p2.selected() as usize) else {
                return false;
            };
            add(&app, &ui2, Item::Include(name.clone()), "Add an include");
            true
        },
    );
}

/// Condition: the selected items shown only when something is true.
pub fn ask_condition(app: &Shared, ui: &Ui) {
    if app.borrow().selection.is_empty() {
        say(
            ui,
            Err("Select the items to put in the condition first, then choose Condition.".into()),
        );
        return;
    }
    let [first, second, flag] = thea_build::props::CONDITION_EXAMPLES;
    let entry = gtk::Entry::new();
    entry.set_text(first);
    entry.set_activates_default(true);
    // What's wrong shows here, in the dialog, not behind it.
    let wrong = gtk::Label::new(None);
    wrong.set_wrap(true);
    wrong.set_xalign(0.0);
    wrong.add_css_class("error");
    wrong.set_visible(false);
    let field = gtk::Box::new(gtk::Orientation::Vertical, 6);
    field.append(&entry);
    field.append(&wrong);
    let (app, ui2) = (app.clone(), ui.clone());
    let e2 = entry.clone();
    ask(
        ui,
        "Show only when…",
        &format!(
            "When should the selected items show? For example {first}, {second}, or {flag} (a flag the member holds)."
        ),
        field.upcast_ref(),
        ("thea-condition-symbolic", "Make the condition"),
        move || {
            let when = e2.text().trim().to_string();
            if when.is_empty() {
                return false;
            }
            // Checked before anything is made: the dialog stays open.
            if let Err(e) = thea_build::props::check_condition(&when) {
                wrong.set_text(&format!("That condition can't be read: {e}"));
                wrong.set_visible(true);
                e2.add_css_class("error");
                return false;
            }
            let done = {
                let mut a = app.borrow_mut();
                let sel = a.selection.clone();
                let mut at = None;
                if let Some(d) = a.doc.as_mut() {
                    d.change("Make a condition", |s| at = make::group(s, &sel, &when));
                }
                if let Some(p) = &at {
                    a.selection = vec![p.clone()];
                    a.generation += 1;
                }
                at.is_some()
            };
            if done {
                refresh(&app, &ui2);
                say(&ui2, Ok(format!("The selection now shows only when {when}.")));
            } else {
                say(
                    &ui2,
                    Err("Those items aren't side by side in one list; select items from one group.".into()),
                );
            }
            true
        },
    );
}

// ----- the Files tab -----

/// The Files tab: the screen's pictures, sounds and fonts.
pub fn files_panel(app: &Shared, ui: &Ui) -> gtk::Box {
    let add_b = thea_icons::tool(
        "list-add-symbolic",
        "Add…",
        "Add a picture, sound or font to the screen",
    );
    let place = thea_icons::tool(
        "thea-place-symbolic",
        "Put on screen",
        "Put the chosen picture or sound on the screen (or double-click it)",
    );
    let replace = thea_icons::tool(
        "thea-swap-symbolic",
        "Replace…",
        "Swap the chosen file for another, everywhere it's used",
    );
    let remove = thea_icons::tool("user-trash-symbolic", "Remove", "Take out a file nothing uses");
    let row = thea_icons::bar();
    row.set_margin_start(8);
    row.set_margin_end(8);
    row.set_margin_top(4);
    row.set_margin_bottom(4);
    for b in [&add_b, &place, &replace, &remove] {
        thea_icons::put(&row, b);
    }
    let scroll = gtk::ScrolledWindow::builder()
        .child(&ui.files)
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.append(&scroll);
    body.append(&row);

    let chosen = {
        let ui = ui.clone();
        move || ui.files.selected_row().map(|r| r.widget_name().to_string())
    };
    {
        let (app, ui2) = (app.clone(), ui.clone());
        add_b.connect_clicked(move |_| {
            if app.borrow().doc.is_none() {
                return;
            }
            let (app, ui3) = (app.clone(), ui2.clone());
            choose_file(&ui2, "Add a file to the screen", None, move |path| {
                if let Some(name) = take_file(&app, &ui3, &path, None) {
                    refresh(&app, &ui3);
                    say(
                        &ui3,
                        Ok(format!("Added {name}. Double-click it to put it on the screen.")),
                    );
                }
            });
        });
    }
    let put = {
        let (app, ui2) = (app.clone(), ui.clone());
        move |name: &str| match FileKind::of(name) {
            Some(FileKind::Picture) => place_picture(&app, &ui2, name, None),
            Some(FileKind::Sound) => {
                add(&app, &ui2, make::sound(name), "Add a sound");
            }
            _ => say(
                &ui2,
                Err("A font is used by a text's face, not put on its own.".into()),
            ),
        }
    };
    {
        let (put, chosen) = (put.clone(), chosen.clone());
        place.connect_clicked(move |_| {
            if let Some(n) = chosen() {
                put(&n);
            }
        });
    }
    ui.files.connect_row_activated(move |_, r| put(&r.widget_name()));
    {
        let (app, ui2, chosen) = (app.clone(), ui.clone(), chosen.clone());
        replace.connect_clicked(move |_| {
            let Some(name) = chosen() else { return };
            let kind = FileKind::of(&name);
            let (app, ui3) = (app.clone(), ui2.clone());
            choose_file(&ui2, &format!("Replace {name}"), kind, move |path| {
                let bytes = match std::fs::read(&path) {
                    Ok(b) => b,
                    Err(e) => return say(&ui3, Err(e.to_string())),
                };
                if kind == Some(FileKind::Picture) && make::picture_size(&bytes).is_none() {
                    return say(&ui3, Err("That isn't a picture the board can show.".into()));
                }
                if kind == Some(FileKind::Sound) && !make::is_sound(&bytes) {
                    return say(
                        &ui3,
                        Err("That isn't a sound file the board knows (Ogg, WAV, MP3, FLAC).".into()),
                    );
                }
                let now = {
                    let mut a = app.borrow_mut();
                    let mut now = name.clone();
                    if let Some(d) = a.doc.as_mut() {
                        // Another kind of file takes a name that says so.
                        let new = make::replacement_name(&name, &path.to_string_lossy(), &d.assets);
                        let renamed = (new != name)
                            .then(|| make::rename_uses(&d.screen, &name, &new))
                            .flatten();
                        if renamed.is_some() {
                            now = new;
                        }
                        d.change_files(&format!("Replace {name}"), |s, assets| {
                            if let Some(renamed) = renamed {
                                *s = renamed;
                                assets.remove(&name);
                            }
                            assets.insert(now.clone(), bytes);
                        });
                    }
                    a.generation += 1;
                    a.picture = None;
                    now
                };
                refresh(&app, &ui3);
                say(
                    &ui3,
                    Ok(if now == name {
                        format!("Replaced {name} everywhere it's used. Ctrl+Z takes it back.")
                    } else {
                        format!(
                            "Replaced {name} everywhere it's used; it is {now} now. Ctrl+Z takes it back."
                        )
                    }),
                );
            });
        });
    }
    {
        let (app, ui2) = (app.clone(), ui.clone());
        remove.connect_clicked(move |_| {
            let Some(name) = chosen() else { return };
            let used = app
                .borrow()
                .doc
                .as_ref()
                .map_or(0, |d| make::uses_of(&d.screen, &name));
            if used > 0 {
                say(
                    &ui2,
                    Err(format!(
                        "{name} is used {} on this screen: take those out first.",
                        times(used)
                    )),
                );
                return;
            }
            if let Some(d) = app.borrow_mut().doc.as_mut() {
                d.change_files(&format!("Remove {name}"), |_, assets| {
                    assets.remove(&name);
                });
            }
            refresh(&app, &ui2);
            say(&ui2, Ok(format!("Removed {name}. Ctrl+Z takes it back.")));
        });
    }
    body
}

fn times(n: usize) -> String {
    match n {
        1 => "once".into(),
        2 => "twice".into(),
        n => format!("{n} times"),
    }
}

fn size_text(n: usize) -> String {
    match n {
        n if n >= 1024 * 1024 => format!("{:.1} MB", n as f64 / 1024.0 / 1024.0),
        n if n >= 1024 => format!("{} KB", n / 1024),
        n => format!("{n} bytes"),
    }
}

/// Fills the Files tab, keeping the chosen row.
pub fn fill_files(app: &Shared, ui: &Ui) {
    let keep = ui.files.selected_row().map(|r| r.widget_name());
    while let Some(c) = ui.files.first_child() {
        ui.files.remove(&c);
    }
    let a = app.borrow();
    let Some(doc) = &a.doc else { return };
    if doc.assets.is_empty() {
        let l = gtk::Label::new(Some(
            "No files yet. Drop pictures or sounds on the canvas, or use Add…",
        ));
        l.set_wrap(true);
        l.add_css_class("dim-label");
        l.set_margin_top(12);
        l.set_margin_start(12);
        l.set_margin_end(12);
        let r = gtk::ListBoxRow::new();
        r.set_child(Some(&l));
        r.set_selectable(false);
        r.set_activatable(false);
        ui.files.append(&r);
        return;
    }
    for (name, bytes) in &doc.assets {
        let kind = FileKind::of(name).map_or("file", FileKind::word);
        let used = make::uses_of(&doc.screen, name);
        let dims = make::picture_size(bytes)
            .filter(|_| kind == "picture")
            .map(|(w, h)| format!(" · {w} × {h}"))
            .unwrap_or_default();
        let usage = if used == 0 {
            "not used".to_string()
        } else {
            format!("used {}", times(used))
        };
        let title = gtk::Label::new(Some(name));
        title.set_xalign(0.0);
        title.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        let sub = gtk::Label::new(Some(&format!(
            "{kind}{dims} · {} · {usage}",
            size_text(bytes.len())
        )));
        sub.set_xalign(0.0);
        sub.add_css_class("dim-label");
        sub.add_css_class("caption");
        let b = gtk::Box::new(gtk::Orientation::Vertical, 2);
        b.set_margin_start(6);
        b.set_margin_top(4);
        b.set_margin_bottom(4);
        b.append(&title);
        b.append(&sub);
        let r = gtk::ListBoxRow::new();
        r.set_child(Some(&b));
        r.set_widget_name(name);
        ui.files.append(&r);
        if keep.as_deref() == Some(name.as_str()) {
            ui.files.select_row(Some(&r));
        }
    }
}
