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
    all_flags: Vec<String>,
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

    /// Every flag a condition may test (not only those screens set).
    fn flags_all(&self) -> Vec<(String, String)> {
        self.all_flags
            .iter()
            .map(|f| (f.clone(), String::new()))
            .collect()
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
        let defined = b.run(s.flag_definitions()).unwrap_or_default();
        n.all_flags = defined.iter().map(|f| f.name.clone()).collect();
        n.flags = defined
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
        .max_width_chars(64)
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
    // A click chooses a row; a double-click or Enter changes it.
    list.set_activate_on_single_click(false);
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
    let add = thea_icons::tool(
        "list-add-symbolic",
        "Add a step…",
        "Choose a step to add at the end",
    );
    add.add_css_class("suggested-action");
    let change = thea_icons::tool("document-edit-symbolic", "Change…", "Change the chosen step");
    let remove = thea_icons::tool("list-remove-symbolic", "Remove", "Take the chosen step out");
    let up = thea_icons::tool("go-up-symbolic", "Move up", "Do the chosen step sooner");
    let down = thea_icons::tool("go-down-symbolic", "Move down", "Do the chosen step later");
    side.set_valign(gtk::Align::Start);
    for b in [&add, &change, &remove, &up, &down] {
        side.append(b);
    }
    let middle = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    middle.append(&scroll);
    middle.append(&side);
    body.append(&middle);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    let cancel = thea_icons::worded("window-close-symbolic", "Cancel");
    let ok = thea_icons::worded("object-select-symbolic", "OK");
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
    pick_entry_described(words.into_iter().map(|w| (w, String::new())).collect(), now, none)
}

/// The same, each name with what it means beside it in the list.
fn pick_entry_described(words: Vec<(String, String)>, now: &str, none: &str) -> (gtk::Box, gtk::Entry) {
    let entry = gtk::Entry::new();
    entry.set_text(now);
    entry.set_hexpand(true);
    let pop = gtk::Popover::new();
    let list = gtk::ListBox::new();
    for (w, means) in &words {
        let l = gtk::Label::new(None);
        if means.is_empty() {
            l.set_text(w);
        } else {
            l.set_markup(&format!(
                "{}  <span alpha=\"60%\">{}</span>",
                gtk::glib::markup_escape_text(w),
                gtk::glib::markup_escape_text(means)
            ));
        }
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
        .min_content_width(if words.iter().any(|(_, m)| !m.is_empty()) {
            400
        } else {
            220
        })
        .build();
    pop.set_child(Some(&scroll));
    let menu = gtk::MenuButton::builder().popover(&pop).build();
    if words.is_empty() {
        menu.set_sensitive(false);
        thea_icons::name_it(
            &menu,
            "Choose from the list",
            &format!("{none}; you can type a name"),
        );
    } else {
        thea_icons::name_it(&menu, "Choose from the list", "");
    }
    {
        let (entry, pop) = (entry.clone(), pop.clone());
        list.connect_row_activated(move |_, row| {
            if let Some((w, _)) = words.get(row.index() as usize) {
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
    let cancel = thea_icons::worded("window-close-symbolic", "Cancel");
    let ok = thea_icons::worded("object-select-symbolic", "OK");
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
                        let b = thea_icons::tool(
                            "thea-steps-symbolic",
                            "Steps…",
                            &format!("Choose the steps for {}", part.label.to_lowercase()),
                        );
                        b.set_valign(gtk::Align::Start);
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

/// The OK and Cancel row of a helper, and the window round `body`.
fn finish(parent: &gtk::Window, title: &str, body: &gtk::Box) -> (gtk::Window, gtk::Button) {
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    buttons.set_margin_top(6);
    let cancel = thea_icons::worded("window-close-symbolic", "Cancel");
    let ok = thea_icons::worded("object-select-symbolic", "OK");
    ok.add_css_class("suggested-action");
    buttons.append(&cancel);
    buttons.append(&ok);
    body.append(&buttons);
    let win = window(parent, title, body);
    closes_on_escape(&win);
    let w = win.clone();
    cancel.connect_clicked(move |_| w.close());
    win.set_default_widget(Some(&ok));
    (win, ok)
}

/// A note that the helper can't show what the field holds now, and that
/// OK replaces it.
fn replaces(body: &gtk::Box, now: &str) {
    let l = wrapped(&format!(
        "What it holds now (“{now}”) is more than this helper shows; OK replaces it."
    ));
    l.add_css_class("dim-label");
    body.append(&l);
}

fn rgba_of(text: &str) -> gtk::gdk::RGBA {
    thea_screen::color::parse_color(text)
        .map(|c| {
            gtk::gdk::RGBA::new(
                f32::from(c.0) / 255.0,
                f32::from(c.1) / 255.0,
                f32::from(c.2) / 255.0,
                f32::from(c.3) / 255.0,
            )
        })
        .unwrap_or(gtk::gdk::RGBA::new(1.0, 0.84, 0.0, 0.4))
}

/// How a button looks while pointed at or pressed.
pub fn edit_look(parent: &gtk::Window, title: &str, now: &str, done: Rc<dyn Fn(String)>) {
    use thea_build::plain::{LOOKS, look_split, look_text};
    let start = look_split(now);
    let (look, color) = start.clone().unwrap_or_default();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.append(&wrapped(
        "How the button changes while the pointer is on it or it is pressed. Most useful for a \
         hotspot, which shows nothing otherwise.",
    ));
    let drop = gtk::DropDown::from_strings(LOOKS);
    drop.set_selected(look as u32);
    let dialog = gtk::ColorDialog::new();
    dialog.set_with_alpha(true);
    dialog.set_title("The look's color");
    let pick = gtk::ColorDialogButton::new(Some(dialog));
    pick.set_rgba(&rgba_of(if color.is_empty() { "#ffd70060" } else { &color }));
    let color_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    color_row.append(&gtk::Label::new(Some("Color")));
    color_row.append(&pick);
    body.append(&drop);
    body.append(&color_row);
    if start.is_none() {
        replaces(&body, now);
    }
    let (win, ok) = finish(parent, title, &body);
    let shows = {
        let (drop, color_row) = (drop.clone(), color_row.clone());
        move || color_row.set_visible(drop.selected() >= 3)
    };
    shows();
    drop.connect_selected_notify(move |_| shows());
    {
        let w = win.clone();
        ok.connect_clicked(move |_| {
            let c = super::panel::rgba_text(&pick.rgba());
            done(look_text(drop.selected() as usize, &c));
            w.close();
        });
    }
    win.present();
}

/// What kind of field it is.
pub fn edit_field_kind(parent: &gtk::Window, now: &str, done: Rc<dyn Fn(String)>) {
    use thea_build::plain::{FIELD_KINDS, FieldParts, field_build, field_split};
    let start = props::ron_value::<thea_screen::types::FieldKind>(now).ok();
    let parts = start.as_ref().map(field_split).unwrap_or_default();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.append(&wrapped("What members fill in here."));
    let drop = gtk::DropDown::from_strings(FIELD_KINDS);
    drop.set_selected(parts.kind as u32);
    body.append(&drop);
    let grid = gtk::Grid::builder().row_spacing(8).column_spacing(10).build();
    let max = gtk::SpinButton::with_range(1.0, 100_000.0, 1.0);
    max.set_value(f64::from(parts.max));
    let low = gtk::SpinButton::with_range(-1e12, 1e12, 1.0);
    low.set_value(parts.low as f64);
    let high = gtk::SpinButton::with_range(-1e12, 1e12, 1.0);
    high.set_value(parts.high as f64);
    let choices = gtk::TextView::builder()
        .top_margin(4)
        .bottom_margin(4)
        .left_margin(4)
        .build();
    choices.buffer().set_text(&parts.choices.join("\n"));
    let frame = gtk::Frame::new(None);
    frame.set_child(Some(&choices));
    frame.set_size_request(260, 110);
    let rows: [(&str, gtk::Widget); 4] = [
        ("Most letters", max.clone().upcast()),
        ("Smallest", low.clone().upcast()),
        ("Largest", high.clone().upcast()),
        ("Choices, one a line", frame.clone().upcast()),
    ];
    let mut labels = Vec::new();
    for (i, (l, w)) in rows.iter().enumerate() {
        let label = gtk::Label::new(Some(l));
        label.set_xalign(0.0);
        label.set_valign(gtk::Align::Start);
        label.set_margin_top(6);
        grid.attach(&label, 0, i as i32, 1, 1);
        grid.attach(w, 1, i as i32, 1, 1);
        labels.push((label, w.clone()));
    }
    body.append(&grid);
    let problem = wrapped("");
    problem.add_css_class("error");
    body.append(&problem);
    if start.is_none() && !now.trim().is_empty() {
        replaces(&body, now);
    }
    let (win, ok) = finish(parent, "What kind of field", &body);
    let gather = {
        let (drop, max, low, high, choices) = (
            drop.clone(),
            max.clone(),
            low.clone(),
            high.clone(),
            choices.clone(),
        );
        move || {
            let b = choices.buffer();
            FieldParts {
                kind: drop.selected() as usize,
                max: max.value() as u32,
                low: low.value() as i64,
                high: high.value() as i64,
                choices: b
                    .text(&b.start_iter(), &b.end_iter(), false)
                    .lines()
                    .map(str::to_string)
                    .collect(),
            }
        }
    };
    let shows = {
        let (drop, labels) = (drop.clone(), labels.clone());
        move || {
            let k = drop.selected();
            for (i, (l, w)) in labels.iter().enumerate() {
                let on = match i {
                    0 => k <= 1,
                    1 | 2 => k == 3,
                    _ => k == 5,
                };
                l.set_visible(on);
                w.set_visible(on);
            }
        }
    };
    shows();
    drop.connect_selected_notify(move |_| shows());
    {
        let w = win.clone();
        ok.connect_clicked(move |_| match field_build(&gather()) {
            Ok(k) => {
                done(thea_build::props::word_of(&k));
                w.close();
            }
            Err(e) => problem.set_text(&format!("Not yet: {e}")),
        });
    }
    win.present();
}

/// When an item shows: tests, all of which must hold, or any one.
pub fn edit_condition(parent: &gtk::Window, names: Rc<Names>, now: &str, done: Rc<dyn Fn(String)>) {
    use thea_build::plain::{FACTS, OPS, Test, VALUES, condition_say, condition_split, condition_text};
    let start = condition_split(now);
    let (tests, any) = start.clone().unwrap_or_default();
    let tests = Rc::new(RefCell::new(tests));
    let any = Rc::new(std::cell::Cell::new(any));
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    top.append(&gtk::Label::new(Some("Show it when")));
    let join = gtk::DropDown::from_strings(&["all of these hold", "any one of these holds"]);
    join.set_selected(u32::from(any.get()));
    top.append(&join);
    body.append(&top);
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 6);
    body.append(&rows);
    let add = thea_icons::tool(
        "list-add-symbolic",
        "Add a test",
        "Add one more test to the condition",
    );
    add.set_halign(gtk::Align::Start);
    body.append(&add);
    let reads = wrapped("");
    let text = wrapped("");
    text.add_css_class("monospace");
    text.add_css_class("dim-label");
    text.set_selectable(true);
    let problem = wrapped("");
    problem.add_css_class("error");
    body.append(&reads);
    body.append(&text);
    body.append(&problem);
    if start.is_none() {
        replaces(&body, now);
    }
    let (win, ok) = finish(parent, "Shown when", &body);
    win.set_default_size(720, -1);

    let update: Rc<dyn Fn()> = {
        let (tests, any, reads, text, problem, ok) = (
            tests.clone(),
            any.clone(),
            reads.clone(),
            text.clone(),
            problem.clone(),
            ok.clone(),
        );
        Rc::new(move || {
            let t = tests.borrow();
            let c = condition_text(&t, any.get());
            reads.set_markup(&format!(
                "<b>Reads:</b> {}",
                gtk::glib::markup_escape_text(&condition_say(&t, any.get()))
            ));
            text.set_text(&c);
            let bad = props::check_condition(&c).err();
            problem.set_visible(bad.is_some());
            problem.set_text(&bad.unwrap_or_default());
            ok.set_sensitive(problem.text().is_empty());
        })
    };

    type Fill = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
    let fill: Fill = Rc::new(RefCell::new(None));
    let make: Rc<dyn Fn()> = {
        let (rows, tests, update, names, fill2) = (
            rows.clone(),
            tests.clone(),
            update.clone(),
            names.clone(),
            fill.clone(),
        );
        Rc::new(move || {
            while let Some(c) = rows.first_child() {
                rows.remove(&c);
            }
            let refill = fill2.borrow().clone();
            let n = tests.borrow().len();
            for i in 0..n {
                let t = tests.borrow()[i].clone();
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                let what = gtk::DropDown::from_strings(&["The member's flag", "A fact", "A value"]);
                what.set_selected(match t {
                    Test::Flag { .. } => 0,
                    Test::Fact { .. } => 1,
                    Test::Compare { .. } => 2,
                });
                row.append(&what);
                let (name, list): (String, Vec<(String, String)>) = match &t {
                    Test::Flag { name, .. } => (name.clone(), names.flags_all()),
                    Test::Fact { name, .. } => (
                        name.clone(),
                        FACTS
                            .iter()
                            .map(|(n, m)| (n.to_string(), m.to_string()))
                            .collect(),
                    ),
                    Test::Compare { name, .. } => (
                        name.clone(),
                        VALUES
                            .iter()
                            .map(|(n, m)| (n.to_string(), m.to_string()))
                            .collect(),
                    ),
                };
                let (pick, entry) = pick_entry_described(list, &name, "No flags on the board yet");
                pick.set_hexpand(true);
                row.append(&pick);
                let set = {
                    let (tests, update) = (tests.clone(), update.clone());
                    move |f: &dyn Fn(&mut Test)| {
                        if let Some(t) = tests.borrow_mut().get_mut(i) {
                            f(t);
                        }
                        update();
                    }
                };
                let set = Rc::new(set);
                {
                    let set = set.clone();
                    entry.connect_changed(move |e| {
                        let v = e.text().to_string();
                        set(&|t: &mut Test| match t {
                            Test::Flag { name, .. }
                            | Test::Fact { name, .. }
                            | Test::Compare { name, .. } => *name = v.clone(),
                        });
                    });
                }
                match t {
                    Test::Flag { on, .. } | Test::Fact { on, .. } => {
                        let words: &[&str] = if matches!(t, Test::Flag { .. }) {
                            &["is set", "is not set"]
                        } else {
                            &["is true", "is not true"]
                        };
                        let is = gtk::DropDown::from_strings(words);
                        is.set_selected(u32::from(!on));
                        let set = set.clone();
                        is.connect_selected_notify(move |d| {
                            let v = d.selected() == 0;
                            set(&|t: &mut Test| {
                                if let Test::Flag { on, .. } | Test::Fact { on, .. } = t {
                                    *on = v;
                                }
                            });
                        });
                        row.append(&is);
                    }
                    Test::Compare { op, value, .. } => {
                        let words: Vec<&str> = OPS.iter().map(|o| o.1).collect();
                        let ops = gtk::DropDown::from_strings(&words);
                        ops.set_selected(op as u32);
                        {
                            let set = set.clone();
                            ops.connect_selected_notify(move |d| {
                                let v = d.selected() as usize;
                                set(&|t: &mut Test| {
                                    if let Test::Compare { op, .. } = t {
                                        *op = v;
                                    }
                                });
                            });
                        }
                        let val = gtk::Entry::new();
                        val.set_text(&value);
                        val.set_width_chars(10);
                        val.set_placeholder_text(Some("such as 10"));
                        {
                            let set = set.clone();
                            val.connect_changed(move |e| {
                                let v = e.text().to_string();
                                set(&|t: &mut Test| {
                                    if let Test::Compare { value, .. } = t {
                                        *value = v.clone();
                                    }
                                });
                            });
                        }
                        row.append(&ops);
                        row.append(&val);
                    }
                }
                {
                    let (tests, refill) = (tests.clone(), refill.clone());
                    what.connect_selected_notify(move |d| {
                        let new = match d.selected() {
                            0 => Test::Flag {
                                name: String::new(),
                                on: true,
                            },
                            1 => Test::Fact {
                                name: String::new(),
                                on: true,
                            },
                            _ => Test::Compare {
                                name: String::new(),
                                op: 4,
                                value: String::new(),
                            },
                        };
                        if let Some(t) = tests.borrow_mut().get_mut(i) {
                            *t = new;
                        }
                        if let Some(r) = &refill {
                            gtk::glib::idle_add_local_once({
                                let r = r.clone();
                                move || r()
                            });
                        }
                    });
                }
                let remove = thea_icons::tool("list-remove-symbolic", "Remove", "Take this test out");
                remove.set_valign(gtk::Align::Center);
                {
                    let (tests, refill) = (tests.clone(), refill.clone());
                    remove.connect_clicked(move |_| {
                        if i < tests.borrow().len() {
                            tests.borrow_mut().remove(i);
                        }
                        if let Some(r) = &refill {
                            r();
                        }
                    });
                }
                row.append(&remove);
                rows.append(&row);
            }
            update();
        })
    };
    *fill.borrow_mut() = Some(make.clone());
    make();
    {
        let (tests, make) = (tests.clone(), make.clone());
        add.connect_clicked(move |_| {
            tests.borrow_mut().push(Test::Fact {
                name: String::new(),
                on: true,
            });
            make();
        });
    }
    {
        let (any, update) = (any.clone(), update.clone());
        join.connect_selected_notify(move |d| {
            any.set(d.selected() == 1);
            update();
        });
    }
    {
        let w = win.clone();
        ok.connect_clicked(move |_| {
            done(condition_text(&tests.borrow(), any.get()));
            w.close();
        });
    }
    win.present();
}

/// Asks for a name, such as a menu's; `done` gets it, not empty.
fn ask_words(
    parent: &gtk::Window,
    title: &str,
    label: &str,
    now: &str,
    note: &str,
    done: Rc<dyn Fn(String)>,
) {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.append(&gtk::Label::new(Some(label)));
    let entry = gtk::Entry::new();
    entry.set_text(now);
    entry.set_hexpand(true);
    entry.set_activates_default(true);
    row.append(&entry);
    body.append(&row);
    if !note.is_empty() {
        let n = wrapped(note);
        n.add_css_class("dim-label");
        body.append(&n);
    }
    let (win, ok) = finish(parent, title, &body);
    win.set_default_size(420, -1);
    {
        let (e2, ok) = (entry.clone(), ok.clone());
        let check = move || ok.set_sensitive(!e2.text().trim().is_empty());
        check();
        entry.connect_changed(move |_| check());
    }
    {
        let (w, entry) = (win.clone(), entry.clone());
        ok.connect_clicked(move |_| {
            let t = entry.text().trim().to_string();
            if !t.is_empty() {
                done(t);
                w.close();
            }
        });
    }
    win.present();
    entry.grab_focus();
}

const KEY_NOTE: &str = "An & before a letter makes it the key for it with Alt, as in &Games.";

/// A row of steps in words with a Steps… button that changes them.
fn steps_row(
    parent: &gtk::Window,
    names: Rc<Names>,
    title: &'static str,
    steps_now: Rc<RefCell<Vec<Action>>>,
    after: Rc<dyn Fn()>,
) -> gtk::Box {
    let shown = wrapped(&steps_words(&Value::Steps(steps_now.borrow().clone())));
    shown.set_hexpand(true);
    let b = thea_icons::tool(
        "thea-steps-symbolic",
        "Steps…",
        "Choose the steps, from lists in plain words",
    );
    b.set_valign(gtk::Align::Start);
    let parent = parent.clone();
    {
        let shown = shown.clone();
        b.connect_clicked(move |_| {
            let (now, shown, after) = (steps_now.clone(), shown.clone(), after.clone());
            let start = now.borrow().clone();
            edit_steps(
                &parent,
                names.clone(),
                title,
                start,
                Rc::new(move |s| {
                    shown.set_text(&steps_words(&Value::Steps(s.clone())));
                    *now.borrow_mut() = s;
                    after();
                }),
            );
        });
    }
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.append(&shown);
    row.append(&b);
    row
}

/// One menu item: its words, its tip and its steps.
fn edit_item(
    parent: &gtk::Window,
    names: Rc<Names>,
    start: Option<(String, String, Vec<Action>)>,
    done: Rc<dyn Fn(String, String, Vec<Action>)>,
) {
    let (text, tip, actions) = start.clone().unwrap_or_default();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    let grid = gtk::Grid::builder().row_spacing(8).column_spacing(10).build();
    let words = gtk::Entry::new();
    words.set_text(&text);
    words.set_hexpand(true);
    let hint = gtk::Entry::new();
    hint.set_text(&tip);
    hint.set_placeholder_text(Some("Shown when the pointer rests on it (if wanted)"));
    let steps_now = Rc::new(RefCell::new(actions));
    let label = |t: &str| {
        let l = gtk::Label::new(Some(t));
        l.set_xalign(0.0);
        l.set_valign(gtk::Align::Start);
        l.set_margin_top(6);
        l
    };
    let (win, ok) = finish(
        parent,
        if start.is_some() {
            "Change the menu item"
        } else {
            "A new menu item"
        },
        &body,
    );
    win.set_default_size(520, -1);
    let check: Rc<dyn Fn()> = {
        let (words, ok) = (words.clone(), ok.clone());
        Rc::new(move || ok.set_sensitive(!words.text().trim().is_empty()))
    };
    let steps = steps_row(
        win.upcast_ref(),
        names,
        "What the item does",
        steps_now.clone(),
        check.clone(),
    );
    grid.attach(&label("Words"), 0, 0, 1, 1);
    grid.attach(&words, 1, 0, 1, 1);
    grid.attach(&label("Tip"), 0, 1, 1, 1);
    grid.attach(&hint, 1, 1, 1, 1);
    grid.attach(&label("What it does"), 0, 2, 1, 1);
    grid.attach(&steps, 1, 2, 1, 1);
    // Put above the buttons finish added.
    body.prepend(&grid);
    let note = wrapped(KEY_NOTE);
    note.add_css_class("dim-label");
    body.insert_child_after(&note, Some(&grid));
    check();
    {
        let c = check.clone();
        words.connect_changed(move |_| c());
    }
    {
        let w = win.clone();
        ok.connect_clicked(move |_| {
            let t = words.text().trim().to_string();
            if !t.is_empty() {
                done(t, hint.text().trim().to_string(), steps_now.borrow().clone());
                w.close();
            }
        });
    }
    win.present();
}

/// The screen's menu bar as an indented list to add to, change and order.
pub fn edit_menus(
    parent: &gtk::Window,
    names: Rc<Names>,
    start: Vec<thea_screen::types::MenuBarEntry>,
    done: Rc<dyn Fn(Vec<thea_screen::types::MenuBarEntry>)>,
) {
    use thea_build::menutree::{self as mt, Chosen, Node, What};
    let tree = Rc::new(RefCell::new(mt::from_bar(&start)));
    let rows_now: Rc<RefCell<Vec<mt::Row>>> = Rc::new(RefCell::new(Vec::new()));
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.append(&wrapped(
        "The menus in the member's menu bar while this screen shows. Choose a menu to add \
         items to it; choose an item to add after it.",
    ));
    let list = gtk::ListBox::new();
    // A click chooses a row; a double-click or Enter changes it.
    list.set_activate_on_single_click(false);
    list.add_css_class("boxed-list");
    let scroll = gtk::ScrolledWindow::builder()
        .child(&list)
        .min_content_height(300)
        .min_content_width(440)
        .vexpand(true)
        .hexpand(true)
        .build();
    let side = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let add_menu = thea_icons::tool("thea-menu-add-symbolic", "Add a menu…", "Add a menu to the bar");
    let add_item = thea_icons::tool(
        "list-add-symbolic",
        "Add an item…",
        "Add an item to the chosen menu, with what it does",
    );
    let add_line = thea_icons::tool(
        "thea-separator-symbolic",
        "Add a line",
        "Add a line between the chosen menu's items",
    );
    let add_sub = thea_icons::tool(
        "thea-submenu-symbolic",
        "Add a submenu…",
        "Add a menu inside the chosen menu",
    );
    let add_group = thea_icons::tool(
        "thea-condition-symbolic",
        "Add “only when”…",
        "A group shown only when a condition holds, with what shows otherwise",
    );
    let change = thea_icons::tool("document-edit-symbolic", "Change…", "Change the chosen entry");
    let remove = thea_icons::tool("list-remove-symbolic", "Remove", "Take the chosen entry out");
    let up = thea_icons::tool("go-up-symbolic", "Move up", "Move the chosen entry up");
    let down = thea_icons::tool("go-down-symbolic", "Move down", "Move the chosen entry down");
    side.set_valign(gtk::Align::Start);
    for b in [&add_menu, &add_item, &add_line, &add_sub, &add_group] {
        side.append(b);
    }
    side.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    for b in [&change, &remove, &up, &down] {
        side.append(b);
    }
    let middle = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    middle.append(&scroll);
    middle.append(&side);
    body.append(&middle);
    let status = wrapped("");
    status.add_css_class("error");
    body.append(&status);
    let (win, ok) = finish(parent, "Menu bar", &body);
    win.set_default_size(720, 480);

    let refill: Rc<dyn Fn(Option<mt::Path>)> = {
        let (list, tree, rows_now) = (list.clone(), tree.clone(), rows_now.clone());
        Rc::new(move |select: Option<mt::Path>| {
            while let Some(c) = list.first_child() {
                list.remove(&c);
            }
            let rows = mt::rows(&tree.borrow());
            if rows.is_empty() {
                let l = wrapped("No menus yet: Add a menu… to start the bar.");
                l.add_css_class("dim-label");
                l.set_margin_start(8);
                l.set_margin_top(8);
                l.set_margin_bottom(8);
                list.append(&l);
                if let Some(r) = list.row_at_index(0) {
                    r.set_selectable(false);
                }
            }
            for r in &rows {
                let l = wrapped(&r.words);
                l.set_margin_start(8 + 22 * r.depth as i32);
                l.set_margin_top(4);
                l.set_margin_bottom(4);
                if matches!(r.chosen, Chosen::Otherwise(_)) || r.words.starts_with("Only when") {
                    l.add_css_class("dim-label");
                }
                if r.depth == 0 && r.words.starts_with("Menu:") {
                    l.add_css_class("heading");
                }
                list.append(&l);
            }
            let at = select.and_then(|p| rows.iter().position(|r| r.chosen == Chosen::Node(p.clone())));
            *rows_now.borrow_mut() = rows;
            if let Some(i) = at
                && let Some(row) = list.row_at_index(i as i32)
            {
                list.select_row(Some(&row));
            }
        })
    };
    refill(None);
    let chosen: Rc<dyn Fn() -> Chosen> = {
        let (list, rows_now) = (list.clone(), rows_now.clone());
        Rc::new(move || {
            list.selected_row()
                .and_then(|r| {
                    rows_now
                        .borrow()
                        .get(r.index() as usize)
                        .map(|x| x.chosen.clone())
                })
                .unwrap_or(Chosen::Nothing)
        })
    };
    let adding: Rc<dyn Fn(Node)> = {
        let (tree, refill, chosen, status) = (tree.clone(), refill.clone(), chosen.clone(), status.clone());
        Rc::new(move |n: Node| {
            let r = mt::add(&mut tree.borrow_mut(), &chosen(), n);
            match r {
                Ok(p) => {
                    status.set_text("");
                    refill(Some(p));
                }
                Err(e) => status.set_text(&e),
            }
        })
    };
    // A check before a dialog opens, so its work isn't lost after.
    let would_take: Rc<dyn Fn(What) -> bool> = {
        let (tree, chosen, status) = (tree.clone(), chosen.clone(), status.clone());
        Rc::new(move |w: What| {
            let mut copy = tree.borrow().clone();
            match mt::add(&mut copy, &chosen(), Node::new(w)) {
                Ok(_) => true,
                Err(e) => {
                    status.set_text(&e);
                    false
                }
            }
        })
    };
    {
        let (win, adding, take) = (win.clone(), adding.clone(), would_take.clone());
        add_menu.connect_clicked(move |_| {
            if !take(What::Menu { title: String::new() }) {
                return;
            }
            let adding = adding.clone();
            ask_words(
                win.upcast_ref(),
                "A new menu",
                "Menu name",
                "",
                KEY_NOTE,
                Rc::new(move |t| adding(Node::new(What::Menu { title: t }))),
            );
        });
    }
    {
        let (win, adding, take, names) = (win.clone(), adding.clone(), would_take.clone(), names.clone());
        add_item.connect_clicked(move |_| {
            if !take(What::Line) {
                return;
            }
            let adding = adding.clone();
            edit_item(
                win.upcast_ref(),
                names.clone(),
                None,
                Rc::new(move |text, tip, actions| adding(Node::new(What::Item { text, tip, actions }))),
            );
        });
    }
    {
        let adding = adding.clone();
        add_line.connect_clicked(move |_| adding(Node::new(What::Line)));
    }
    {
        let (win, adding, take) = (win.clone(), adding.clone(), would_take.clone());
        add_sub.connect_clicked(move |_| {
            if !take(What::Line) {
                return;
            }
            let adding = adding.clone();
            ask_words(
                win.upcast_ref(),
                "A new submenu",
                "Submenu name",
                "",
                KEY_NOTE,
                Rc::new(move |t| adding(Node::new(What::Submenu { title: t }))),
            );
        });
    }
    {
        let (win, adding, names) = (win.clone(), adding.clone(), names.clone());
        add_group.connect_clicked(move |_| {
            let adding = adding.clone();
            edit_condition(
                win.upcast_ref(),
                names.clone(),
                "",
                Rc::new(move |w: String| {
                    // A group needs a condition; empty, it is left out.
                    if !w.trim().is_empty() {
                        adding(Node::new(What::Group { when: w }));
                    }
                }),
            );
        });
    }
    let change_it: Rc<dyn Fn()> = {
        let (win, tree, refill, chosen, status, names) = (
            win.clone(),
            tree.clone(),
            refill.clone(),
            chosen.clone(),
            status.clone(),
            names.clone(),
        );
        Rc::new(move || {
            let Chosen::Node(p) = chosen() else {
                status.set_text("Choose a menu, item or group to change.");
                return;
            };
            let Some(what) = mt::node(&tree.borrow(), &p).map(|n| n.what.clone()) else {
                return;
            };
            let set: Rc<dyn Fn(What)> = {
                let (tree, refill, p) = (tree.clone(), refill.clone(), p.clone());
                Rc::new(move |w: What| {
                    if let Some(n) = mt::node_mut(&mut tree.borrow_mut(), &p) {
                        n.what = w;
                    }
                    refill(Some(p.clone()));
                })
            };
            let parent = win.upcast_ref::<gtk::Window>();
            match what {
                What::Menu { title } => ask_words(
                    parent,
                    "Change the menu",
                    "Menu name",
                    &title,
                    KEY_NOTE,
                    Rc::new(move |t| set(What::Menu { title: t })),
                ),
                What::Submenu { title } => ask_words(
                    parent,
                    "Change the submenu",
                    "Submenu name",
                    &title,
                    KEY_NOTE,
                    Rc::new(move |t| set(What::Submenu { title: t })),
                ),
                What::Item { text, tip, actions } => edit_item(
                    parent,
                    names.clone(),
                    Some((text, tip, actions)),
                    Rc::new(move |text, tip, actions| set(What::Item { text, tip, actions })),
                ),
                What::Group { when } => edit_condition(
                    parent,
                    names.clone(),
                    &when,
                    Rc::new(move |w: String| {
                        if !w.trim().is_empty() {
                            set(What::Group { when: w });
                        }
                    }),
                ),
                What::Line => status.set_text("A line has nothing to change."),
            }
        })
    };
    {
        let c = change_it.clone();
        change.connect_clicked(move |_| c());
    }
    list.connect_row_activated(move |_, _| change_it());
    {
        let (tree, refill, chosen) = (tree.clone(), refill.clone(), chosen.clone());
        remove.connect_clicked(move |_| {
            if let Chosen::Node(p) = chosen() {
                mt::remove(&mut tree.borrow_mut(), &p);
                refill(None);
            }
        });
    }
    for (b, by) in [(&up, -1isize), (&down, 1)] {
        let (tree, refill, chosen) = (tree.clone(), refill.clone(), chosen.clone());
        b.connect_clicked(move |_| {
            if let Chosen::Node(p) = chosen() {
                let to = mt::shift(&mut tree.borrow_mut(), &p, by);
                refill(to.or(Some(p)));
            }
        });
    }
    {
        let status = status.clone();
        list.connect_row_selected(move |_, _| status.set_text(""));
    }
    {
        let w = win.clone();
        ok.connect_clicked(move |_| match mt::to_bar(&tree.borrow()) {
            Ok(bar) => {
                done(bar);
                w.close();
            }
            Err(e) => status.set_text(&e),
        });
    }
    win.present();
}

/// The screen's timers: each after so many seconds, doing its steps.
pub fn edit_timers(
    parent: &gtk::Window,
    names: Rc<Names>,
    start: Vec<thea_screen::types::Timer>,
    done: Rc<dyn Fn(Vec<thea_screen::types::Timer>)>,
) {
    use thea_build::menutree::say_timer;
    use thea_screen::types::Timer;
    let timers = Rc::new(RefCell::new(start));
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.append(&wrapped(
        "Each timer does its steps once, so many seconds after the screen shows. Going to \
         another screen stops them.",
    ));
    let list = gtk::ListBox::new();
    // A click chooses a row; a double-click or Enter changes it.
    list.set_activate_on_single_click(false);
    list.add_css_class("boxed-list");
    let scroll = gtk::ScrolledWindow::builder()
        .child(&list)
        .min_content_height(180)
        .min_content_width(420)
        .vexpand(true)
        .hexpand(true)
        .build();
    let side = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let add = thea_icons::tool(
        "list-add-symbolic",
        "Add a timer…",
        "Add a timer: after a set time, it does its steps",
    );
    add.add_css_class("suggested-action");
    let change = thea_icons::tool("document-edit-symbolic", "Change…", "Change the chosen timer");
    let remove = thea_icons::tool("list-remove-symbolic", "Remove", "Take the chosen timer out");
    side.set_valign(gtk::Align::Start);
    for b in [&add, &change, &remove] {
        side.append(b);
    }
    let middle = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    middle.append(&scroll);
    middle.append(&side);
    body.append(&middle);
    let (win, ok) = finish(parent, "Timers", &body);
    let refill: Rc<dyn Fn()> = {
        let (list, timers) = (list.clone(), timers.clone());
        Rc::new(move || {
            while let Some(c) = list.first_child() {
                list.remove(&c);
            }
            for t in timers.borrow().iter() {
                let l = wrapped(&say_timer(t));
                l.set_margin_start(8);
                l.set_margin_top(6);
                l.set_margin_bottom(6);
                list.append(&l);
            }
            if timers.borrow().is_empty() {
                let l = wrapped("No timers.");
                l.add_css_class("dim-label");
                l.set_margin_start(8);
                l.set_margin_top(6);
                l.set_margin_bottom(6);
                list.append(&l);
                if let Some(r) = list.row_at_index(0) {
                    r.set_selectable(false);
                }
            }
        })
    };
    refill();
    // One timer: its seconds and its steps.
    let one: Rc<dyn Fn(Option<usize>)> = {
        let (win, timers, refill, names) = (win.clone(), timers.clone(), refill.clone(), names.clone());
        Rc::new(move |at: Option<usize>| {
            let t = at.and_then(|i| timers.borrow().get(i).cloned()).unwrap_or(Timer {
                after: 5,
                actions: Vec::new(),
            });
            let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            row.append(&gtk::Label::new(Some("After")));
            let secs = gtk::SpinButton::with_range(0.0, 86_400.0, 1.0);
            secs.set_value(f64::from(t.after));
            row.append(&secs);
            row.append(&gtk::Label::new(Some("seconds (0: at once)")));
            body.append(&row);
            let steps_now = Rc::new(RefCell::new(t.actions.clone()));
            let (w2, ok2) = finish(
                win.upcast_ref(),
                if at.is_some() {
                    "Change the timer"
                } else {
                    "A new timer"
                },
                &body,
            );
            w2.set_default_size(480, -1);
            let check: Rc<dyn Fn()> = {
                let (ok2, s) = (ok2.clone(), steps_now.clone());
                Rc::new(move || ok2.set_sensitive(!s.borrow().is_empty()))
            };
            let steps = steps_row(
                w2.upcast_ref(),
                names.clone(),
                "What the timer does",
                steps_now.clone(),
                check.clone(),
            );
            body.insert_child_after(&steps, Some(&row));
            check();
            let (timers, refill, w3) = (timers.clone(), refill.clone(), w2.clone());
            ok2.connect_clicked(move |_| {
                let t = Timer {
                    after: secs.value() as u32,
                    actions: steps_now.borrow().clone(),
                };
                match at {
                    Some(i) => {
                        if let Some(slot) = timers.borrow_mut().get_mut(i) {
                            *slot = t;
                        }
                    }
                    None => timers.borrow_mut().push(t),
                }
                refill();
                w3.close();
            });
            w2.present();
        })
    };
    let chosen = {
        let (list, timers) = (list.clone(), timers.clone());
        move || {
            list.selected_row()
                .map(|r| r.index() as usize)
                .filter(|i| *i < timers.borrow().len())
        }
    };
    {
        let one = one.clone();
        add.connect_clicked(move |_| one(None));
    }
    {
        let (one, chosen) = (one.clone(), chosen.clone());
        change.connect_clicked(move |_| {
            if let Some(i) = chosen() {
                one(Some(i));
            }
        });
    }
    {
        let (one, chosen) = (one.clone(), chosen.clone());
        list.connect_row_activated(move |_, _| {
            if let Some(i) = chosen() {
                one(Some(i));
            }
        });
    }
    {
        let (timers, refill) = (timers.clone(), refill.clone());
        remove.connect_clicked(move |_| {
            if let Some(i) = chosen() {
                timers.borrow_mut().remove(i);
                refill();
            }
        });
    }
    {
        let w = win.clone();
        ok.connect_clicked(move |_| {
            done(timers.borrow().clone());
            w.close();
        });
    }
    win.present();
}
