//! Editing and arranging the selection (plan-m10.md 10.6): cut, copy,
//! paste and duplicate; lining up, spreading, sizing, centering and the
//! drawing order. One menu serves the header's **Arrange** button and a
//! right-click on the canvas; the keys reach the same actions. Also the
//! history list beside undo and redo.

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4 as gtk;
use thea_build::arrange::{self, Edge, Stack};
use thea_build::tree::ItemPath;
use thea_screen::types::Screen;

use super::{Shared, Ui, refresh, say, show_selection, sync_item_list};

/// Every action and when it can be used: (name, least items selected).
const NEEDS: [(&str, usize); 11] = [
    ("cut", 1),
    ("copy", 1),
    ("duplicate", 1),
    ("delete", 1),
    ("align", 1),
    ("spread", 3),
    ("size", 2),
    ("center", 1),
    ("stack", 1),
    ("group", 1),
    ("paste", 0),
];

/// Makes the window's actions; gives the menu the Arrange button and the
/// canvas's right-click show.
pub fn install(app: &Shared, ui: &Ui) -> gio::Menu {
    let plain = |name: &str, f: fn(&Shared, &Ui)| {
        let a = gio::SimpleAction::new(name, None);
        let (app, ui2) = (app.clone(), ui.clone());
        a.connect_activate(move |_, _| f(&app, &ui2));
        ui.window.add_action(&a);
    };
    plain("cut", cut);
    plain("copy", |app, ui| {
        copy(app, ui);
    });
    plain("paste", paste);
    plain("duplicate", duplicate);
    plain("delete", super::canvas::delete);
    plain("group", super::tools::ask_condition);
    plain("select-all", |app, ui| {
        {
            let mut a = app.borrow_mut();
            let all = a
                .doc
                .as_ref()
                .map(|d| {
                    (0..d.screen.items.len())
                        .map(ItemPath::top)
                        .filter(|p| !d.untouchable(p))
                        .collect()
                })
                .unwrap_or_default();
            a.selection = all;
            a.boxsel = None;
        }
        sync_item_list(app, ui);
        show_selection(app, ui);
        ui.canvas.queue_draw();
    });
    let with = |name: &str, f: fn(&Shared, &Ui, &str)| {
        let a = gio::SimpleAction::new(name, Some(glib::VariantTy::STRING));
        let (app, ui2) = (app.clone(), ui.clone());
        a.connect_activate(move |_, v| {
            if let Some(s) = v.and_then(|v| v.get::<String>()) {
                f(&app, &ui2, &s);
            }
        });
        ui.window.add_action(&a);
    };
    with("align", |app, ui, how| {
        let Some(edge) = Edge::ALL.into_iter().find(|e| edge_key(*e) == how) else {
            return;
        };
        let one = app.borrow().selection.len() == 1;
        let what = if one {
            format!("Line up with the canvas: {}", edge.words().to_lowercase())
        } else {
            format!("Line up {}", edge.words().to_lowercase())
        };
        run(app, ui, &what, move |s, sel| {
            let to = arrange::reference(s, sel)?;
            arrange::align(s, sel, edge, to);
            None
        });
    });
    with("spread", |app, ui, how| {
        let across = how == "across";
        let what = if across {
            "Spread evenly across"
        } else {
            "Spread evenly down"
        };
        run(app, ui, what, move |s, sel| {
            arrange::spread(s, sel, across);
            None
        });
    });
    with("size", |app, ui, how| {
        let (w, h, what) = match how {
            "width" => (true, false, "Same width"),
            "height" => (false, true, "Same height"),
            _ => (true, true, "Same size"),
        };
        // The one picked first sets the size.
        let first = app.borrow().selection.first().cloned();
        run(app, ui, what, move |s, sel| {
            let mut sel = sel.to_vec();
            if let Some(i) = first.as_ref().and_then(|f| sel.iter().position(|p| p == f)) {
                let f = sel.remove(i);
                sel.insert(0, f);
            }
            arrange::same_size(s, &sel, w, h);
            None
        });
    });
    with("center", |app, ui, how| {
        let (x, y, what) = match how {
            "across" => (true, false, "Center across the canvas"),
            "down" => (false, true, "Center down the canvas"),
            _ => (true, true, "Center on the canvas"),
        };
        run(app, ui, what, move |s, sel| {
            arrange::center(s, sel, x, y);
            None
        });
    });
    with("stack", |app, ui, how| {
        let Some(stack) = [Stack::Forward, Stack::Backward, Stack::Front, Stack::Back]
            .into_iter()
            .find(|s| stack_key(*s) == how)
        else {
            return;
        };
        run(app, ui, stack.words(), move |s, sel| {
            Some(arrange::restack(s, sel, stack))
        });
    });
    // How the Items list runs: a check item.
    let newest = app.borrow().newest_first;
    let order_list = gio::SimpleAction::new_stateful("newest-first", None, &newest.to_variant());
    {
        let (app, ui2) = (app.clone(), ui.clone());
        order_list.connect_activate(move |a, _| {
            let now = !a.state().and_then(|v| v.get::<bool>()).unwrap_or(false);
            a.set_state(&now.to_variant());
            app.borrow_mut().newest_first = now;
            super::refresh(&app, &ui2);
        });
    }
    ui.window.add_action(&order_list);
    menu()
}

fn edge_key(e: Edge) -> &'static str {
    match e {
        Edge::Left => "left",
        Edge::Center => "center",
        Edge::Right => "right",
        Edge::Top => "top",
        Edge::Middle => "middle",
        Edge::Bottom => "bottom",
    }
}

fn stack_key(s: Stack) -> &'static str {
    match s {
        Stack::Forward => "forward",
        Stack::Backward => "backward",
        Stack::Front => "front",
        Stack::Back => "back",
    }
}

fn entry(menu: &gio::Menu, label: &str, action: &str, accel: Option<&str>) {
    let item = gio::MenuItem::new(Some(label), Some(action));
    if let Some(k) = accel {
        item.set_attribute_value("accel", Some(&k.to_variant()));
    }
    menu.append_item(&item);
}

fn menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let edit = gio::Menu::new();
    entry(&edit, "Cut", "win.cut", Some("<Control>x"));
    entry(&edit, "Copy", "win.copy", Some("<Control>c"));
    entry(&edit, "Paste", "win.paste", Some("<Control>v"));
    entry(&edit, "Duplicate", "win.duplicate", Some("<Control>d"));
    entry(&edit, "Delete", "win.delete", Some("Delete"));
    entry(&edit, "Select all", "win.select-all", Some("<Control>a"));
    menu.append_section(None, &edit);

    let place = gio::Menu::new();
    let line = gio::Menu::new();
    for e in Edge::ALL {
        entry(&line, e.words(), &format!("win.align::{}", edge_key(e)), None);
    }
    place.append_submenu(Some("Line up"), &line);
    let spread = gio::Menu::new();
    entry(&spread, "Across", "win.spread::across", None);
    entry(&spread, "Down", "win.spread::down", None);
    place.append_submenu(Some("Spread evenly"), &spread);
    let size = gio::Menu::new();
    entry(&size, "Same width", "win.size::width", None);
    entry(&size, "Same height", "win.size::height", None);
    entry(&size, "Same width and height", "win.size::both", None);
    place.append_submenu(Some("Same size as the first"), &size);
    let center = gio::Menu::new();
    entry(&center, "Across", "win.center::across", None);
    entry(&center, "Down", "win.center::down", None);
    entry(&center, "Both ways", "win.center::both", None);
    place.append_submenu(Some("Center on the canvas"), &center);
    menu.append_section(None, &place);

    let order = gio::Menu::new();
    for (s, k) in [
        (Stack::Front, "<Control><Shift>bracketright"),
        (Stack::Forward, "<Control>bracketright"),
        (Stack::Backward, "<Control>bracketleft"),
        (Stack::Back, "<Control><Shift>bracketleft"),
    ] {
        entry(
            &order,
            s.words(),
            &format!("win.stack::{}", stack_key(s)),
            Some(k),
        );
    }
    menu.append_section(None, &order);
    let group = gio::Menu::new();
    entry(&group, "Put in a condition…", "win.group", Some("<Control>g"));
    menu.append_section(None, &group);
    let tab = gio::Menu::new();
    tab.append(Some("Set the Tab order"), Some("win.tab-order"));
    tab.append(Some("Clear the Tab order"), Some("win.tab-clear"));
    menu.append_section(None, &tab);
    let list = gio::Menu::new();
    list.append(Some("List what's on top first"), Some("win.newest-first"));
    menu.append_section(None, &list);
    menu
}

/// Turns actions on and off for what is selected now.
pub fn update(app: &Shared, ui: &Ui) {
    let (n, open, clip) = {
        let a = app.borrow();
        (
            arrange::top_level(&a.selection).len(),
            a.doc.is_some(),
            a.clip.is_some(),
        )
    };
    for (name, least) in NEEDS {
        let on = open && if name == "paste" { clip } else { n >= least };
        if let Some(a) = ui
            .window
            .lookup_action(name)
            .and_then(|a| a.downcast::<gio::SimpleAction>().ok())
        {
            a.set_enabled(on);
        }
    }
}

/// Changes the screen with `f` (given the selection), as one undo step;
/// `f` may give the selection's new places.
fn run(app: &Shared, ui: &Ui, what: &str, f: impl FnOnce(&mut Screen, &[ItemPath]) -> Option<Vec<ItemPath>>) {
    let changed = {
        let mut a = app.borrow_mut();
        let sel = arrange::top_level(&a.selection);
        let Some(doc) = a.doc.as_mut() else { return };
        let mut moved = None;
        let changed = doc.change(what, |s| moved = f(s, &sel));
        if let Some(m) = moved {
            a.selection = m;
        }
        if changed {
            a.generation += 1;
        }
        changed
    };
    refresh(app, ui);
    say(
        ui,
        Ok(if changed {
            format!("{what}. Ctrl+Z takes it back.")
        } else {
            format!("{what}: already so.")
        }),
    );
}

/// Copies the selection to the builder's clipboard (with its files, for
/// another screen) and, as text, to the desktop's. Says whether it did.
fn copy(app: &Shared, ui: &Ui) -> bool {
    let clip = {
        let a = app.borrow();
        let Some(doc) = &a.doc else { return false };
        if a.selection.is_empty() {
            return false;
        }
        arrange::copy(&doc.screen, &doc.assets, &a.selection, &doc.name)
    };
    ui.window.clipboard().set_text(&clip.text());
    let n = clip.items.len();
    {
        let mut a = app.borrow_mut();
        a.clip = Some(clip);
        a.pastes = 0;
    }
    update(app, ui);
    say(
        ui,
        Ok(format!(
            "Copied {}. Ctrl+V pastes, on this screen or another.",
            if n == 1 {
                "1 item".into()
            } else {
                format!("{n} items")
            }
        )),
    );
    true
}

fn cut(app: &Shared, ui: &Ui) {
    if copy(app, ui) {
        super::canvas::delete(app, ui);
        say(
            ui,
            Ok("Cut. Ctrl+V puts it back, here or on another screen.".into()),
        );
    }
}

fn grid(app: &Shared) -> i32 {
    grid_of(&app.borrow())
}

fn paste(app: &Shared, ui: &Ui) {
    let (clip, offset) = {
        let mut a = app.borrow_mut();
        let Some(clip) = a.clip.clone() else { return };
        let here = a.doc.as_ref().is_some_and(|d| d.name == clip.from);
        // Pasting where it came from steps aside, further each time.
        let offset = if here {
            a.pastes += 1;
            a.pastes * grid_of(&a)
        } else {
            0
        };
        (clip, offset)
    };
    put(app, ui, &clip, (offset, offset), "Paste");
}

fn grid_of(a: &super::App) -> i32 {
    a.doc.as_ref().map_or(10, |d| d.extras.grid.size.max(10) as i32)
}

fn duplicate(app: &Shared, ui: &Ui) {
    let clip = {
        let a = app.borrow();
        let Some(doc) = &a.doc else { return };
        arrange::copy(&doc.screen, &doc.assets, &a.selection, &doc.name)
    };
    let g = grid(app);
    put(app, ui, &clip, (g, g), "Duplicate");
}

fn put(app: &Shared, ui: &Ui, clip: &arrange::Clip, offset: (i32, i32), what: &str) {
    if clip.items.is_empty() {
        return;
    }
    {
        let mut a = app.borrow_mut();
        let Some(doc) = a.doc.as_mut() else { return };
        let mut at = Vec::new();
        doc.change_files(what, |s, assets| at = arrange::paste(s, assets, clip, offset));
        a.selection = at;
        a.boxsel = None;
        a.generation += 1;
    }
    refresh(app, ui);
    say(
        ui,
        Ok(format!("{what}: the new copy is selected. Ctrl+Z takes it back.")),
    );
}

/// The header's Arrange button.
pub fn arrange_button(b: &gtk::MenuButton, menu: &gio::Menu) {
    b.set_icon_name("thea-arrange-symbolic");
    b.set_menu_model(Some(menu));
    thea_icons::name_it(
        b,
        "Arrange",
        "Cut, copy and paste; line up, spread, size and order the selected items (or right-click them)",
    );
}

/// A right-click on the canvas selects what's under it and shows the menu.
pub fn context_menu(app: &Shared, ui: &Ui, menu: &gio::Menu) {
    let click = gtk::GestureClick::builder().button(gdk::BUTTON_SECONDARY).build();
    let (app, ui2, menu) = (app.clone(), ui.clone(), menu.clone());
    click.connect_pressed(move |_, _, x, y| {
        let ui = &ui2;
        {
            let mut a = app.borrow_mut();
            if a.doc.is_none() {
                return;
            }
            let at = super::canvas::to_canvas(&a, ui, x, y);
            let picked = a.doc.as_ref().and_then(|d| {
                thea_build::geom::pick(&d.screen, &a.samples, at, false, &|p| d.untouchable(p))
            });
            match picked {
                Some(p) if !a.selection.contains(&p) => a.selection = vec![p],
                Some(_) => {}
                None => a.selection.clear(),
            }
            a.boxsel = None;
        }
        sync_item_list(&app, ui);
        show_selection(&app, ui);
        ui.canvas.queue_draw();
        let pop = gtk::PopoverMenu::from_model(Some(&menu));
        pop.set_parent(&ui.canvas);
        pop.set_has_arrow(false);
        pop.set_halign(gtk::Align::Start);
        pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        let canvas = ui.canvas.clone();
        pop.connect_closed(move |p| {
            let (p, canvas) = (p.clone(), canvas.clone());
            glib::idle_add_local_once(move || {
                p.unparent();
                canvas.grab_focus();
            });
        });
        pop.popup();
    });
    ui.canvas.add_controller(click);
}

/// The button beside undo and redo listing every step, to go back to any.
pub fn history_button(app: &Shared, ui: &Ui, button: &gtk::MenuButton) {
    let list = gtk::ListBox::new();
    list.add_css_class("navigation-sidebar");
    // Ellipsized rows want almost no width of their own.
    list.set_width_request(300);
    let scroll = gtk::ScrolledWindow::builder()
        .child(&list)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .min_content_width(280)
        .max_content_height(420)
        .propagate_natural_height(true)
        .build();
    let pop = gtk::Popover::new();
    pop.set_child(Some(&scroll));
    button.set_icon_name("document-open-recent-symbolic");
    button.set_popover(Some(&pop));
    thea_icons::name_it(
        button,
        "History",
        "Every change since the screen was opened; click one to go back to it",
    );
    {
        let (app, list) = (app.clone(), list.clone());
        pop.connect_show(move |_| {
            let now = fill_history(&app, &list);
            // Opened at "← now", not at the oldest step.
            let list = list.clone();
            glib::idle_add_local_once(move || {
                if let Some(r) = list.row_at_index(now) {
                    r.grab_focus();
                }
            });
        });
    }
    {
        let (app, ui, pop) = (app.clone(), ui.clone(), pop.clone());
        list.connect_row_activated(move |_, row| {
            let name = row.widget_name().to_string();
            pop.popdown();
            jump(&app, &ui, &name);
        });
    }
}

/// Lists the steps; gives the row that is now.
fn fill_history(app: &Shared, list: &gtk::ListBox) -> i32 {
    while let Some(c) = list.first_child() {
        list.remove(&c);
    }
    let a = app.borrow();
    let Some(doc) = &a.doc else { return 0 };
    let past = doc.history();
    let row = |text: &str, name: String, now: bool, later: bool| {
        let l = gtk::Label::new(Some(text));
        l.set_xalign(0.0);
        l.set_ellipsize(gtk::pango::EllipsizeMode::End);
        if now {
            l.set_markup(&format!("<b>{}</b>  ← now", glib::markup_escape_text(text)));
        }
        if later {
            l.add_css_class("dim-label");
        }
        let r = gtk::ListBoxRow::new();
        r.set_child(Some(&l));
        r.set_widget_name(&name);
        list.append(&r);
    };
    row("As it was opened", "keep:0".into(), past.is_empty(), false);
    for (i, what) in past.iter().enumerate() {
        row(what, format!("keep:{}", i + 1), i + 1 == past.len(), false);
    }
    for (i, what) in doc.future().iter().enumerate() {
        row(what, format!("forward:{}", i + 1), false, true);
    }
    i32::try_from(past.len()).unwrap_or(0)
}

fn jump(app: &Shared, ui: &Ui, to: &str) {
    let Some((how, n)) = to.split_once(':') else {
        return;
    };
    let Ok(n) = n.parse::<usize>() else { return };
    let moved = {
        let mut a = app.borrow_mut();
        let Some(doc) = a.doc.as_mut() else { return };
        let before = doc.screen.clone();
        let moved = if how == "keep" {
            doc.back_to(n)
        } else {
            doc.forward(n)
        };
        a.generation += 1;
        // The selection follows its items (see undo).
        if let Some(now) = a.doc.as_ref().map(|d| d.screen.clone()) {
            a.selection = thea_build::tree::follow_selection(&before, &now, &a.selection);
        }
        moved
    };
    refresh(app, ui);
    if moved > 0 {
        say(
            ui,
            Ok(format!(
                "{} {moved} step{}. The history list goes either way.",
                if how == "keep" {
                    "Went back"
                } else {
                    "Went forward"
                },
                if moved == 1 { "" } else { "s" }
            )),
        );
    }
}
