//! Reports, shown in the Members page's right-hand pane: how many reports
//! hide a profile, and each reported profile with its reasons and what to
//! do about it.

use crate::{Shared, ui};
use gtk::prelude::*;
use gtk::{gdk, glib};
use gtk4 as gtk;
use std::rc::Rc;
use thea_conf::reports;
use thea_store::moderation::MAX_REPORT_LIMIT;

/// A picture as a widget of `side` pixels, if the bytes are one.
pub fn picture(bytes: &[u8], side: i32) -> Option<gtk::Image> {
    let t = gdk::Texture::from_bytes(&glib::Bytes::from(bytes)).ok()?;
    let p = gtk::Image::from_paintable(Some(&t));
    p.set_pixel_size(side);
    p.set_valign(gtk::Align::Start);
    Some(p)
}

pub fn show(state: &Shared, pane: &gtk::ScrolledWindow) {
    let Some(all) = ui::read(state, reports::list) else {
        return;
    };
    let limit = ui::read(state, reports::limit).unwrap_or(0);
    let (_, content) = ui::page(
        "Reports",
        "Members may report a profile (its picture and what its member wrote) to you, with a reason. When enough members have, it is hidden from members until you look at it (its member sees that in their About you window).",
    );
    let redraw: Rc<dyn Fn()> = {
        let (state, pane) = (state.clone(), pane.clone());
        Rc::new(move || {
            show(&state, &pane);
            // The next profile's buttons may now be under the pointer (C3).
            ui::pause_clicks(&pane);
        })
    };

    let set = ui::section(&content, "Hiding");
    #[expect(clippy::cast_precision_loss, reason = "a small number")]
    let spin = gtk::SpinButton::with_range(0.0, MAX_REPORT_LIMIT as f64, 1.0);
    #[expect(clippy::cast_precision_loss, reason = "a small number")]
    spin.set_value(limit as f64);
    {
        let state = state.clone();
        let last = Rc::new(std::cell::Cell::new(limit));
        spin.connect_value_changed(move |s| {
            #[expect(clippy::cast_possible_truncation, reason = "a whole number in range")]
            let v = s.value() as i64;
            if v != last.get() && ui::change(&state, |b| reports::set_limit(b, v)) {
                last.set(v);
            }
        });
    }
    ui::row(
        &set,
        "Reports that hide a profile",
        "From different members. 0: reports never hide anything by themselves.",
        &spin,
    );

    let rows = ui::section(&content, "Reported profiles");
    if all.is_empty() {
        let none = gtk::Label::new(Some("Nothing is reported."));
        none.add_css_class("dim-label");
        ui::row(&rows, "None", "", &none);
    }
    for r in all {
        let id = r.target;
        let n = r.reports.len();
        let mut name = if n == 0 {
            format!("{}: hidden by you", r.name)
        } else {
            format!("{}: {n} report{}", r.name, if n == 1 { "" } else { "s" })
        };
        if n > 0 && r.hidden.is_some() {
            name.push_str(", hidden");
        }
        let reasons: Vec<String> = r
            .reports
            .iter()
            .map(|p| format!("{}: {}", p.reporter, p.reason))
            .collect();
        let controls = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let pic = ui::read(state, |b| reports::picture(b, id)).flatten();
        if let Some(p) = pic.as_deref().and_then(|bytes| picture(bytes, 56)) {
            controls.append(&p);
        }
        // `ask`: what can't be undone asks first (the guide test's A7).
        let act = |icon: &str,
                   text: &str,
                   tip: &str,
                   ask: Option<String>,
                   f: fn(&thea_conf::board::Board, i64) -> Result<String, String>| {
            let b = thea_icons::tool(icon, text, tip);
            b.set_valign(gtk::Align::Center);
            let (state, redraw, yes) = (state.clone(), redraw.clone(), text.to_string());
            b.connect_clicked(move |_| {
                let (state2, redraw) = (state.clone(), redraw.clone());
                let go = move || {
                    if ui::change(&state2, |board| f(board, id)) {
                        redraw();
                    }
                };
                match &ask {
                    Some(q) => ui::confirm(&state, q, "This cannot be undone.", &yes, move |y| {
                        if y {
                            go();
                        }
                    }),
                    None => go(),
                }
            });
            controls.append(&b);
            b
        };
        act(
            "object-select-symbolic",
            "Looks fine",
            "Clears the reports and shows the profile again",
            None,
            reports::fine,
        )
        .add_css_class("suggested-action");
        // Every button is always there, grayed when it does not apply,
        // so none moves into another's place (the guide test's C3).
        act(
            "thea-hide-symbolic",
            "Hide",
            "Hidden from members until you say it looks fine",
            None,
            reports::hide,
        )
        .set_sensitive(r.hidden.is_none());
        act(
            "thea-remove-picture-symbolic",
            "Remove picture",
            "Asks first.",
            Some(format!("Remove {}'s picture?", r.name)),
            reports::remove_picture,
        )
        .set_sensitive(pic.is_some());
        act(
            "edit-clear-symbolic",
            "Clear words",
            "Clears where they are, their line and their fields. Asks first.",
            Some(format!(
                "Clear what {} wrote about themselves: where they are, their line and every field?",
                r.name
            )),
            reports::clear_words,
        );
        // What they wrote, as the terminal's Reported list shows it (C6).
        let mut about = reasons.join("\n");
        let wrote = ui::read(state, |b| reports::profile_words(b, id)).unwrap_or_default();
        if !wrote.is_empty() {
            if !about.is_empty() {
                about.push_str("\n\n");
            }
            about.push_str(&format!("What they wrote:\n{wrote}"));
        }
        ui::row(&rows, &name, &about, &controls);
    }
    pane.set_child(Some(&content));
}
