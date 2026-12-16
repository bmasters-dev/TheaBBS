//! The Properties part of the Selected panel (plan-m10.md 10.6): every
//! field of the selected items with a control of its own (numbers, colors
//! with a picker, choices, check boxes, the screen's files, conditions and
//! actions checked as they are typed), and the whole item as screen-format
//! text. Several items show the fields they all have; a change goes to all.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib};
use gtk4 as gtk;
use thea_build::arrange;
use thea_build::make::FileKind;
use thea_build::props::{self, Kind, Prop};
use thea_build::settings;
use thea_build::tree;
use thea_screen::types::Item;

use super::{Shared, Ui, refresh, say};

/// The panel's widgets and what it shows now.
#[derive(Debug, Clone)]
pub struct Panel {
    pub root: gtk::Box,
    fields: gtk::Grid,
    text: gtk::TextView,
    text_note: gtk::Label,
    expander: gtk::Expander,
    state: Rc<RefCell<State>>,
}

#[derive(Debug, Default)]
struct State {
    /// What the fields were built for, so a refresh that changes nothing
    /// leaves half-typed words alone.
    shown: String,
    /// The control of each field, to give the focus back after a change.
    controls: BTreeMap<&'static str, gtk::Widget>,
    /// Which items (or the screen) the fields are for: another choice
    /// starts the panel at its top.
    whose: String,
    /// The numbers are being set to follow a drag, not by the admin.
    following: bool,
}

impl Panel {
    pub fn new(info: &gtk::Label) -> Panel {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
        root.append(info);
        let fields = gtk::Grid::builder()
            .row_spacing(4)
            .column_spacing(8)
            .margin_start(12)
            .margin_end(12)
            .margin_top(4)
            .build();
        root.append(&fields);
        let text = gtk::TextView::builder()
            .monospace(true)
            .wrap_mode(gtk::WrapMode::WordChar)
            .top_margin(4)
            .bottom_margin(4)
            .left_margin(4)
            .build();
        let frame = gtk::Frame::new(None);
        frame.set_child(Some(&text));
        frame.set_size_request(-1, 140);
        let text_note = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .css_classes(["dim-label"])
            .label("Every field, as written in the screen file. Ctrl+Enter or Apply keeps a change.")
            .build();
        let apply = thea_icons::tool(
            "object-select-symbolic",
            "Apply",
            "Keep the change to the text above (Ctrl+Enter)",
        );
        apply.set_halign(gtk::Align::End);
        let inner = gtk::Box::new(gtk::Orientation::Vertical, 6);
        inner.set_margin_start(12);
        inner.set_margin_end(12);
        inner.append(&frame);
        inner.append(&text_note);
        inner.append(&apply);
        let expander = gtk::Expander::builder()
            .label("As screen format")
            .child(&inner)
            .margin_start(12)
            .margin_end(12)
            .margin_bottom(12)
            .visible(false)
            .build();
        root.append(&expander);
        Panel {
            root,
            fields,
            text,
            text_note,
            expander,
            state: Rc::new(RefCell::new(State::default())),
        }
    }
}

/// Connects the parts that need the app.
pub fn connect(app: &Shared, ui: &Ui) {
    let p = &ui.panel;
    let apply_text = {
        let (app, ui) = (app.clone(), ui.clone());
        move || {
            let b = ui.panel.text.buffer();
            let text = b.text(&b.start_iter(), &b.end_iter(), false).to_string();
            apply_whole(&app, &ui, &text);
        }
    };
    if let Some(button) = p
        .text
        .ancestor(gtk::Box::static_type())
        .and_then(|b| b.last_child())
        .and_then(|w| w.downcast::<gtk::Button>().ok())
    {
        let f = apply_text.clone();
        button.connect_clicked(move |_| f());
    }
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, mods| {
        if matches!(key, gdk::Key::Return | gdk::Key::KP_Enter)
            && mods.contains(gdk::ModifierType::CONTROL_MASK)
        {
            apply_text();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    p.text.add_controller(keys);
}

/// What is selected, if items.
fn selected(app: &Shared) -> Vec<(tree::ItemPath, Item)> {
    let a = app.borrow();
    let Some(doc) = &a.doc else { return Vec::new() };
    if a.boxsel.is_some() {
        return Vec::new();
    }
    arrange::top_level(&a.selection)
        .into_iter()
        .filter_map(|p| tree::item(&doc.screen, &p).cloned().map(|i| (p, i)))
        .collect()
}

/// Whether the panel shows the screen's settings: a screen open, nothing
/// selected.
fn on_screen(app: &Shared) -> bool {
    let a = app.borrow();
    a.doc.is_some() && a.selection.is_empty() && a.boxsel.is_none()
}

/// Builds the fields for what is selected now (unless they show it already).
pub fn show(app: &Shared, ui: &Ui) {
    if app.borrow().drag.is_some() {
        follow_drag(app, ui);
        return;
    }
    let chosen = selected(app);
    let items: Vec<&Item> = chosen.iter().map(|(_, i)| i).collect();
    let screen = on_screen(app);
    let fields = if screen {
        app.borrow()
            .doc
            .as_ref()
            .map(|d| settings::fields(&d.screen))
            .unwrap_or_default()
    } else {
        props::shared(&items)
    };
    let files: Vec<String> = app
        .borrow()
        .doc
        .as_ref()
        .map(|d| d.assets.keys().cloned().collect())
        .unwrap_or_default();
    let shown = format!(
        "{screen}{:?}{fields:?}{files:?}",
        chosen.iter().map(|(p, _)| p).collect::<Vec<_>>()
    );
    if ui.panel.state.borrow().shown == shown {
        return;
    }
    let p = &ui.panel;
    let whose = format!("{screen}{:?}", chosen.iter().map(|(p, _)| p).collect::<Vec<_>>());
    if p.state.borrow().whose != whose {
        p.state.borrow_mut().whose = whose;
        if let Some(scroll) = p
            .fields
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_downcast::<gtk::ScrolledWindow>()
        {
            scroll.vadjustment().set_value(0.0);
        }
    }
    while let Some(c) = p.fields.first_child() {
        p.fields.remove(&c);
    }
    let mut controls = BTreeMap::new();
    let mut row = 0;
    for (prop, value) in &fields {
        let label = gtk::Label::builder()
            .label(prop.label)
            .xalign(0.0)
            .valign(gtk::Align::Start)
            .margin_top(6)
            .build();
        if !prop.tip.is_empty() {
            label.set_tooltip_text(Some(prop.tip));
        }
        let note = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .visible(false)
            .css_classes(["error"])
            .build();
        let control = control(app, ui, prop, value.as_deref(), &files, &note);
        if !prop.tip.is_empty() {
            control.set_tooltip_text(Some(prop.tip));
        }
        control.set_hexpand(true);
        p.fields.attach(&label, 0, row, 1, 1);
        p.fields.attach(&control, 1, row, 1, 1);
        p.fields.attach(&note, 1, row + 1, 1, 1);
        controls.insert(prop.key, control);
        row += 2;
    }
    // The whole item as text, for one item.
    match chosen.as_slice() {
        [(_, one)] => {
            p.expander.set_visible(true);
            p.text.buffer().set_text(&props::as_text(one));
            p.text_note.remove_css_class("error");
            p.text_note
                .set_text("Every field, as written in the screen file. Ctrl+Enter or Apply keeps a change.");
        }
        _ => p.expander.set_visible(false),
    }
    let mut st = p.state.borrow_mut();
    st.shown = shown;
    st.controls = controls;
}

/// Scrolls the panel so the first of `keys` it shows is in view (the
/// screen reader check's Select brings "Said by screen readers" up).
pub fn reveal(ui: &Ui, keys: &[&str]) {
    let Some(w) = keys
        .iter()
        .find_map(|k| ui.panel.state.borrow().controls.get(k).cloned())
    else {
        return;
    };
    let fields = ui.panel.fields.clone();
    // Once the new fields have their places.
    glib::idle_add_local_once(move || {
        let Some(scroll) = fields
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_downcast::<gtk::ScrolledWindow>()
        else {
            return;
        };
        if let Some(at) = w.compute_point(&scroll, &gtk::graphene::Point::new(0.0, 0.0)) {
            let adj = scroll.vadjustment();
            adj.set_value(adj.value() + f64::from(at.y()) - 48.0);
        }
    });
}

/// The field whose control has the focus, if one has.
fn focused(ui: &Ui) -> Option<&'static str> {
    let f = gtk::prelude::GtkWindowExt::focus(&ui.window)?;
    let st = ui.panel.state.borrow();
    st.controls
        .iter()
        .find(|(_, w)| f == **w || f.is_ancestor(*w))
        .map(|(k, _)| *k)
}

fn scroller(ui: &Ui) -> Option<gtk::ScrolledWindow> {
    ui.panel
        .root
        .ancestor(gtk::ScrolledWindow::static_type())
        .and_then(|w| w.downcast().ok())
}

/// Gives the focus back to a field after the panel was built again.
fn focus(ui: &Ui, key: &str) {
    let w = ui.panel.state.borrow().controls.get(key).cloned();
    if let Some(w) = w {
        // A control made of several parts: its first focusable one.
        let mut target = Some(w.clone());
        let mut next = Some(w);
        while let Some(n) = next {
            if n.is_focusable() && !n.is::<gtk::Box>() {
                target = Some(n);
                break;
            }
            next = n.first_child();
        }
        if let Some(t) = target {
            t.grab_focus();
        }
    }
}

/// Tries `value` on a copy of each selected item (or the screen): the
/// first problem, if any.
fn problem(app: &Shared, key: &str, value: &str) -> Option<String> {
    if on_screen(app) {
        let mut s = app.borrow().doc.as_ref()?.screen.clone();
        return settings::set(&mut s, key, value).err();
    }
    selected(app)
        .into_iter()
        .find_map(|(_, mut item)| props::set(&mut item, key, value).err())
}

/// Sets `key` to `value` on every selected item, as one undo step (a run of
/// changes to the same field joins it).
/// During a drag, Left, Top, Width and Height follow the one item
/// dragged (the fields are built again when it ends).
fn follow_drag(app: &Shared, ui: &Ui) {
    let chosen = selected(app);
    let [(_, item)] = chosen.as_slice() else {
        return;
    };
    let controls = ui.panel.state.borrow().controls.clone();
    ui.panel.state.borrow_mut().following = true;
    for key in ["x", "y", "w", "h"] {
        if let (Some(spin), Some(v)) = (
            controls
                .get(key)
                .and_then(|w| w.downcast_ref::<gtk::SpinButton>()),
            props::get(item, key).and_then(|v| v.parse::<f64>().ok()),
        ) && spin.value() != v
        {
            spin.set_value(v);
        }
    }
    ui.panel.state.borrow_mut().following = false;
}

fn apply(app: &Shared, ui: &Ui, prop: &Prop, value: &str) {
    if ui.panel.state.borrow().following {
        return;
    }
    if let Some(e) = problem(app, prop.key, value) {
        say(ui, Err(format!("{}: {e}", prop.label)));
        return;
    }
    let screen = on_screen(app);
    let changed = {
        let mut a = app.borrow_mut();
        let sel = arrange::top_level(&a.selection);
        let Some(doc) = a.doc.as_mut() else { return };
        let by = format!("{}{sel:?}", prop.key);
        let what = format!("Change \u{201c}{}\u{201d}", prop.label);
        let changed = doc.change_joining(&what, &by, |s| {
            if screen {
                let _ = settings::set(s, prop.key, value);
            }
            for p in &sel {
                if let Some(item) = tree::item_mut(s, p) {
                    let _ = props::set(item, prop.key, value);
                }
            }
        });
        if changed {
            a.generation += 1;
        }
        changed
    };
    if changed {
        // Built again after this signal is over, the focus where it is
        // then (Tab or a click may have moved it on), the panel scrolled
        // as it was.
        let (app, ui, key) = (app.clone(), ui.clone(), prop.key);
        glib::idle_add_local_once(move || {
            // Where the keys went: a field of the panel (found again after
            // it is built anew), somewhere else (left alone, such as the
            // As screen format box), or nowhere (back to this field).
            let now = gtk::prelude::GtkWindowExt::focus(&ui.window);
            let to = focused(&ui);
            let adj = scroller(&ui).map(|s| s.vadjustment());
            let at = adj.as_ref().map(|a| a.value());
            refresh(&app, &ui);
            match (to, now) {
                (Some(k), _) => focus(&ui, k),
                (None, None) => focus(&ui, key),
                (None, Some(_)) => {}
            }
            if let (Some(adj), Some(at)) = (adj, at) {
                glib::idle_add_local_once(move || adj.set_value(at));
            }
        });
    }
}

/// Replaces the one selected item with what the text says.
fn apply_whole(app: &Shared, ui: &Ui, text: &str) {
    let item = match props::from_text(text) {
        Ok(i) => i,
        Err(e) => {
            ui.panel.text_note.add_css_class("error");
            ui.panel.text_note.set_text(&e);
            return;
        }
    };
    let changed = {
        let mut a = app.borrow_mut();
        let [path] = a.selection.as_slice() else { return };
        let path = path.clone();
        let Some(doc) = a.doc.as_mut() else { return };
        let changed = doc.change("Edit as screen format", |s| {
            if let Some(it) = tree::item_mut(s, &path) {
                *it = item;
            }
        });
        if changed {
            a.generation += 1;
        }
        changed
    };
    if changed {
        let (app, ui) = (app.clone(), ui.clone());
        glib::idle_add_local_once(move || {
            refresh(&app, &ui);
            say(&ui, Ok("Changed. Ctrl+Z takes it back.".into()));
        });
    }
}

/// Shows (or hides) what's wrong with what is being typed.
fn check_live(app: &Shared, key: &str, value: &str, note: &gtk::Label, field: &impl IsA<gtk::Widget>) {
    match problem(app, key, value) {
        Some(e) => {
            note.set_text(&e);
            note.set_visible(true);
            field.add_css_class("error");
        }
        None => {
            note.set_visible(false);
            field.remove_css_class("error");
        }
    }
}

/// Keeps a typed value when Enter is pressed or the focus leaves.
fn on_commit(widget: &impl IsA<gtk::Widget>, f: impl Fn() + 'static) {
    let f = Rc::new(f);
    let leave = gtk::EventControllerFocus::new();
    {
        let f = f.clone();
        leave.connect_leave(move |_| f());
    }
    widget.add_controller(leave);
    if let Some(e) = widget.dynamic_cast_ref::<gtk::Entry>() {
        e.connect_activate(move |_| f());
    }
}

fn control(
    app: &Shared,
    ui: &Ui,
    prop: &'static Prop,
    value: Option<&str>,
    files: &[String],
    note: &gtk::Label,
) -> gtk::Widget {
    let mixed = value.is_none();
    let now = value.unwrap_or_default().to_string();
    let (app, ui) = (app.clone(), ui.clone());
    match prop.kind {
        // Numbers that differ: a box to type one in for all (a spin button
        // can't be empty, and would show a number none of them has).
        Kind::Int { .. } | Kind::Num { .. } if mixed => text_entry(app, ui, prop, &now, mixed, note),
        Kind::Int { min, max } => {
            let spin = gtk::SpinButton::with_range(min as f64, max as f64, 1.0);
            spin.set_numeric(true);
            spin.set_width_chars(4);
            wheel_scrolls_panel(&spin);
            spin.set_value(now.parse().unwrap_or(0.0));
            if mixed {
                spin.set_text("");
            }
            spin.connect_value_changed(move |s| {
                apply(&app, &ui, prop, &(s.value() as i64).to_string());
            });
            spin.upcast()
        }
        Kind::Num { min, max, step } => {
            let spin = gtk::SpinButton::with_range(min, max, step);
            spin.set_digits(2);
            spin.set_width_chars(4);
            spin.set_numeric(true);
            wheel_scrolls_panel(&spin);
            spin.set_value(now.parse().unwrap_or(0.0));
            if mixed {
                spin.set_text("");
            }
            spin.connect_value_changed(move |s| {
                apply(
                    &app,
                    &ui,
                    prop,
                    &format!("{}", (s.value() * 100.0).round() / 100.0),
                );
            });
            spin.upcast()
        }
        Kind::Check => {
            let check = gtk::CheckButton::new();
            check.set_active(now == "true");
            check.set_inconsistent(mixed);
            check.connect_toggled(move |c| {
                c.set_inconsistent(false);
                apply(&app, &ui, prop, if c.is_active() { "true" } else { "false" });
            });
            check.upcast()
        }
        Kind::Choice(words) => choice(
            &app,
            &ui,
            prop,
            words.iter().map(|w| w.to_string()).collect(),
            &now,
            mixed,
        ),
        // An include's screen: one of the board's, from a list.
        Kind::Text if prop.key == "screen" => {
            let me = app
                .borrow()
                .doc
                .as_ref()
                .map(|d| d.name.clone())
                .unwrap_or_default();
            let mut words: Vec<String> = super::screen_names(&app.borrow().dirs)
                .into_iter()
                .map(|(n, _)| n)
                .filter(|n| *n != me)
                .collect();
            if !mixed && !words.contains(&now) {
                words.push(now.clone());
            }
            choice(&app, &ui, prop, words, &now, mixed)
        }
        Kind::Face => {
            let mut words: Vec<String> = props::FACES.iter().map(|w| w.to_string()).collect();
            if !mixed && !words.contains(&now) {
                words.push(now.clone());
            }
            choice(&app, &ui, prop, words, &now, mixed)
        }
        Kind::File { kind, optional } => file_control(&app, &ui, prop, kind, optional, files, &now, mixed),
        Kind::Color { .. } | Kind::Fill => color_control(&app, &ui, prop, &now, mixed, note),
        Kind::Long | Kind::Actions | Kind::RonLong => {
            let code = prop.kind != Kind::Long;
            let view = gtk::TextView::builder()
                .wrap_mode(gtk::WrapMode::WordChar)
                .monospace(code)
                .top_margin(4)
                .bottom_margin(4)
                .left_margin(4)
                .build();
            view.buffer().set_text(&now);
            let frame = gtk::Frame::new(None);
            frame.set_child(Some(&view));
            frame.set_size_request(
                -1,
                match prop.kind {
                    Kind::RonLong => 120,
                    Kind::Actions => 80,
                    _ => 60,
                },
            );
            let text_of = |v: &gtk::TextView| {
                let b = v.buffer();
                b.text(&b.start_iter(), &b.end_iter(), false).to_string()
            };
            {
                let (app, note, frame) = (app.clone(), note.clone(), frame.clone());
                view.buffer().connect_changed(move |b| {
                    let t = b.text(&b.start_iter(), &b.end_iter(), false).to_string();
                    check_live(&app, prop.key, &t, &note, &frame);
                });
            }
            let start = now.clone();
            {
                let (app, ui, weak) = (app.clone(), ui.clone(), view.downgrade());
                on_commit(&view, move || {
                    let Some(view) = weak.upgrade() else { return };
                    let t = text_of(&view);
                    if t != start {
                        apply(&app, &ui, prop, &t);
                    }
                });
            }
            if prop.kind != Kind::Actions && !matches!(prop.key, "menus" | "timers") {
                return frame.upcast();
            }
            // What a button does, the menu bar and the timers, chosen from
            // lists in plain words.
            frame.set_hexpand(true);
            let choose = thea_icons::tool(
                match prop.key {
                    "menus" => "thea-menu-add-symbolic",
                    "timers" => "alarm-symbolic",
                    _ => "thea-steps-symbolic",
                },
                "Choose…",
                match prop.key {
                    "menus" => "Build the menu bar from lists, in plain words",
                    "timers" => "Choose the timers and what they do, in plain words",
                    _ => "Choose what it does from lists, in plain words",
                },
            );
            choose.set_valign(gtk::Align::Start);
            let weak = view.downgrade();
            choose.connect_clicked(move |_| {
                let Some(view) = weak.upgrade() else { return };
                let text = text_of(&view);
                let bad = |e: String| {
                    say(
                        &ui,
                        Err(format!(
                            "{}: {e}. Put the text right, or empty it, first.",
                            prop.label
                        )),
                    )
                };
                let names = std::rc::Rc::new(super::helpers::names(&app));
                let parent = ui.window.clone();
                let parent = parent.upcast_ref::<gtk::Window>();
                // Puts the new text in the box and keeps it.
                let put: std::rc::Rc<dyn Fn(String)> = {
                    let (app, ui, weak) = (app.clone(), ui.clone(), view.downgrade());
                    std::rc::Rc::new(move |t: String| {
                        if let Some(v) = weak.upgrade() {
                            v.buffer().set_text(&t);
                        }
                        apply(&app, &ui, prop, &t);
                    })
                };
                if prop.kind == Kind::Actions {
                    match props::parse_actions(&text) {
                        Ok(list) => super::helpers::edit_steps(
                            parent,
                            names,
                            "What it does",
                            list,
                            std::rc::Rc::new(move |new| put(props::actions_text(&new))),
                        ),
                        Err(e) => bad(e),
                    }
                    return;
                }
                // The screen as it would be with this text, to read its
                // menus or timers from and write them back through.
                let screen = {
                    let a = app.borrow();
                    let Some(doc) = a.doc.as_ref() else { return };
                    let mut s = doc.screen.clone();
                    match settings::set(&mut s, prop.key, &text) {
                        Ok(()) => s,
                        Err(e) => {
                            drop(a);
                            bad(e);
                            return;
                        }
                    }
                };
                let back =
                    move |s: thea_screen::types::Screen| put(settings::get(&s, prop.key).unwrap_or_default());
                if prop.key == "menus" {
                    let start = screen.menus.clone();
                    super::helpers::edit_menus(
                        parent,
                        names,
                        start,
                        std::rc::Rc::new(move |m| {
                            let mut s = screen.clone();
                            s.menus = m;
                            back(s);
                        }),
                    );
                } else {
                    let start = screen.timers.clone();
                    super::helpers::edit_timers(
                        parent,
                        names,
                        start,
                        std::rc::Rc::new(move |t| {
                            let mut s = screen.clone();
                            s.timers = t;
                            back(s);
                        }),
                    );
                }
            });
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            row.append(&frame);
            row.append(&choose);
            row.upcast()
        }
        Kind::Text => text_entry(app, ui, prop, &now, mixed, note),
        Kind::Condition | Kind::Ron => {
            let field = text_entry(app.clone(), ui.clone(), prop, &now, mixed, note);
            let helped =
                prop.kind == Kind::Condition || matches!(prop.key, "on_hover" | "on_press" | "field_kind");
            match field.downcast_ref::<gtk::Entry>().cloned() {
                Some(entry) if helped => with_helper(app, ui, prop, field, entry),
                _ => field,
            }
        }
    }
}

/// `field` with a Choose… button beside it that opens its helper.
fn with_helper(
    app: Shared,
    ui: Ui,
    prop: &'static Prop,
    field: gtk::Widget,
    entry: gtk::Entry,
) -> gtk::Widget {
    use super::helpers;
    use std::rc::Rc;
    field.set_hexpand(true);
    let choose = thea_icons::tool(
        match prop.key {
            "field_kind" | "on_hover" | "on_press" => "document-edit-symbolic",
            _ => "thea-condition-symbolic",
        },
        "Choose…",
        match prop.key {
            "field_kind" => "Choose the kind of field from a list",
            "on_hover" | "on_press" => "Choose the look from a list",
            _ => "Build the condition from tests, in plain words",
        },
    );
    choose.set_valign(gtk::Align::Start);
    let weak = entry.downgrade();
    choose.connect_clicked(move |_| {
        let Some(entry) = weak.upgrade() else { return };
        let now = entry.text().to_string();
        let parent = ui.window.clone();
        let done: Rc<dyn Fn(String)> = {
            let (app, ui, weak) = (app.clone(), ui.clone(), entry.downgrade());
            Rc::new(move |new: String| {
                if let Some(e) = weak.upgrade() {
                    e.set_text(&new);
                }
                apply(&app, &ui, prop, &new);
            })
        };
        let parent = parent.upcast_ref::<gtk::Window>();
        match prop.key {
            "on_hover" => helpers::edit_look(parent, "Look when pointed at", &now, done),
            "on_press" => helpers::edit_look(parent, "Look when pressed", &now, done),
            "field_kind" => helpers::edit_field_kind(parent, &now, done),
            _ => helpers::edit_condition(parent, Rc::new(helpers::names(&app)), &now, done),
        }
    });
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    row.append(&field);
    row.append(&choose);
    row.upcast()
}

fn text_entry(
    app: Shared,
    ui: Ui,
    prop: &'static Prop,
    now: &str,
    mixed: bool,
    note: &gtk::Label,
) -> gtk::Widget {
    let entry = gtk::Entry::new();
    entry.set_text(now);
    // Small at least, as wide as the dock allows (#145 B19).
    entry.set_width_chars(4);
    if mixed {
        entry.set_placeholder_text(Some("(they differ)"));
    }
    if matches!(prop.kind, Kind::Condition | Kind::Ron) {
        entry.add_css_class("monospace");
    }
    {
        let (app, note) = (app.clone(), note.clone());
        entry.connect_changed(move |e| {
            if !(mixed && e.text().is_empty()) {
                check_live(&app, prop.key, &e.text(), &note, e);
            }
        });
    }
    let (e2, start) = (entry.clone(), now.to_string());
    on_commit(&entry, move || {
        let t = e2.text().to_string();
        if t != start && !(mixed && t.is_empty()) {
            apply(&app, &ui, prop, &t);
        }
    });
    entry.upcast()
}

fn choice(
    app: &Shared,
    ui: &Ui,
    prop: &'static Prop,
    words: Vec<String>,
    now: &str,
    mixed: bool,
) -> gtk::Widget {
    let mut shown: Vec<String> = words.iter().map(|w| props::choice_words(prop.key, w)).collect();
    // Items that differ say so first, as the boxes do; choosing it changes
    // nothing.
    let skip = usize::from(mixed);
    if mixed {
        shown.insert(0, "(they differ)".into());
    }
    let shown: Vec<&str> = shown.iter().map(String::as_str).collect();
    let drop = super::short_drop(&shown, 30);
    match words.iter().position(|w| w == now) {
        _ if mixed => drop.set_selected(0),
        Some(i) => drop.set_selected(i as u32),
        None => drop.set_selected(gtk::INVALID_LIST_POSITION),
    }
    let (app, ui) = (app.clone(), ui.clone());
    drop.connect_selected_notify(move |d| {
        let i = d.selected() as usize;
        if let Some(w) = i.checked_sub(skip).and_then(|i| words.get(i)) {
            apply(&app, &ui, prop, w);
        }
    });
    drop.upcast()
}

#[allow(clippy::too_many_arguments)]
fn file_control(
    app: &Shared,
    ui: &Ui,
    prop: &'static Prop,
    kind: FileKind,
    optional: bool,
    files: &[String],
    now: &str,
    mixed: bool,
) -> gtk::Widget {
    let mut words: Vec<String> = Vec::new();
    if optional {
        words.push(String::new());
    }
    words.extend(files.iter().filter(|f| FileKind::of(f) == Some(kind)).cloned());
    if !mixed && !words.iter().any(|w| w == now) {
        words.push(now.to_string());
    }
    let shown: Vec<String> = words
        .iter()
        .map(|w| {
            if w.is_empty() {
                "(none)".to_string()
            } else {
                w.clone()
            }
        })
        .collect();
    let shown_str: Vec<&str> = shown.iter().map(String::as_str).collect();
    let drop = super::short_drop(&shown_str, 30);
    drop.set_hexpand(true);
    match words.iter().position(|w| w == now) {
        Some(i) if !mixed => drop.set_selected(i as u32),
        _ => drop.set_selected(gtk::INVALID_LIST_POSITION),
    }
    {
        let (app, ui) = (app.clone(), ui.clone());
        drop.connect_selected_notify(move |d| {
            if let Some(w) = words.get(d.selected() as usize) {
                apply(&app, &ui, prop, w);
            }
        });
    }
    let add = thea_icons::tool(
        "list-add-symbolic",
        "Add…",
        &format!("Add a {} from the computer", kind.word()),
    );
    {
        let (app, ui) = (app.clone(), ui.clone());
        add.connect_clicked(move |_| {
            let (app2, ui2) = (app.clone(), ui.clone());
            super::tools::choose_file(&ui, &format!("Add a {}", kind.word()), Some(kind), move |path| {
                if let Some(name) = super::tools::take_file(&app2, &ui2, &path, Some(kind)) {
                    apply(&app2, &ui2, prop, &name);
                }
            });
        });
    }
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    b.append(&drop);
    b.append(&add);
    b.upcast()
}

pub(super) fn rgba_text(c: &gdk::RGBA) -> String {
    let to = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let (r, g, b, a) = (to(c.red()), to(c.green()), to(c.blue()), to(c.alpha()));
    if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    }
}

fn color_control(
    app: &Shared,
    ui: &Ui,
    prop: &'static Prop,
    now: &str,
    mixed: bool,
    note: &gtk::Label,
) -> gtk::Widget {
    let entry = gtk::Entry::new();
    entry.set_text(now);
    entry.set_hexpand(true);
    // Small at least, as wide as the dock allows (#145 B19).
    entry.set_width_chars(4);
    if mixed {
        entry.set_placeholder_text(Some("(they differ)"));
    } else if now.is_empty() {
        entry.set_placeholder_text(Some("(none)"));
    }
    let dialog = gtk::ColorDialog::builder().with_alpha(true).build();
    let pick = gtk::ColorDialogButton::new(Some(dialog));
    match thea_screen::color::parse_color(now) {
        Some(c) => {
            let f = |v: u8| f32::from(v) / 255.0;
            pick.set_rgba(&gdk::RGBA::new(f(c.0), f(c.1), f(c.2), f(c.3)));
        }
        // No color: an empty swatch, not the button's own red.
        None => pick.set_rgba(&gdk::RGBA::new(0.0, 0.0, 0.0, 0.0)),
    }
    {
        let (app, note) = (app.clone(), note.clone());
        entry.connect_changed(move |e| check_live(&app, prop.key, &e.text(), &note, e));
    }
    {
        let (app, ui, e2, start) = (app.clone(), ui.clone(), entry.clone(), now.to_string());
        on_commit(&entry, move || {
            let t = e2.text().to_string();
            if t != start && !(mixed && t.is_empty()) {
                apply(&app, &ui, prop, &t);
            }
        });
    }
    {
        let (app, ui, e2) = (app.clone(), ui.clone(), entry.clone());
        pick.connect_rgba_notify(move |b| {
            let t = rgba_text(&b.rgba());
            if e2.text() != t {
                e2.set_text(&t);
                apply(&app, &ui, prop, &t);
            }
        });
    }
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    b.append(&entry);
    b.append(&pick);
    b.upcast()
}

/// The mouse wheel over a number box scrolls the panel, as everywhere
/// else in it, instead of changing the number on the way past.
fn wheel_scrolls_panel(spin: &gtk::SpinButton) {
    let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
    wheel.connect_scroll(|c, _, dy| {
        let scroller = c
            .widget()
            .and_then(|w| w.ancestor(gtk::ScrolledWindow::static_type()))
            .and_then(|w| w.downcast::<gtk::ScrolledWindow>().ok());
        if let Some(s) = scroller {
            let adj = s.vadjustment();
            let step = (adj.page_size() / 10.0).max(20.0);
            adj.set_value(adj.value() + dy * step);
        }
        glib::Propagation::Stop
    });
    spin.add_controller(wheel);
}
