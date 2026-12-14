//! The Templates and flags page, in three views: templates (what each
//! gives), flag definitions, and the whole board's permissions and sysop
//! powers.

use crate::{Shared, ui};
use gtk::prelude::*;
use gtk4 as gtk;
use std::cell::RefCell;
use std::rc::Rc;
use thea_conf::board::Board;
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

/// Runs a change on the open board and says how it went; whether it worked.
fn change(state: &Shared, f: impl FnOnce(&Board) -> Result<String, String>) -> bool {
    let s = state.borrow();
    let Some(b) = s.board.as_ref() else { return false };
    let r = f(b);
    let ok = r.is_ok();
    s.say(r);
    ok
}

/// Reads something from the open board (nothing when it fails).
fn read<T>(state: &Shared, f: impl FnOnce(&Board) -> Result<T, String>) -> Option<T> {
    state.borrow().board.as_ref().and_then(|b| f(b).ok())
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
    let make = gtk::Button::with_label("Make the template");
    let new = gtk::Box::new(gtk::Orientation::Vertical, 6);
    for m in [
        name.upcast_ref::<gtk::Widget>(),
        about.upcast_ref(),
        make.upcast_ref(),
    ] {
        new.append(m);
    }
    new.set_margin_start(12);
    new.set_margin_end(12);
    new.set_margin_top(10);
    new.set_margin_bottom(12);

    let left = gtk::Box::new(gtk::Orientation::Vertical, 0);
    left.set_width_request(250);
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
        let (state, ids, detail) = (state.clone(), ids.clone(), detail.clone());
        list.connect_row_selected(move |_, row| {
            let Some(id) = row
                .and_then(|r| usize::try_from(r.index()).ok())
                .and_then(|i| ids.borrow().get(i).copied())
            else {
                return;
            };
            show_template(&state, &detail, id);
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
    for t in read(state, tp::list).unwrap_or_default() {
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

/// A text box that saves on Enter or on leaving it, then shows what the
/// board holds now (`now`), whether the change worked or not.
fn saving_entry(
    state: &Shared,
    text: &str,
    placeholder: &str,
    width: i32,
    save: impl Fn(&Board, &str) -> Result<String, String> + 'static,
    now: impl Fn(&Board) -> Option<String> + 'static,
) -> gtk::Entry {
    let e = ui::entry(text, placeholder, width);
    let state = state.clone();
    ui::on_commit(&e, move |e| {
        let typed = e.text().to_string();
        change(&state, |b| save(b, &typed));
        if let Some(t) = state.borrow().board.as_ref().and_then(&now) {
            e.set_text(&t);
        }
    });
    e
}

/// A resource's name on the page.
fn resource_name(r: &str) -> &'static str {
    match r {
        "minutes" => "Minutes online",
        "download_bytes" => "Download size",
        "download_files" => "Files downloaded",
        "stream_bytes" => "Streamed size",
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

fn show_template(state: &Shared, pane: &gtk::ScrolledWindow, id: i64) {
    let Some(t) = read(state, |b| tp::template(b, id)) else {
        return;
    };
    let (_, content) = ui::page(&t.name, &t.description);

    let gives = ui::section(&content, "Gives");
    let flags = saving_entry(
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
    let balance = saving_entry(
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
    let screens = gtk::Switch::new();
    screens.set_active(t.screen_applicable);
    {
        let state = state.clone();
        let undoing = Rc::new(std::cell::Cell::new(false));
        screens.connect_state_set(move |s, on| {
            if undoing.get() || change(&state, |b| tp::set_screens(b, id, on)) {
                return gtk::glib::Propagation::Proceed;
            }
            // Refused: put the switch back once the click is over, saying
            // nothing more (the status shows why).
            let (s, undoing) = (s.clone(), undoing.clone());
            gtk::glib::idle_add_local_once(move || {
                undoing.set(true);
                s.set_active(!on);
                undoing.set(false);
            });
            gtk::glib::Propagation::Stop
        });
    }
    ui::row(
        &gives,
        "Screens may apply it",
        "Lets a screen's ApplyTemplate action put a caller on it, as when they buy VIP with credits.",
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
            let e = saving_entry(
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
        let e = saving_entry(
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
        "Flags are words members hold, which conditions test (user.flags has \"vip\"). A flag works without a definition; defining one describes it, gives it to everyone, or lets screens set it.",
    );
    scroll.set_vexpand(true);
    holder.append(&scroll);

    let name = ui::entry("", "name, such as vip", 16);
    let about = ui::entry("", "what it means", 28);
    let everyone = gtk::CheckButton::with_label("everyone has it");
    let settable = gtk::CheckButton::with_label("screens may set it");

    let defined = ui::section(&content, "Defined flags");
    let defs = read(state, tp::definitions).unwrap_or_default();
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
        let edit = gtk::Button::with_label("Change…");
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
        ui::row(&defined, &shown, &help, &edit);
    }

    let form = ui::section(&content, "Define a flag, or change one");
    ui::row(
        &form,
        "Name",
        "Letters, digits and _, starting with a letter.",
        &name,
    );
    ui::row(&form, "What it means", "", &about);
    let checks = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    checks.append(&everyone);
    checks.append(&settable);
    ui::row(
        &form,
        "Who has it",
        "Screens may set only flags marked so. The sysop flag can never be everyone's or set by screens.",
        &checks,
    );
    let define = gtk::Button::with_label("Define");
    {
        let (state, holder) = (state.clone(), holder.clone());
        define.connect_clicked(move |_| {
            let d = FlagDefinition {
                name: name.text().to_string(),
                description: about.text().trim().to_string(),
                granted_to_all: everyone.is_active(),
                screen_settable: settable.is_active(),
            };
            if change(&state, |b| tp::define(b, &d)) {
                let (state, holder) = (state.clone(), holder.clone());
                gtk::glib::idle_add_local_once(move || fill_flags(&state, &holder));
            }
        });
    }
    ui::row(&form, "", "", &define);
}

fn permissions_view(state: &Shared) -> gtk::Widget {
    let (scroll, content) = ui::page(
        "Permissions",
        "Who may do what on the whole board, each a condition such as sysop, \"vip\" in user.flags, or user.calls >= 10. Leave a box empty for the default. Conferences and libraries can set their own on the Areas page.",
    );
    scroll.set_vexpand(true);
    let all = read(state, tp::permissions).unwrap_or_default();
    let powers = ui::section(&content, "Sysop powers");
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
        let e = saving_entry(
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
        // Checked as it is typed: red until it is a condition.
        e.connect_changed(|e| {
            let text = e.text();
            match (text.trim().is_empty(), tp::check_condition(&text)) {
                (false, Err(why)) => {
                    e.add_css_class("error");
                    e.set_tooltip_text(Some(&why));
                }
                _ => {
                    e.remove_css_class("error");
                    e.set_tooltip_text(None);
                }
            }
        });
        ui::row(rows, p.name, p.help, &e);
    }
    scroll.upcast()
}
