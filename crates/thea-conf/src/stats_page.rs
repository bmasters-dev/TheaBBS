//! The Statistics page (D-60): what the board's files were used for, by
//! period, by file and by member, for the whole board, one member or one
//! file.

use crate::{Shared, ui};
use gtk::prelude::*;
use gtk4 as gtk;
use thea_conf::stats::{self, Of, Table};

/// How many lines each list shows.
const TOP: usize = 25;

pub fn build(state: &Shared) -> gtk::Widget {
    let (scroll, content) = ui::page(
        "Statistics",
        "Views, streams, songs and downloads of the board's files. Choose what about, and how far back the lists go.",
    );
    let about = gtk::DropDown::from_strings(&["the whole board", "one member", "one file"]);
    let which = ui::entry("", "", 24);
    which.set_sensitive(false);
    let since =
        gtk::DropDown::from_strings(&["ever", "the last 7 days", "the last 30 days", "the last 365 days"]);
    let show = thea_icons::tool(
        "view-refresh-symbolic",
        "Show",
        "Show what is chosen, as it is now (Enter in the box does it too)",
    );
    show.add_css_class("suggested-action");
    let controls = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    controls.append(&gtk::Label::new(Some("About")));
    controls.append(&about);
    controls.append(&which);
    controls.append(&gtk::Label::new(Some("lists for")));
    controls.append(&since);
    controls.append(&show);
    content.append(&controls);
    let results = gtk::Box::new(gtk::Orientation::Vertical, 18);
    content.append(&results);

    let refresh = {
        let (state, results) = (state.clone(), results.clone());
        let (about, which, since) = (about.clone(), which.clone(), since.clone());
        std::rc::Rc::new(move || {
            let text = which.text().to_string();
            let of = match about.selected() {
                1 => Of::Member(text),
                2 => Of::File(text),
                _ => Of::Board,
            };
            let days = [None, Some(7), Some(30), Some(365)]
                .get(since.selected() as usize)
                .copied()
                .flatten();
            let r = state
                .borrow()
                .board
                .as_ref()
                .map(|b| stats::report(b, &of, days, TOP));
            match r {
                Some(Ok(report)) => fill(&results, &report),
                Some(Err(e)) => state.borrow().say(Err(e)),
                None => {}
            }
        })
    };
    {
        let (which, refresh) = (which.clone(), refresh.clone());
        about.connect_selected_notify(move |d| {
            let (on, hint) = match d.selected() {
                1 => (true, "a username"),
                2 => (true, "library/file, such as main/welcome.txt"),
                _ => (false, ""),
            };
            which.set_sensitive(on);
            which.set_placeholder_text(Some(hint));
            if on {
                which.grab_focus();
            } else {
                refresh();
            }
        });
    }
    {
        let refresh = refresh.clone();
        show.connect_clicked(move |_| refresh());
    }
    {
        let refresh = refresh.clone();
        which.connect_activate(move |_| refresh());
    }
    {
        let refresh = refresh.clone();
        since.connect_selected_notify(move |_| refresh());
    }
    // Fresh numbers on each visit.
    scroll.connect_map(move |_| refresh());
    scroll.upcast()
}

/// Shows a report in `results`.
fn fill(results: &gtk::Box, report: &stats::Report) {
    while let Some(c) = results.first_child() {
        results.remove(&c);
    }
    let title = gtk::Label::new(Some(&report.title));
    title.add_css_class("title-3");
    title.set_xalign(0.0);
    results.append(&title);
    let note = gtk::Label::new(Some(&report.note));
    note.add_css_class("dim-label");
    note.set_xalign(0.0);
    note.set_wrap(true);
    results.append(&note);
    for t in &report.tables {
        table(results, t);
    }
}

/// A table under its heading: numbers on the right, names on the left.
fn table(parent: &gtk::Box, t: &Table) {
    let rows = ui::section(parent, &t.heading);
    if t.rows.is_empty() {
        let none = gtk::Label::new(Some("Nothing yet."));
        none.add_css_class("dim-label");
        none.set_xalign(0.0);
        none.set_margin_start(14);
        none.set_margin_top(10);
        none.set_margin_bottom(10);
        rows.append(&none);
        return;
    }
    let grid = gtk::Grid::new();
    grid.set_column_spacing(22);
    grid.set_row_spacing(6);
    grid.set_margin_start(14);
    grid.set_margin_end(14);
    grid.set_margin_top(10);
    grid.set_margin_bottom(10);
    let last = t.columns.len().saturating_sub(1);
    // The period table names its rows first; the lists name them last.
    let words = if t.columns[0].is_empty() { 0 } else { last };
    let words_column = |c: usize| c == words;
    for (c, name) in t.columns.iter().enumerate() {
        let l = gtk::Label::new(Some(name));
        l.add_css_class("dim-label");
        l.add_css_class("caption-heading");
        l.set_xalign(if words_column(c) { 0.0 } else { 1.0 });
        l.set_hexpand(words_column(c));
        grid.attach(&l, c as i32, 0, 1, 1);
    }
    for (r, row) in t.rows.iter().enumerate() {
        for (c, cell) in row.iter().enumerate() {
            let l = gtk::Label::new(Some(cell));
            l.set_selectable(true);
            l.set_xalign(if words_column(c) { 0.0 } else { 1.0 });
            if words_column(c) {
                l.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            }
            grid.attach(&l, c as i32, r as i32 + 1, 1, 1);
        }
    }
    rows.append(&grid);
    if t.more > 0 {
        let more = gtk::Label::new(Some(&format!("… and {} more.", t.more)));
        more.add_css_class("dim-label");
        more.set_xalign(0.0);
        more.set_margin_start(14);
        more.set_margin_bottom(10);
        rows.append(&more);
    }
}
