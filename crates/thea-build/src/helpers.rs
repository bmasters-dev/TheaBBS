//! Helpers beside the Properties fields, asked for by the admin during
//! 10.10: what a button does, chosen from lists and said in plain words
//! (thea_build::steps), instead of typed as screen format.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk4 as gtk;
use thea_build::make::FileKind;
use thea_build::steps::{self, KINDS, Pick, Slot, Value};
use thea_build::{geom, props, tree};
use thea_screen::types::Action;

use super::Shared;

/// The board's names the lists offer.
#[derive(Debug, Default, Clone)]
pub struct Names {
    screens: Vec<String>,
    flags: Vec<String>,
    rooms: Vec<String>,
    forums: Vec<String>,
    libraries: Vec<String>,
    documents: Vec<String>,
    addons: Vec<String>,
    sounds: Vec<String>,
    templates: Vec<String>,
    ids: Vec<String>,
}

impl Names {
    fn of(&self, p: Pick) -> Vec<String> {
        match p {
            Pick::Screen => self.screens.clone(),
            Pick::Flag => self.flags.clone(),
            Pick::Room => self.rooms.clone(),
            Pick::Forum => self.forums.clone(),
            Pick::Library => self.libraries.clone(),
            Pick::Document => self.documents.clone(),
            Pick::Addon => self.addons.clone(),
            Pick::Sound => self.sounds.clone(),
            Pick::Template => self.templates.clone(),
            Pick::Id => self.ids.clone(),
            Pick::Handler => steps::HANDLERS
                .iter()
                .map(|h| h.to_string())
                .chain(self.addons.iter().cloned())
                .collect(),
        }
    }

    /// What an empty list means, as a tip.
    fn none(p: Pick) -> &'static str {
        match p {
            Pick::Screen => "No screens yet",
            Pick::Flag => "No flags that screens may set: thea-conf's Flags page marks them",
            Pick::Room => "No chat rooms on the board yet",
            Pick::Forum => "No forums on the board yet",
            Pick::Library => "No file libraries on the board yet",
            Pick::Document => "No documents on the board yet",
            Pick::Addon => "No add-ons installed",
            Pick::Sound => "No sounds in this screen yet: add one on the Files tab",
            Pick::Template => "No templates that screens may apply: thea-conf's Templates page marks them",
            Pick::Id => "No items with an id on this screen",
            Pick::Handler => "",
        }
    }

    /// Conditions often wanted, for the When list.
    fn conditions(&self) -> Vec<String> {
        let mut c: Vec<String> = [
            "user.approved",
            "not user.approved",
            "session.new_member",
            "session.new_mail",
            "session.adult",
            "user.visits > 10",
            "time.hour < 12",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        c.extend(self.flags.iter().map(|f| format!("flag.{f}")));
        c
    }
}

/// Reads the names from the board and the open screen. What can't be
/// read is left empty: the boxes still take typed names.
pub fn names(app: &Shared) -> Names {
    let a = app.borrow();
    let mut n = Names {
        screens: super::screen_names(&a.dirs).into_iter().map(|(s, _)| s).collect(),
        ..Names::default()
    };
    if let Some(doc) = a.doc.as_ref() {
        n.sounds = doc
            .assets
            .keys()
            .filter(|f| FileKind::of(f) == Some(FileKind::Sound))
            .cloned()
            .collect();
        let mut ids: Vec<String> = geom::placed(&doc.screen, &a.samples)
            .into_iter()
            .filter_map(|(p, ..)| {
                tree::item(&doc.screen, &p)
                    .and_then(|i| i.id())
                    .map(str::to_string)
            })
            .filter(|id| !id.is_empty())
            .collect();
        ids.sort();
        ids.dedup();
        n.ids = ids;
    }
    let dir = a.dirs.board.clone();
    drop(a);
    if let Ok(b) = thea_conf::board::Board::open(&dir) {
        let s = &b.store;
        n.flags = b
            .run(s.flag_definitions())
            .unwrap_or_default()
            .into_iter()
            .filter(|f| f.screen_settable)
            .map(|f| f.name)
            .collect();
        n.templates = b
            .run(s.templates())
            .unwrap_or_default()
            .into_iter()
            .filter(|t| t.screen_applicable)
            .map(|t| t.name)
            .collect();
        n.rooms = b
            .run(s.rooms())
            .unwrap_or_default()
            .into_iter()
            .map(|r| r.name)
            .collect();
        n.forums = b
            .run(s.forums())
            .unwrap_or_default()
            .into_iter()
            .map(|f| f.name)
            .collect();
        n.libraries = b
            .run(s.libraries(None))
            .unwrap_or_default()
            .into_iter()
            .map(|l| l.name)
            .collect();
        n.addons = b
            .run(s.addons())
            .unwrap_or_default()
            .into_iter()
            .map(|r| r.name)
            .collect();
        if let Ok(config) = b.settings.config() {
            n.documents = b.run(thea_server::documents::all(&config.path(&config.paths.documents)));
        }
    }
    n
}

fn window(parent: &gtk::Window, title: &str, child: &gtk::Box) -> gtk::Window {
    child.set_margin_start(14);
    child.set_margin_end(14);
    child.set_margin_top(14);
    child.set_margin_bottom(14);
    gtk::Window::builder()
        .title(title)
        .transient_for(parent)
        .modal(true)
        .child(child)
        .build()
}

fn closes_on_escape(w: &gtk::Window) {
    let keys = gtk::EventControllerKey::new();
    let w2 = w.clone();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gtk::gdk::Key::Escape {
            w2.close();
            return gtk::glib::Propagation::Stop;
        }
        gtk::glib::Propagation::Proceed
    });
    w.add_controller(keys);
}

fn wrapped(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .build()
}

/// A list of steps, said in words, to add to, change, remove and put in
/// order; `done` gets them on OK.
pub fn edit_steps(
    parent: &gtk::Window,
    names: Rc<Names>,
    title: &str,
    start: Vec<Action>,
    done: Rc<dyn Fn(Vec<Action>)>,
) {
    let list_now = Rc::new(RefCell::new(start));
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.append(&wrapped("The steps, done one after another when it is clicked:"));
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::Single);
    list.add_css_class("boxed-list");
    let scroll = gtk::ScrolledWindow::builder()
        .child(&list)
        .min_content_height(220)
        .min_content_width(460)
        .vexpand(true)
        .hexpand(true)
        .build();
    let side = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let add = gtk::Button::with_label("Add a step…");
    add.add_css_class("suggested-action");
    let change = gtk::Button::with_label("Change…");
    let remove = gtk::Button::with_label("Remove");
    let up = gtk::Button::with_label("Move up");
    let down = gtk::Button::with_label("Move down");
    for b in [&add, &change, &remove, &up, &down] {
        side.append(b);
    }
    let middle = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    middle.append(&scroll);
    middle.append(&side);
    body.append(&middle);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    let cancel = gtk::Button::with_label("Cancel");
    let ok = gtk::Button::with_label("OK");
    ok.add_css_class("suggested-action");
    buttons.append(&cancel);
    buttons.append(&ok);
    body.append(&buttons);
    let win = window(parent, title, &body);
    win.set_default_size(640, 380);
    closes_on_escape(&win);

    // Fills the list again, `chosen` chosen.
    type Refill = Rc<dyn Fn(Option<usize>)>;
    let refill: Refill = {
        let (list, now) = (list.clone(), list_now.clone());
        let (change, remove, up, down) = (change.clone(), remove.clone(), up.clone(), down.clone());
        Rc::new(move |chosen: Option<usize>| {
            while let Some(c) = list.first_child() {
                list.remove(&c);
            }
            let steps = now.borrow();
            if steps.is_empty() {
                let empty = wrapped("Nothing yet: Add a step… to choose one.");
                empty.add_css_class("dim-label");
                empty.set_margin_top(8);
                empty.set_margin_bottom(8);
                empty.set_margin_start(8);
                list.append(&empty);
                if let Some(r) = list.row_at_index(0) {
                    r.set_selectable(false);
                    r.set_activatable(false);
                }
            }
            for (i, s) in steps.iter().enumerate() {
                let l = wrapped(&format!("{}. {}", i + 1, steps::say(s)));
                l.set_margin_top(6);
                l.set_margin_bottom(6);
                l.set_margin_start(8);
                l.set_margin_end(8);
                list.append(&l);
            }
            let n = steps.len();
            let chosen = chosen.filter(|c| *c < n);
            if let Some(c) = chosen
                && let Some(r) = list.row_at_index(c as i32)
            {
                list.select_row(Some(&r));
            }
            for b in [&change, &remove] {
                b.set_sensitive(chosen.is_some());
            }
            up.set_sensitive(chosen.is_some_and(|c| c > 0));
            down.set_sensitive(chosen.is_some_and(|c| c + 1 < n));
        })
    };
    refill(None);
    let chosen = {
        let (list, now) = (list.clone(), list_now.clone());
        move || {
            list.selected_row()
                .map(|r| r.index() as usize)
                .filter(|i| *i < now.borrow().len())
        }
    };
    {
        let (change, remove, up, down, now) = (
            change.clone(),
            remove.clone(),
            up.clone(),
            down.clone(),
            list_now.clone(),
        );
        list.connect_row_selected(move |_, row| {
            let n = now.borrow().len();
            let at = row.map(|r| r.index() as usize).filter(|i| *i < n);
            for b in [&change, &remove] {
                b.set_sensitive(at.is_some());
            }
            up.set_sensitive(at.is_some_and(|c| c > 0));
            down.set_sensitive(at.is_some_and(|c| c + 1 < n));
        });
    }
    {
        let (win, names, now, refill) = (win.clone(), names.clone(), list_now.clone(), refill.clone());
        add.connect_clicked(move |_| {
            let (now, refill) = (now.clone(), refill.clone());
            edit_step(
                win.upcast_ref(),
                names.clone(),
                None,
                Rc::new(move |a| {
                    now.borrow_mut().push(a);
                    let n = now.borrow().len();
                    refill(Some(n - 1));
                }),
            );
        });
    }
    let change_it: Rc<dyn Fn()> = {
        let (win, names, now, refill, chosen) = (
            win.clone(),
            names.clone(),
            list_now.clone(),
            refill.clone(),
            chosen.clone(),
        );
        Rc::new(move || {
            let Some(i) = chosen() else { return };
            let start = now.borrow().get(i).cloned();
            let (now, refill) = (now.clone(), refill.clone());
            edit_step(
                win.upcast_ref(),
                names.clone(),
                start,
                Rc::new(move |a| {
                    if let Some(slot) = now.borrow_mut().get_mut(i) {
                        *slot = a;
                    }
                    refill(Some(i));
                }),
            );
        })
    };
    {
        let c = change_it.clone();
        change.connect_clicked(move |_| c());
    }
    list.connect_row_activated(move |_, _| change_it());
    {
        let (now, refill, chosen) = (list_now.clone(), refill.clone(), chosen.clone());
        remove.connect_clicked(move |_| {
            if let Some(i) = chosen() {
                now.borrow_mut().remove(i);
                refill((!now.borrow().is_empty()).then_some(i.saturating_sub(1)));
            }
        });
    }
    {
        let (now, refill, chosen) = (list_now.clone(), refill.clone(), chosen.clone());
        up.connect_clicked(move |_| {
            if let Some(i) = chosen().filter(|i| *i > 0) {
                now.borrow_mut().swap(i, i - 1);
                refill(Some(i - 1));
            }
        });
    }
    {
        let (now, refill, chosen) = (list_now.clone(), refill.clone(), chosen.clone());
        down.connect_clicked(move |_| {
            if let Some(i) = chosen().filter(|i| *i + 1 < now.borrow().len()) {
                now.borrow_mut().swap(i, i + 1);
                refill(Some(i + 1));
            }
        });
    }
    {
        let w = win.clone();
        cancel.connect_clicked(move |_| w.close());
    }
    {
        let w = win.clone();
        ok.connect_clicked(move |_| {
            done(list_now.borrow().clone());
            w.close();
        });
    }
    win.set_default_widget(Some(&ok));
    win.present();
    add.grab_focus();
}

/// A box to type a name in, with a list of the board's beside it.
fn pick_entry(words: Vec<String>, now: &str, none: &str) -> (gtk::Box, gtk::Entry) {
    let entry = gtk::Entry::new();
    entry.set_text(now);
    entry.set_hexpand(true);
    let pop = gtk::Popover::new();
    let list = gtk::ListBox::new();
    for w in &words {
        let l = gtk::Label::new(Some(w));
        l.set_xalign(0.0);
        l.set_margin_start(6);
        l.set_margin_end(6);
        l.set_margin_top(3);
        l.set_margin_bottom(3);
        list.append(&l);
    }
    let scroll = gtk::ScrolledWindow::builder()
        .child(&list)
        .propagate_natural_height(true)
        .max_content_height(320)
        .min_content_width(220)
        .build();
    pop.set_child(Some(&scroll));
    let menu = gtk::MenuButton::builder().popover(&pop).build();
    if words.is_empty() {
        menu.set_sensitive(false);
        menu.set_tooltip_text(Some(&format!("{none}; you can type a name")));
    } else {
        menu.set_tooltip_text(Some("Choose from the list"));
    }
    menu.update_property(&[gtk::accessible::Property::Label("Choose from the list")]);
    {
        let (entry, pop) = (entry.clone(), pop.clone());
        list.connect_row_activated(move |_, row| {
            if let Some(w) = words.get(row.index() as usize) {
                entry.set_text(w);
                entry.set_position(-1);
            }
            pop.popdown();
        });
    }
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    row.add_css_class("linked");
    row.append(&entry);
    row.append(&menu);
    (row, entry)
}

fn blank(slot: Slot) -> Value {
    match slot {
        Slot::Steps => Value::Steps(Vec::new()),
        Slot::Choice(c) => Value::Words(c.first().map(|s| s.to_string()).unwrap_or_default()),
        _ => Value::Words(String::new()),
    }
}

fn steps_words(v: &Value) -> String {
    match v {
        Value::Steps(s) if s.is_empty() => "Nothing yet".into(),
        Value::Steps(s) => s
            .iter()
            .enumerate()
            .map(|(i, a)| format!("{}. {}", i + 1, steps::say(a)))
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Words(_) => String::new(),
    }
}

/// One step: its kind chosen from a list on the left, its parts on the
/// right, what it will do said under them; `done` gets it on OK.
fn edit_step(parent: &gtk::Window, names: Rc<Names>, start: Option<Action>, done: Rc<dyn Fn(Action)>) {
    let first = start.as_ref().and_then(steps::split);
    let state: Rc<RefCell<(usize, Vec<Value>)>> = Rc::new(RefCell::new(
        first.clone().unwrap_or((0, vec![blank(KINDS[0].parts[0].slot)])),
    ));

    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    let kinds = gtk::ListBox::new();
    kinds.set_selection_mode(gtk::SelectionMode::Browse);
    for k in KINDS {
        let l = gtk::Label::new(Some(k.name));
        l.set_xalign(0.0);
        l.set_margin_start(10);
        l.set_margin_end(10);
        l.set_margin_top(4);
        l.set_margin_bottom(4);
        kinds.append(&l);
    }
    kinds.set_header_func(|row, before| {
        let i = row.index() as usize;
        let new_group = match before {
            None => true,
            Some(b) => KINDS.get(b.index() as usize).map(|k| k.group) != KINDS.get(i).map(|k| k.group),
        };
        if new_group && let Some(k) = KINDS.get(i) {
            let h = gtk::Label::new(Some(k.group));
            h.set_xalign(0.0);
            h.add_css_class("heading");
            h.set_margin_start(6);
            h.set_margin_top(10);
            h.set_margin_bottom(2);
            row.set_header(Some(&h));
        } else {
            row.set_header(None::<&gtk::Widget>);
        }
    });
    let left = gtk::ScrolledWindow::builder()
        .child(&kinds)
        .min_content_width(250)
        .min_content_height(420)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    let right = gtk::Box::new(gtk::Orientation::Vertical, 8);
    right.set_hexpand(true);
    right.set_size_request(420, -1);
    let name = gtk::Label::new(None);
    name.set_xalign(0.0);
    name.add_css_class("title-4");
    let about = wrapped("");
    about.add_css_class("dim-label");
    let parts = gtk::Grid::builder().row_spacing(8).column_spacing(10).build();
    let preview = wrapped("");
    preview.set_vexpand(true);
    preview.set_valign(gtk::Align::End);
    right.append(&name);
    right.append(&about);
    right.append(&parts);
    right.append(&preview);
    let both = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    both.append(&left);
    both.append(&right);
    body.append(&both);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    let cancel = gtk::Button::with_label("Cancel");
    let ok = gtk::Button::with_label("OK");
    ok.add_css_class("suggested-action");
    buttons.append(&cancel);
    buttons.append(&ok);
    body.append(&buttons);
    let win = window(
        parent,
        if start.is_some() {
            "Change the step"
        } else {
            "Add a step"
        },
        &body,
    );
    closes_on_escape(&win);

    let update: Rc<dyn Fn()> = {
        let (state, preview, ok) = (state.clone(), preview.clone(), ok.clone());
        Rc::new(move || {
            let (k, v) = &*state.borrow();
            match steps::build(*k, v) {
                Ok(a) => {
                    preview.set_markup(&format!(
                        "<b>It will:</b> {}",
                        gtk::glib::markup_escape_text(&steps::say(&a))
                    ));
                    ok.set_sensitive(true);
                }
                Err(e) => {
                    preview.set_markup(&format!(
                        "<b>Still to do:</b> {}",
                        gtk::glib::markup_escape_text(&e)
                    ));
                    ok.set_sensitive(false);
                }
            }
        })
    };

    // The parts of the kind now chosen, made again when it changes.
    let fill: Rc<dyn Fn()> = {
        let (state, parts, name, about, names, update, win) = (
            state.clone(),
            parts.clone(),
            name.clone(),
            about.clone(),
            names.clone(),
            update.clone(),
            win.clone(),
        );
        Rc::new(move || {
            while let Some(c) = parts.first_child() {
                parts.remove(&c);
            }
            let k = state.borrow().0;
            let kind = &KINDS[k];
            name.set_text(kind.name);
            let more = if kind.parts.is_empty() {
                format!("{} Nothing more to choose.", kind.about)
            } else {
                kind.about.to_string()
            };
            about.set_text(&more);
            for (i, part) in kind.parts.iter().enumerate() {
                let now = state
                    .borrow()
                    .1
                    .get(i)
                    .cloned()
                    .unwrap_or_else(|| blank(part.slot));
                let label = gtk::Label::new(Some(&if part.optional {
                    format!("{} (if wanted)", part.label)
                } else {
                    part.label.to_string()
                }));
                label.set_xalign(0.0);
                label.set_valign(gtk::Align::Start);
                label.set_margin_top(6);
                parts.attach(&label, 0, i as i32, 1, 1);
                let words = match &now {
                    Value::Words(w) => w.clone(),
                    Value::Steps(_) => String::new(),
                };
                let set = {
                    let (state, update) = (state.clone(), update.clone());
                    move |v: Value| {
                        if let Some(slot) = state.borrow_mut().1.get_mut(i) {
                            *slot = v;
                        }
                        update();
                    }
                };
                let control: gtk::Widget = match part.slot {
                    Slot::Name(p) => {
                        let (row, entry) = pick_entry(names.of(p), &words, Names::none(p));
                        entry.connect_changed(move |e| set(Value::Words(e.text().to_string())));
                        row.upcast()
                    }
                    Slot::Words | Slot::Number => {
                        let entry = gtk::Entry::new();
                        entry.set_text(&words);
                        entry.set_hexpand(true);
                        if part.slot == Slot::Number {
                            entry.set_input_purpose(gtk::InputPurpose::Digits);
                        }
                        entry.connect_changed(move |e| set(Value::Words(e.text().to_string())));
                        entry.upcast()
                    }
                    Slot::Condition => {
                        let (row, entry) = pick_entry(names.conditions(), &words, "");
                        entry.add_css_class("monospace");
                        let note = wrapped("");
                        note.add_css_class("error");
                        note.set_visible(false);
                        let n2 = note.clone();
                        entry.connect_changed(move |e| {
                            let t = e.text().to_string();
                            let bad = (!t.trim().is_empty())
                                .then(|| props::check_condition(&t).err())
                                .flatten();
                            n2.set_visible(bad.is_some());
                            n2.set_text(&bad.unwrap_or_default());
                            set(Value::Words(t));
                        });
                        let col = gtk::Box::new(gtk::Orientation::Vertical, 2);
                        col.append(&row);
                        col.append(&note);
                        col.upcast()
                    }
                    Slot::Choice(options) => {
                        let drop = gtk::DropDown::from_strings(options);
                        let at = options.iter().position(|o| *o == words).unwrap_or(0);
                        drop.set_selected(at as u32);
                        drop.connect_selected_notify(move |d| {
                            if let Some(o) = options.get(d.selected() as usize) {
                                set(Value::Words(o.to_string()));
                            }
                        });
                        drop.upcast()
                    }
                    Slot::Steps => {
                        let shown = wrapped(&steps_words(&now));
                        shown.set_hexpand(true);
                        let b = gtk::Button::with_label("Steps…");
                        b.set_valign(gtk::Align::Start);
                        b.set_tooltip_text(Some(&format!(
                            "Choose the steps for {}",
                            part.label.to_lowercase()
                        )));
                        let (state, names, win, shown2) =
                            (state.clone(), names.clone(), win.clone(), shown.clone());
                        let label = part.label;
                        let set = Rc::new(set);
                        b.connect_clicked(move |_| {
                            let start = match state.borrow().1.get(i) {
                                Some(Value::Steps(s)) => s.clone(),
                                _ => Vec::new(),
                            };
                            let (set, shown) = (set.clone(), shown2.clone());
                            edit_steps(
                                win.upcast_ref(),
                                names.clone(),
                                label,
                                start,
                                Rc::new(move |s| {
                                    let v = Value::Steps(s);
                                    shown.set_text(&steps_words(&v));
                                    set(v);
                                }),
                            );
                        });
                        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                        row.append(&shown);
                        row.append(&b);
                        row.upcast()
                    }
                };
                control.set_hexpand(true);
                parts.attach(&control, 1, i as i32, 1, 1);
            }
            update();
        })
    };

    {
        let (state, fill) = (state.clone(), fill.clone());
        kinds.connect_row_selected(move |_, row| {
            let Some(k) = row.map(|r| r.index() as usize) else {
                return;
            };
            {
                let mut st = state.borrow_mut();
                if st.0 == k && st.1.len() == KINDS[k].parts.len() {
                    return;
                }
                // Words typed for the first part go along when they can.
                let carried = match (st.1.first(), KINDS[k].parts.first().map(|p| p.slot)) {
                    (Some(Value::Words(w)), Some(Slot::Words | Slot::Name(_))) if !w.is_empty() => {
                        Some(Value::Words(w.clone()))
                    }
                    _ => None,
                };
                st.0 = k;
                st.1 = KINDS[k].parts.iter().map(|p| blank(p.slot)).collect();
                if let (Some(c), Some(slot)) = (carried, st.1.first_mut()) {
                    *slot = c;
                }
            }
            fill();
        });
    }
    {
        // Pad what split gave to every part.
        let mut st = state.borrow_mut();
        let k = st.0;
        while st.1.len() < KINDS[k].parts.len() {
            let slot = KINDS[k].parts[st.1.len()].slot;
            st.1.push(blank(slot));
        }
    }
    let at = state.borrow().0;
    if let Some(r) = kinds.row_at_index(at as i32) {
        kinds.select_row(Some(&r));
    }
    fill();
    {
        let w = win.clone();
        cancel.connect_clicked(move |_| w.close());
    }
    {
        let w = win.clone();
        ok.connect_clicked(move |_| {
            let built = {
                let (k, v) = &*state.borrow();
                steps::build(*k, v)
            };
            if let Ok(a) = built {
                done(a);
                w.close();
            }
        });
    }
    win.set_default_widget(Some(&ok));
    win.present();
    if let Some(r) = kinds.row_at_index(at as i32) {
        r.grab_focus();
    }
}
