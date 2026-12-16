//! The profile fields editor, shown in the Members page's right-hand pane
//! (accounts.md §2a): the fields in order, and a form to add or change one.

use crate::{Shared, ui};
use gtk::prelude::*;
use gtk4 as gtk;
use std::rc::Rc;
use thea_conf::profile_fields as pf;
use thea_store::profile::{Kind, MAX_HELP, MAX_LABEL, ProfileField, ShownTo};

const KIND_WORDS: [&str; 6] = [
    "A line of text",
    "A paragraph",
    "A number",
    "A date",
    "Yes or no",
    "A choice from a list",
];

/// Shows the editor in `pane`, with `editing` in the form (a new field
/// when `None`).
pub fn show(state: &Shared, pane: &gtk::ScrolledWindow, editing: Option<ProfileField>) {
    let Some(fields) = ui::read(state, pf::list) else {
        return;
    };
    let (_, content) = ui::page(
        "Profile fields",
        "What members fill in about themselves in their About you window, besides where they are and a line about them. Each field says who else sees it: every member (shown and searched in Search) or only the admin.",
    );
    let redraw: Rc<dyn Fn(Option<ProfileField>)> = {
        let (state, pane) = (state.clone(), pane.clone());
        Rc::new(move |e| show(&state, &pane, e))
    };

    let rows = ui::section(&content, "The fields, in order");
    if fields.is_empty() {
        let none = gtk::Label::new(Some("None yet."));
        none.add_css_class("dim-label");
        ui::row(&rows, "No fields", "Add one below.", &none);
    }
    let last = fields.len().saturating_sub(1);
    for (i, f) in fields.iter().enumerate() {
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let mk = |icon: &str, text: &str, tip: &str| {
            let b = thea_icons::tool(icon, text, tip);
            buttons.append(&b);
            b
        };
        let up = mk("go-up-symbolic", "Move up", "Earlier in the list");
        up.set_sensitive(i > 0);
        let down = mk("go-down-symbolic", "Move down", "Later in the list");
        down.set_sensitive(i < last);
        let edit = mk("document-edit-symbolic", "Change", "Change it in the form below");
        let remove = mk(
            "edit-delete-symbolic",
            "Remove…",
            "Remove it, and every member's answer. Asks first.",
        );
        for (b, way) in [(&up, true), (&down, false)] {
            let (state, key, redraw) = (state.clone(), f.key.clone(), redraw.clone());
            b.connect_clicked(move |_| {
                if ui::change(&state, |b| pf::shift(b, &key, way)) {
                    redraw(None);
                }
            });
        }
        {
            let (f2, redraw) = (f.clone(), redraw.clone());
            edit.connect_clicked(move |_| redraw(Some(f2.clone())));
        }
        {
            let (state, key, label, redraw) = (state.clone(), f.key.clone(), f.label.clone(), redraw.clone());
            remove.connect_clicked(move |_| {
                let (state2, key, redraw) = (state.clone(), key.clone(), redraw.clone());
                ui::confirm(
                    &state,
                    &format!("Remove the field {label}?"),
                    "Every member's answer to it is deleted too. This cannot be undone.",
                    "Remove",
                    move |yes| {
                        if yes && ui::change(&state2, |b| pf::remove(b, &key)) {
                            redraw(None);
                        }
                    },
                );
            });
        }
        ui::row(
            &rows,
            &format!("{}  ({})", f.label, f.key),
            &pf::summary(f),
            &buttons,
        );
    }

    form(state, &content, editing, redraw);
    pane.set_child(Some(&content));
}

/// Adds a field, or changes the one being edited.
fn form(
    state: &Shared,
    content: &gtk::Box,
    editing: Option<ProfileField>,
    redraw: Rc<dyn Fn(Option<ProfileField>)>,
) {
    let new = editing.is_none();
    let f = editing.unwrap_or(ProfileField {
        key: String::new(),
        label: String::new(),
        kind: Kind::Text,
        choices: Vec::new(),
        help: String::new(),
        shown_to: ShownTo::Members,
    });
    let rows = ui::section(
        content,
        &if new {
            "Add a field".to_string()
        } else {
            format!("Change {}", f.label)
        },
    );
    let key = ui::entry(&f.key, "home_town", 20);
    key.set_sensitive(new);
    ui::row(
        &rows,
        "Key",
        "How screens name it, as user.field.<key>: lower case letters, digits and _. It cannot change later.",
        &key,
    );
    let label = ui::entry(&f.label, "Home town", 30);
    label.set_max_length(MAX_LABEL as i32);
    ui::row(
        &rows,
        "Name",
        "Shown over it, and over each answer in Search: \"Age\" reads better there than \"Your age\".",
        &label,
    );
    if !new {
        // The form is below the list: bring it into view (C23).
        let label = label.clone();
        gtk::glib::idle_add_local_once(move || {
            label.grab_focus();
        });
    }
    let kind = gtk::DropDown::from_strings(&KIND_WORDS);
    kind.set_selected(Kind::ALL.iter().position(|k| *k == f.kind).unwrap_or(0) as u32);
    ui::row(&rows, "Kind", "What it holds.", &kind);
    let choices = ui::entry(&f.choices.join(", "), "Amiga, Atari ST, PC", 40);
    let choice_help = "The answers to choose from, separated by commas.";
    let choice_row = gtk::Box::new(gtk::Orientation::Vertical, 0);
    ui::row(&choice_row, "Choices", choice_help, &choices);
    rows.append(&choice_row);
    let help = ui::entry(&f.help, "a line under the field (optional)", 40);
    help.set_max_length(MAX_HELP as i32);
    ui::row(
        &rows,
        "Help",
        "A line under the field in the member's window.",
        &help,
    );
    let shown = gtk::DropDown::from_strings(&["Every member", "Only the admin"]);
    shown.set_selected(if f.shown_to == ShownTo::Admins { 1 } else { 0 });
    ui::row(
        &rows,
        "Who sees it",
        "Besides the member: every member, who can also find them by it in Search, or only the admin (members holding the admin.users power), whose Search finds it too.",
        &shown,
    );
    let show_choices = {
        let (kind, choice_row) = (kind.clone(), choice_row.clone());
        move || choice_row.set_visible(Kind::ALL.get(kind.selected() as usize) == Some(&Kind::Choice))
    };
    show_choices();
    kind.connect_selected_notify(move |_| show_choices());

    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let go = if new {
        thea_icons::tool("list-add-symbolic", "Add", "Add the field as filled in above")
    } else {
        thea_icons::tool("document-save-symbolic", "Save", "Keep the changes to the field")
    };
    go.add_css_class("suggested-action");
    line.append(&go);
    if !new {
        let cancel = thea_icons::tool("process-stop-symbolic", "Cancel", "Leave the field as it was");
        let redraw = redraw.clone();
        cancel.connect_clicked(move |_| redraw(None));
        line.append(&cancel);
    }
    content.append(&line);
    let state = state.clone();
    go.connect_clicked(move |_| {
        let field = ProfileField {
            key: key.text().trim().to_string(),
            label: label.text().trim().to_string(),
            kind: Kind::ALL
                .get(kind.selected() as usize)
                .copied()
                .unwrap_or(Kind::Text),
            choices: pf::choices_of(&choices.text()),
            help: help.text().trim().to_string(),
            shown_to: if shown.selected() == 1 {
                ShownTo::Admins
            } else {
                ShownTo::Members
            },
        };
        let unfit = if new {
            0
        } else {
            ui::read(&state, |b| pf::unfit(b, &field)).unwrap_or(0)
        };
        let save = {
            let (state, redraw) = (state.clone(), redraw.clone());
            move || {
                let ok = ui::change(&state, |b| {
                    if new {
                        pf::add(b, &field)
                    } else {
                        pf::update(b, &field)
                    }
                });
                if ok {
                    redraw(None);
                }
            }
        };
        if unfit == 0 {
            return save();
        }
        let (answers, them) = if unfit == 1 {
            ("1 member's answer".to_string(), "it")
        } else {
            (format!("{unfit} members' answers"), "them")
        };
        ui::confirm(
            &state,
            &format!("Clear {answers}?"),
            &format!(
                "{answers} to this field would no longer fit it as changed, so the change clears {them}. They can answer again in About you."
            ),
            "Save and clear",
            move |yes| {
                if yes {
                    save();
                }
            },
        );
    });
}
