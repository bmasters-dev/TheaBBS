//! The starter bookmarks, shown in the Members page's right-hand pane
//! (D-118): what each new member's bookmarks sidebar begins with.

use crate::{Shared, ui};
use gtk::prelude::*;
use gtk4 as gtk;
use std::rc::Rc;
use thea_conf::starter_bookmarks as sb;

/// Shows the starter set in `pane`.
pub fn show(state: &Shared, pane: &gtk::ScrolledWindow) {
    let Some(groups) = ui::read(state, sb::list) else {
        return;
    };
    let (_, content) = ui::page(
        "Starter bookmarks",
        "Each new member's bookmarks sidebar begins with a copy of these; members who joined before keep their own. \
         The easy way to make them: arrange your own bookmarks in the terminal, then copy them here.",
    );
    let redraw: Rc<dyn Fn()> = {
        let (state, pane) = (state.clone(), pane.clone());
        Rc::new(move || show(&state, &pane))
    };

    let make = ui::section(&content, "Make them");
    let who = ui::entry("", "a member's username", 20);
    let copy = thea_icons::tool(
        "edit-copy-symbolic",
        "Copy…",
        "Put a copy of this member's bookmarks in place of the starter set. Asks first.",
    );
    {
        let (state, typed, redraw) = (state.clone(), who.clone(), redraw.clone());
        let go = Rc::new(move || {
            let name = typed.text().trim().to_string();
            if name.is_empty() {
                return;
            }
            let (state2, redraw) = (state.clone(), redraw.clone());
            ui::confirm(
                &state,
                &format!("Use {name}'s bookmarks as the starter set?"),
                "The starter set now is replaced. Members already on the board keep theirs.",
                "Copy",
                move |yes| {
                    if yes && ui::change(&state2, |b| sb::copy_from(b, &name)) {
                        redraw();
                    }
                },
            );
        });
        {
            let go = go.clone();
            copy.connect_clicked(move |_| go());
        }
        who.connect_activate(move |_| go());
    }
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    line.append(&who);
    line.append(&copy);
    ui::row(
        &make,
        "Copy a member's bookmarks",
        "Their categories and bookmarks, in their order.",
        &line,
    );
    let name = ui::entry("", "a name", 20);
    {
        let (state, redraw) = (state.clone(), redraw.clone());
        name.connect_activate(move |e| {
            let n = e.text().to_string();
            if !n.trim().is_empty() && ui::change(&state, |b| sb::add_category(b, &n)) {
                redraw();
            }
        });
    }
    ui::row(
        &make,
        "New category",
        "Type its name and press Enter. Bookmarks are moved into it below.",
        &name,
    );
    let total: usize = groups.iter().map(|g| g.marks.len()).sum();
    if total > 0 || !groups.is_empty() {
        let empty = ui::remove_button(
            state,
            "every starter bookmark",
            |_| Ok(Some("New members then begin with no bookmarks.".into())),
            sb::clear,
            {
                let redraw = redraw.clone();
                move || redraw()
            },
        );
        ui::row(
            &make,
            "Start again",
            "Removes every category and bookmark here.",
            &empty,
        );
    }

    if groups.is_empty() {
        let rows = ui::section(&content, "The starter set");
        let none = gtk::Label::new(Some("Empty."));
        none.add_css_class("dim-label");
        ui::row(&rows, "No bookmarks", "New members begin with none.", &none);
    }
    let named: Vec<(Option<i64>, String)> = groups.iter().map(|g| (g.id, g.name.clone())).collect();
    let categories = groups.iter().filter(|g| g.id.is_some()).count();
    let mut place = 0;
    for g in &groups {
        let rows = ui::section(&content, &g.name);
        if let Some(id) = g.id {
            let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let rename = ui::entry(&g.name, "the category's name", 18);
            {
                let state = state.clone();
                let redraw = redraw.clone();
                ui::on_commit(&rename, move |e| {
                    let n = e.text().to_string();
                    if ui::change(&state, |b| sb::rename_category(b, id, &n)) {
                        let r = redraw.clone();
                        gtk::glib::idle_add_local_once(move || r());
                    }
                });
            }
            buttons.append(&rename);
            for (icon, word, up, on) in [
                ("go-up-symbolic", "Move up", true, place > 0),
                ("go-down-symbolic", "Move down", false, place + 1 < categories),
            ] {
                let b = thea_icons::tool(icon, word, "The category's place in the sidebar");
                b.set_sensitive(on);
                let (state, redraw) = (state.clone(), redraw.clone());
                b.connect_clicked(move |_| {
                    if ui::change(&state, |bd| sb::shift_category(bd, id, up)) {
                        redraw();
                    }
                });
                buttons.append(&b);
            }
            let remove = thea_icons::tool(
                "user-trash-symbolic",
                "Remove the category",
                "Its bookmarks go to Unsorted",
            );
            {
                let (state, redraw) = (state.clone(), redraw.clone());
                remove.connect_clicked(move |_| {
                    if ui::change(&state, |b| sb::remove_category(b, id)) {
                        redraw();
                    }
                });
            }
            buttons.append(&remove);
            ui::row(&rows, "The category", "Its name, place and removal.", &buttons);
            place += 1;
        }
        if g.marks.is_empty() {
            let none = gtk::Label::new(Some("Empty."));
            none.add_css_class("dim-label");
            ui::row(&rows, "No bookmarks in it", "", &none);
        }
        let last = g.marks.len().saturating_sub(1);
        for (i, m) in g.marks.iter().enumerate() {
            let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let label = ui::entry(&m.label, "the bookmark's name", 22);
            {
                let (state, redraw, id) = (state.clone(), redraw.clone(), m.id);
                ui::on_commit(&label, move |e| {
                    let n = e.text().to_string();
                    if ui::change(&state, |b| sb::rename(b, id, &n)) {
                        let r = redraw.clone();
                        gtk::glib::idle_add_local_once(move || r());
                    }
                });
            }
            buttons.append(&label);
            for (icon, word, up, on) in [
                ("go-up-symbolic", "Move up", true, i > 0),
                ("go-down-symbolic", "Move down", false, i < last),
            ] {
                let b = thea_icons::tool(icon, word, "Its place in the category");
                b.set_sensitive(on);
                let (state, redraw, id) = (state.clone(), redraw.clone(), m.id);
                b.connect_clicked(move |_| {
                    if ui::change(&state, |bd| sb::shift(bd, id, up)) {
                        redraw();
                    }
                });
                buttons.append(&b);
            }
            let menu = gtk::gio::Menu::new();
            let actions = gtk::gio::SimpleActionGroup::new();
            for (n, (cid, cname)) in named.iter().enumerate() {
                if *cid == g.id {
                    continue;
                }
                let a = gtk::gio::SimpleAction::new(&format!("to{n}"), None);
                let (state, redraw, id, cid) = (state.clone(), redraw.clone(), m.id, *cid);
                a.connect_activate(move |_, _| {
                    if ui::change(&state, |b| sb::move_to(b, id, cid)) {
                        redraw();
                    }
                });
                actions.add_action(&a);
                menu.append(Some(&cname.replace('_', "__")), Some(&format!("mark.to{n}")));
            }
            if g.id.is_some() && !named.iter().any(|(c, _)| c.is_none()) {
                let a = gtk::gio::SimpleAction::new("unsorted", None);
                let (state, redraw, id) = (state.clone(), redraw.clone(), m.id);
                a.connect_activate(move |_, _| {
                    if ui::change(&state, |b| sb::move_to(b, id, None)) {
                        redraw();
                    }
                });
                actions.add_action(&a);
                menu.append(Some("Unsorted"), Some("mark.unsorted"));
            }
            let move_to = thea_icons::menu(
                "thea-move-to-symbolic",
                "Move to",
                "Into another category",
                menu.upcast_ref(),
            );
            move_to.set_sensitive(menu.n_items() > 0);
            move_to.insert_action_group("mark", Some(&actions));
            buttons.append(&move_to);
            let remove = thea_icons::tool("user-trash-symbolic", "Remove", "Take it out of the starter set");
            {
                let (state, redraw, id) = (state.clone(), redraw.clone(), m.id);
                remove.connect_clicked(move |_| {
                    if ui::change(&state, |b| sb::remove(b, id)) {
                        redraw();
                    }
                });
            }
            buttons.append(&remove);
            ui::row(&rows, &m.label, &m.opens, &buttons);
        }
    }
    pane.set_child(Some(&content));
}
