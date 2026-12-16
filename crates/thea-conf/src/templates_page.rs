//! The Templates and flags page, in three views: templates (what each
//! gives), flag definitions, and the whole board's permissions and admin
//! powers.

use crate::{Shared, ui};
use gtk::prelude::*;
use gtk4 as gtk;
use std::cell::RefCell;
use std::rc::Rc;
use thea_conf::templates as tp;
use thea_store::templates::{FlagDefinition, PERIODS, RATIOS, RESOURCES};

pub fn build(state: &Shared) -> gtk::Widget {
    let views = gtk::Stack::new();
    views.set_vexpand(true);
    views.add_titled(&templates_view(state), Some("templates"), "Templates");
    views.add_titled(&flags_view(state), Some("flags"), "Flags");
    views.add_titled(&permissions_view(state), Some("permissions"), "Permissions");
    let switcher = gtk::StackSwitcher::new();
    switcher.set_stack(Some(&views));
    switcher.set_halign(gtk::Align::Center);
    switcher.set_margin_top(8);
    switcher.set_margin_bottom(8);
    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page.append(&switcher);
    page.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    page.append(&views);
    page.upcast()
}

/// Refreshes the list, keeping a template selected; whether it still is.
type Refill = Rc<dyn Fn(Option<i64>) -> bool>;

fn templates_view(state: &Shared) -> gtk::Widget {
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::Single);
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&list)
        .build();

    let name = ui::entry("", "new template's name", 18);
    let about = ui::entry("", "what it is for (optional)", 18);
    let make = thea_icons::tool(
        "list-add-symbolic",
        "Make the template",
        "A new template with this name (Enter in the second box does it too)",
    );
    let new = gtk::Box::new(gtk::Orientation::Vertical, 6);
    new.append(&name);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    about.set_hexpand(true);
    line.append(&about);
    line.append(&make);
    new.append(&line);
    new.set_margin_start(12);
    new.set_margin_end(12);
    new.set_margin_top(10);
    new.set_margin_bottom(12);

    let left = gtk::Box::new(gtk::Orientation::Vertical, 0);
    left.set_width_request(250);
    // The form's boxes stretch to its width, not the list into the pane.
    left.set_hexpand(false);
    left.append(&scroll);
    left.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    left.append(&new);

    let detail = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .hexpand(true)
        .build();
    detail.set_child(Some(&ui::placeholder(
        "Templates",
        "A template is what an account gets: flags, allowances and starting credits. Choose one on the left. Changes reach every member on it.",
    )));

    let body = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    body.append(&left);
    body.append(&gtk::Separator::new(gtk::Orientation::Vertical));
    body.append(&detail);

    let ids: Rc<RefCell<Vec<i64>>> = Rc::default();
    let refill: Refill = {
        let (state, list, ids) = (state.clone(), list.clone(), ids.clone());
        Rc::new(move |keep| fill_templates(&state, &list, &ids, keep))
    };
    refill(None);
    {
        let (state, ids, detail, refill) = (state.clone(), ids.clone(), detail.clone(), refill.clone());
        list.connect_row_selected(move |_, row| {
            let Some(id) = row
                .and_then(|r| usize::try_from(r.index()).ok())
                .and_then(|i| ids.borrow().get(i).copied())
            else {
                return;
            };
            show_template(&state, &detail, id, &refill);
        });
    }
    {
        let state = state.clone();
        let (name, typed) = (name.clone(), about.clone());
        let made = move || {
            let r = state
                .borrow()
                .board
                .as_ref()
                .map(|b| tp::create(b, &name.text(), &typed.text()));
            match r {
                Some(Ok((id, said))) => {
                    state.borrow().say(Ok(said));
                    name.set_text("");
                    typed.set_text("");
                    let refill = refill.clone();
                    gtk::glib::idle_add_local_once(move || {
                        refill(Some(id));
                    });
                }
                Some(Err(e)) => state.borrow().say(Err(e)),
                None => {}
            }
        };
        let made = Rc::new(made);
        {
            let made = made.clone();
            make.connect_clicked(move |_| made());
        }
        about.connect_activate(move |_| made());
    }
    body.upcast()
}

fn fill_templates(
    state: &Shared,
    list: &gtk::ListBox,
    ids: &Rc<RefCell<Vec<i64>>>,
    keep: Option<i64>,
) -> bool {
    while let Some(c) = list.first_child() {
        list.remove(&c);
    }
    ids.borrow_mut().clear();
    for t in ui::read(state, tp::list).unwrap_or_default() {
        let row = gtk::Box::new(gtk::Orientation::Vertical, 2);
        row.set_margin_start(12);
        row.set_margin_end(12);
        row.set_margin_top(8);
        row.set_margin_bottom(8);
        let name = gtk::Label::new(Some(&t.name));
        name.set_xalign(0.0);
        row.append(&name);
        if !t.description.is_empty() {
            let small = gtk::Label::new(Some(&t.description));
            small.set_xalign(0.0);
            small.set_ellipsize(gtk::pango::EllipsizeMode::End);
            small.add_css_class("dim-label");
            small.add_css_class("caption");
            row.append(&small);
        }
        list.append(&row);
        ids.borrow_mut().push(t.id);
    }
    let at = keep.and_then(|k| ids.borrow().iter().position(|&i| i == k));
    let row = at
        .and_then(|i| i32::try_from(i).ok())
        .and_then(|i| list.row_at_index(i));
    list.select_row(row.as_ref());
    if let Some(r) = &row {
        r.grab_focus();
    }
    row.is_some()
}

/// A resource's name on the page.
fn resource_name(r: &str) -> &'static str {
    match r {
        "minutes" => "Minutes online",
        "download_bytes" => "Download size",
        "download_files" => "Files downloaded",
        "stream_bytes" => "Streamed size",
        "music_bytes" => "Music streamed",
        "view_files" => "Files viewed",
        "ratio_bytes" => "Download ratio by size",
        "ratio_files" => "Download ratio by files",
        "ratio_free_bytes" => "Free start by size",
        "ratio_free_files" => "Free start by files",
        _ => "",
    }
}

fn ratio_help(r: &str) -> &'static str {
    match r {
        "ratio_bytes" => "Such as 3:1: three bytes down for each byte of their approved uploads.",
        "ratio_files" => "Such as 5:1: five files down for each of their approved uploads.",
        "ratio_free_bytes" => "What they may download before the ratio counts, such as 20 MB.",
        "ratio_free_files" => "Files they may download before the ratio counts.",
        _ => "",
    }
}

fn show_template(state: &Shared, pane: &gtk::ScrolledWindow, id: i64, refill: &Refill) {
    let Some(t) = ui::read(state, |b| tp::template(b, id)) else {
        return;
    };
    let (_, content) = ui::page(&t.name, &t.description);

    let gives = ui::section(&content, "Gives");
    let flags = ui::saving_entry(
        state,
        &t.flags.join(", "),
        "no flags",
        28,
        move |b, text| tp::set_flags(b, id, text),
        move |b| tp::template(b, id).ok().map(|t| t.flags.join(", ")),
    );
    ui::row(
        &gives,
        "Flags",
        "Comma separated. Members on this template hold them; conditions test them.",
        &flags,
    );
    let balance = ui::saving_entry(
        state,
        &t.start_balance.to_string(),
        "0",
        8,
        move |b, text| {
            let n: i64 = text
                .trim()
                .parse()
                .ok()
                .filter(|n| *n >= 0)
                .ok_or_else(|| format!("{:?} is not a whole number of credits", text.trim()))?;
            tp::set_balance(b, id, n)
        },
        move |b| tp::template(b, id).ok().map(|t| t.start_balance.to_string()),
    );
    ui::row(
        &gives,
        "Starting credits",
        "What a new account on this template starts with, once.",
        &balance,
    );
    let screens = ui::saving_switch(
        state,
        t.screen_applicable,
        move |b, on| tp::set_screens(b, id, on),
        None,
    );
    ui::row(
        &gives,
        "Screens may apply it",
        "Lets a screen's ApplyTemplate action put a member on it, as when they buy VIP with credits.",
        &screens,
    );

    let limits = ui::section(&content, "Allowances");
    let help = gtk::Label::new(Some(
        "Type amounts such as 30 min, 2 h, 5 MB, 1.5 GB or 20; leave a box empty for no limit. Enter, or leaving the box, saves it.",
    ));
    help.set_wrap(true);
    help.set_xalign(0.0);
    help.add_css_class("dim-label");
    help.add_css_class("caption");
    help.set_margin_start(14);
    help.set_margin_end(14);
    help.set_margin_top(10);
    limits.append(&help);
    let grid = gtk::Grid::new();
    grid.set_column_spacing(8);
    grid.set_row_spacing(6);
    grid.set_margin_start(14);
    grid.set_margin_end(14);
    grid.set_margin_top(10);
    grid.set_margin_bottom(12);
    for (col, p) in PERIODS.iter().enumerate() {
        let l = gtk::Label::new(Some(&if *p == "ever" {
            "ever".to_string()
        } else {
            format!("per {p}")
        }));
        l.add_css_class("dim-label");
        grid.attach(&l, col as i32 + 1, 0, 1, 1);
    }
    for (row, r) in RESOURCES.iter().enumerate() {
        let l = gtk::Label::new(Some(resource_name(r)));
        l.set_xalign(0.0);
        l.set_hexpand(true);
        grid.attach(&l, 0, row as i32 + 1, 1, 1);
        for (col, p) in PERIODS.iter().enumerate() {
            let e = ui::saving_entry(
                state,
                &tp::allowance_text(&t, r, p),
                "no limit",
                8,
                move |b, text| tp::set_allowance(b, id, r, p, text),
                move |b| tp::template(b, id).ok().map(|t| tp::allowance_text(&t, r, p)),
            );
            e.set_tooltip_text(Some(&format!(
                "{} {}",
                resource_name(r),
                if *p == "ever" {
                    "ever".into()
                } else {
                    format!("per {p}")
                }
            )));
            grid.attach(&e, col as i32 + 1, row as i32 + 1, 1, 1);
        }
    }
    limits.append(&grid);

    let ratios = ui::section(&content, "Ratios");
    for r in RATIOS {
        let e = ui::saving_entry(
            state,
            &tp::allowance_text(&t, r, "ever"),
            "none",
            10,
            move |b, text| tp::set_allowance(b, id, r, "ever", text),
            move |b| {
                tp::template(b, id)
                    .ok()
                    .map(|t| tp::allowance_text(&t, r, "ever"))
            },
        );
        ui::row(&ratios, resource_name(r), ratio_help(r), &e);
    }
    let gone = ui::section(&content, "Remove");
    let remove = {
        let (refill, pane) = (refill.clone(), pane.clone());
        ui::remove_button(
            state,
            &format!("the template {}", t.name),
            move |b| tp::template_question(b, id),
            move |b| tp::remove_template(b, id),
            move || {
                let (refill, pane) = (refill.clone(), pane.clone());
                gtk::glib::idle_add_local_once(move || {
                    refill(None);
                    pane.set_child(Some(&ui::placeholder("Templates", "Choose one on the left.")));
                });
            },
        )
    };
    ui::row(
        &gone,
        "Remove the template",
        "Asks first. Members on it keep their own flags and allowances. The templates for joining, approval and guests stay.",
        &remove,
    );
    pane.set_child(Some(&content));
}

fn flags_view(state: &Shared) -> gtk::Widget {
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    fill_flags(state, &holder);
    holder.upcast()
}

/// (Re)builds the Flags view in `holder`.
fn fill_flags(state: &Shared, holder: &gtk::Box) {
    while let Some(c) = holder.first_child() {
        holder.remove(&c);
    }
    let (scroll, content) = ui::page(
        "Flags",
        "Flags are words members hold, which conditions test (flag.vip, or \"vip\" in user.flags). A flag works without a definition; defining one describes it, gives it to everyone, or lets screens set it.",
    );
    scroll.set_vexpand(true);
    holder.append(&scroll);

    let name = ui::entry("", "name, such as vip", 16);
    let about = ui::entry("", "what it means", 28);
    let everyone = gtk::CheckButton::with_label("everyone has it");
    let settable = gtk::CheckButton::with_label("screens may set it");

    let defined = ui::section(&content, "Defined flags");
    let defs = ui::read(state, tp::definitions).unwrap_or_default();
    if defs.is_empty() {
        ui::row(&defined, "None yet", "", &gtk::Label::new(None));
    }
    for d in defs {
        let mut notes = Vec::new();
        if d.granted_to_all {
            notes.push("everyone has it");
        }
        if d.screen_settable {
            notes.push("screens may set it");
        }
        let help = match (d.description.is_empty(), notes.is_empty()) {
            (_, true) => d.description.clone(),
            (true, false) => notes.join(" · "),
            (false, false) => format!("{} · {}", d.description, notes.join(" · ")),
        };
        let shown = d.name.clone();
        let edit = thea_icons::tool("document-edit-symbolic", "Change…", "Change it in the form below");
        {
            let (name, about, everyone, settable) =
                (name.clone(), about.clone(), everyone.clone(), settable.clone());
            edit.connect_clicked(move |_| {
                name.set_text(&d.name);
                about.set_text(&d.description);
                everyone.set_active(d.granted_to_all);
                settable.set_active(d.screen_settable);
                about.grab_focus();
            });
        }
        let remove = {
            let (state, holder, gone) = (state.clone(), holder.clone(), shown.clone());
            ui::remove_button(
                &state.clone(),
                &format!("the flag {shown}"),
                move |b| tp::flag_question(b, &gone),
                {
                    let gone = shown.clone();
                    move |b| tp::remove_flag(b, &gone)
                },
                move || {
                    let (state, holder) = (state.clone(), holder.clone());
                    gtk::glib::idle_add_local_once(move || fill_flags(&state, &holder));
                },
            )
        };
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        buttons.append(&edit);
        buttons.append(&remove);
        ui::row(&defined, &shown, &help, &buttons);
    }

    let form = ui::section(&content, "Define a flag, or change one");
    ui::row(
        &form,
        "Name",
        "Letters, digits and _, starting with a letter.",
        &name,
    );
    ui::row(&form, "What it means", "", &about);
    let define = thea_icons::tool(
        "document-save-symbolic",
        "Define",
        "Define the flag, or keep the changes to it",
    );
    let checks = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    checks.append(&everyone);
    checks.append(&settable);
    checks.append(&define);
    ui::row(
        &form,
        "Who has it",
        "Screens may set only flags marked so. The admin flag can never be everyone's or set by screens.",
        &checks,
    );
    {
        let (state, holder) = (state.clone(), holder.clone());
        define.connect_clicked(move |_| {
            let d = FlagDefinition {
                name: name.text().to_string(),
                description: about.text().trim().to_string(),
                granted_to_all: everyone.is_active(),
                screen_settable: settable.is_active(),
            };
            if ui::change(&state, |b| tp::define(b, &d)) {
                let (state, holder) = (state.clone(), holder.clone());
                gtk::glib::idle_add_local_once(move || fill_flags(&state, &holder));
            }
        });
    }
}

fn permissions_view(state: &Shared) -> gtk::Widget {
    let (scroll, content) = ui::page(
        "Permissions",
        "Who may do what on the whole board, each a condition such as admin, \"vip\" in user.flags, or user.visits >= 10. Leave a box empty for the default. Forums and libraries can set their own on the Areas page.",
    );
    scroll.set_vexpand(true);
    let all = ui::read(state, tp::permissions).unwrap_or_default();
    let powers = ui::section(&content, "Admin powers");
    let areas = ui::section(&content, "Files and forums");
    for p in all {
        let rows = if p.name.starts_with("admin.") {
            &powers
        } else {
            &areas
        };
        let text = if p.default { "" } else { p.expression.as_str() };
        let default = thea_store::permissions::default_expression(p.name);
        let name = p.name;
        let e = ui::saving_entry(
            state,
            text,
            &format!("default: {default}"),
            26,
            move |b, text| tp::set_permission(b, name, text),
            move |b| {
                tp::permissions(b)
                    .ok()?
                    .into_iter()
                    .find(|q| q.name == name)
                    .map(|q| if q.default { String::new() } else { q.expression })
            },
        );
        ui::check_as_typed(&e);
        ui::row(rows, p.name, p.help, &e);
    }
    scroll.upcast()
}
