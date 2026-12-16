//! The Activity log page: what happened on the board, filtered by kind,
//! member and days, and which kinds the log keeps.

use crate::{Shared, ui};
use gtk::prelude::*;
use gtk4 as gtk;
use thea_conf::activity as act;
use thea_server::activity::Kind;

/// The most entries one look shows.
const SHOWN: i64 = 500;

pub fn build(state: &Shared) -> gtk::Widget {
    let (scroll, content) = ui::page(
        "Activity log",
        "What happened on the board: sign-ins, uploads, posts, approvals, changes made by you, and more. Readable with the board stopped too.",
    );
    let mut kinds = vec!["every kind".to_string()];
    kinds.extend(Kind::ALL.iter().map(|k| act::kind_words(*k)));
    let refs: Vec<&str> = kinds.iter().map(String::as_str).collect();
    let kind = gtk::DropDown::from_strings(&refs);
    let member = ui::entry("", "every member", 14);
    let spans = [1_i64, 7, 30, 90, 365];
    let days = gtk::DropDown::from_strings(&[
        "the last day",
        "the last 7 days",
        "the last 30 days",
        "the last 90 days",
        "the last year",
    ]);
    let show = thea_icons::tool(
        "view-refresh-symbolic",
        "Show",
        "Show what is chosen, as it is now (Enter in the box does it too)",
    );
    show.add_css_class("suggested-action");
    let controls = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    for w in [
        gtk::Label::new(Some("Show")).upcast::<gtk::Widget>(),
        kind.clone().upcast(),
        gtk::Label::new(Some("for")).upcast(),
        member.clone().upcast(),
        gtk::Label::new(Some("in")).upcast(),
        days.clone().upcast(),
        show.clone().upcast(),
    ] {
        controls.append(&w);
    }
    content.append(&controls);
    if let Some(k) = keeps(state) {
        content.append(&k);
    }
    let results = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.append(&results);

    let refresh = {
        let (state, results) = (state.clone(), results.clone());
        let (kind, member, days) = (kind.clone(), member.clone(), days.clone());
        std::rc::Rc::new(move || {
            let k = (kind.selected() as usize)
                .checked_sub(1)
                .and_then(|i| Kind::ALL.get(i).copied());
            let d = spans.get(days.selected() as usize).copied().unwrap_or(1);
            let who = member.text().to_string();
            let r = state
                .borrow()
                .board
                .as_ref()
                .map(|b| act::entries(b, k, &who, d, SHOWN));
            match r {
                Some(Ok(list)) => fill(&results, &list),
                Some(Err(e)) => state.borrow().say(Err(e)),
                None => {}
            }
        })
    };
    {
        let refresh = refresh.clone();
        show.connect_clicked(move |_| refresh());
    }
    {
        let refresh = refresh.clone();
        member.connect_activate(move |_| refresh());
    }
    for d in [&kind, &days] {
        let refresh = refresh.clone();
        d.connect_selected_notify(move |_| refresh());
    }

    // The newest entries on each visit.
    scroll.connect_map(move |_| refresh());
    scroll.upcast()
}

/// The entries, newest first, in a table.
fn fill(results: &gtk::Box, list: &[act::Shown]) {
    while let Some(c) = results.first_child() {
        results.remove(&c);
    }
    let heading = match list.len() {
        0 => "Nothing in the log for that".to_string(),
        n if n as i64 >= SHOWN => format!("The newest {n} entries"),
        1 => "1 entry".to_string(),
        n => format!("{n} entries"),
    };
    let rows = ui::section(results, &heading);
    if list.is_empty() {
        return;
    }
    let grid = gtk::Grid::new();
    grid.set_column_spacing(18);
    grid.set_row_spacing(6);
    grid.set_margin_start(14);
    grid.set_margin_end(14);
    grid.set_margin_top(10);
    grid.set_margin_bottom(10);
    for (c, h) in ["When", "Kind", "Who", "What"].iter().enumerate() {
        let l = gtk::Label::new(Some(h));
        l.add_css_class("dim-label");
        l.add_css_class("caption-heading");
        l.set_xalign(0.0);
        grid.attach(&l, c as i32, 0, 1, 1);
    }
    for (r, e) in list.iter().enumerate() {
        let cells = [&e.at, &e.kind, &e.who, &e.text];
        for (c, text) in cells.iter().enumerate() {
            let l = gtk::Label::new(Some(text));
            l.set_xalign(0.0);
            l.set_yalign(0.0);
            l.set_selectable(true);
            if c == 3 {
                l.set_wrap(true);
                l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
                l.set_hexpand(true);
            }
            if c == 1 {
                l.add_css_class("dim-label");
            }
            grid.attach(&l, c as i32, r as i32 + 1, 1, 1);
        }
    }
    rows.append(&grid);
}

/// Which kinds the log keeps, folded away: a box for each, saved when
/// ticked.
fn keeps(state: &Shared) -> Option<gtk::Expander> {
    let kept = ui::read(state, act::kept)?;
    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.set_margin_top(8);
    let days = ui::read(state, |b| Ok(act::keep_days(b))).unwrap_or(90);
    let keep = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    keep.append(&gtk::Label::new(Some("Keep entries for")));
    keep.append(&ui::saving_entry(
        state,
        &days.to_string(),
        "90",
        5,
        |b, typed| {
            let days = typed
                .trim()
                .parse()
                .map_err(|_| format!("{typed:?} is not a number of days."))?;
            act::set_keep_days(b, days)
        },
        |b| Some(act::keep_days(b).to_string()),
    ));
    keep.append(&gtk::Label::new(Some(
        "days. Older ones are deleted each night (Scheduled jobs), and so are sign-in attempts.",
    )));
    content.append(&keep);
    let note = gtk::Label::new(Some(
        "Untick a kind to stop keeping it; entries already kept stay.",
    ));
    note.add_css_class("dim-label");
    note.set_xalign(0.0);
    note.set_wrap(true);
    content.append(&note);
    let grid = gtk::Grid::new();
    grid.set_column_spacing(18);
    grid.set_row_spacing(4);
    grid.set_column_homogeneous(true);
    let boxes: Vec<(Kind, gtk::CheckButton)> = Kind::ALL
        .iter()
        .map(|k| {
            let c = gtk::CheckButton::with_label(&act::kind_words(*k));
            c.set_active(kept.contains(k));
            (*k, c)
        })
        .collect();
    let boxes = std::rc::Rc::new(boxes);
    for (i, (_, c)) in boxes.iter().enumerate() {
        grid.attach(c, (i % 4) as i32, (i / 4) as i32, 1, 1);
        let (state, boxes) = (state.clone(), boxes.clone());
        c.connect_toggled(move |_| {
            let now: Vec<Kind> = boxes
                .iter()
                .filter(|(_, c)| c.is_active())
                .map(|(k, _)| *k)
                .collect();
            ui::change(&state, |b| act::set_kept(b, &now));
        });
    }
    content.append(&grid);
    let fold = gtk::Expander::new(Some("What the log keeps"));
    fold.set_child(Some(&content));
    Some(fold)
}
