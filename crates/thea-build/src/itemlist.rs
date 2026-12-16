//! The Items list (plan-m10.md 10.6): every item in drawing order, groups
//! indented and folded or unfolded, an eye to hide an item from the
//! builder's canvas and a lock to keep the mouse off it (both the
//! builder's alone), and rows dragged to a new place in the drawing order,
//! into a condition group or out of one.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib};
use gtk4 as gtk;
use thea_build::tree::{self, ItemPath, List, Mark};
use thea_screen::types::Item;

use super::{Shared, Ui, name_of, path_of, refresh, say, sync_item_list};

const CSS: &str = "
.drop-above { box-shadow: inset 0 2px 0 0 @accent_bg_color; }
.drop-below { box-shadow: inset 0 -2px 0 0 @accent_bg_color; }
.drop-into { background-color: alpha(@accent_bg_color, 0.25); }
button.item-mark { min-width: 20px; min-height: 20px; padding: 0 2px; opacity: 0.2; }
row:hover button.item-mark { opacity: 0.55; }
button.item-mark.on, row:hover button.item-mark.on { opacity: 1; }
";

/// Fills the list from the open screen, keeping what is selected.
pub fn fill(app: &Shared, ui: &Ui) {
    // Kept in place: built again, the list would jump.
    let adj = ui
        .items
        .ancestor(gtk::ScrolledWindow::static_type())
        .and_then(|w| w.downcast::<gtk::ScrolledWindow>().ok())
        .map(|s| s.vadjustment());
    if let Some(adj) = adj {
        let at = adj.value();
        glib::idle_add_local_once(move || adj.set_value(at));
    }
    ui.quiet.set(true);
    while let Some(c) = ui.items.first_child() {
        ui.items.remove(&c);
    }
    let a = app.borrow();
    if let Some(doc) = &a.doc {
        let mut folded_under: Option<ItemPath> = None;
        let newest_first = a.newest_first;
        for row in tree::rows_in(&doc.screen, newest_first) {
            if let Some(f) = &folded_under {
                if row.path.within(f) && row.path != *f {
                    continue;
                }
                folded_under = None;
            }
            let mark = if row.heading {
                Mark::default()
            } else {
                doc.mark_of(&row.path)
            };
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 2);
            line.set_margin_start(2 + 16 * row.path.depth() as i32);
            let group = !row.heading && matches!(tree::item(&doc.screen, &row.path), Some(Item::If { .. }));
            if group {
                line.append(&mark_button(
                    app,
                    ui,
                    &row.path,
                    if mark.folded {
                        ("pan-end-symbolic", "Unfold", "Show what the group holds")
                    } else {
                        (
                            "pan-down-symbolic",
                            "Fold",
                            "Hide what the group holds in this list",
                        )
                    },
                    true,
                    |m| m.folded = !m.folded,
                ));
                if mark.folded {
                    folded_under = Some(row.path.clone());
                }
            } else {
                let room = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                room.set_size_request(24, -1);
                line.append(&room);
            }
            let label = gtk::Label::new(Some(&row.title));
            label.set_xalign(0.0);
            label.set_hexpand(true);
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            line.append(&label);
            // A file the screen hasn't, or a pattern that doesn't exist:
            // marked here, not only when publishing.
            if !row.heading
                && let Some(why) = tree::item(&doc.screen, &row.path)
                    .and_then(|it| thea_build::make::trouble(it, &doc.assets))
            {
                let warn = gtk::Image::from_icon_name("dialog-warning-symbolic");
                warn.add_css_class("warning");
                warn.set_tooltip_text(Some(&why));
                line.append(&warn);
            }
            let r = gtk::ListBoxRow::new();
            if row.heading {
                label.add_css_class("dim-label");
                r.set_selectable(false);
                r.set_activatable(false);
                // A drop here goes to the top of that list as shown: its
                // start, or its end when the list runs the other way.
                let slot = row.path.parent().map(|p| {
                    let list = row.path.last().map_or(List::Then, |s| s.list);
                    let len = tree::list_of(&doc.screen, &p.child(list, 0)).map_or(0, Vec::len);
                    p.child(list, if newest_first { len } else { 0 })
                });
                r.set_widget_name(&format!("h{}", slot.as_ref().map(name_of).unwrap_or_default()));
            } else {
                r.set_widget_name(&name_of(&row.path));
                let hidden_by_group = doc.hidden(&row.path) && !mark.hidden;
                line.append(&mark_button(
                    app,
                    ui,
                    &row.path,
                    if mark.hidden {
                        (
                            "thea-hide-symbolic",
                            "Show on the canvas",
                            "Hidden on the builder's canvas (members still see it). Click to show it",
                        )
                    } else {
                        (
                            "thea-view-symbolic",
                            "Hide on the canvas",
                            "Hide it on the builder's canvas, to get at what's under it (members still see it)",
                        )
                    },
                    mark.hidden,
                    |m| m.hidden = !m.hidden,
                ));
                line.append(&mark_button(
                    app,
                    ui,
                    &row.path,
                    if mark.locked {
                        (
                            "changes-prevent-symbolic",
                            "Unlock",
                            "Locked: clicks on the canvas, dragging, the arrow keys, Select all and Delete leave it alone. Click to unlock",
                        )
                    } else {
                        (
                            "changes-allow-symbolic",
                            "Lock",
                            "Lock it, so clicks on the canvas, dragging, the arrow keys, Select all and Delete leave it alone",
                        )
                    },
                    mark.locked,
                    |m| m.locked = !m.locked,
                ));
                if hidden_by_group || !tree::shows(&doc.screen, &row.path, &a.samples) {
                    label.add_css_class("dim-label");
                }
                if !tree::shows(&doc.screen, &row.path, &a.samples) {
                    r.set_tooltip_text(Some("Not shown to the viewer chosen under As"));
                }
                drag_source(app, &r);
            }
            r.set_child(Some(&line));
            ui.items.append(&r);
            if a.selection.contains(&row.path) && !row.heading {
                ui.items.select_row(Some(&r));
            }
        }
    }
    drop(a);
    ui.quiet.set(false);
}

/// A small flat button on a row that changes the item's mark.
fn mark_button(
    app: &Shared,
    ui: &Ui,
    path: &ItemPath,
    (icon, name, tip): (&str, &str, &str),
    on: bool,
    f: impl Fn(&mut Mark) + 'static,
) -> gtk::Button {
    let b = gtk::Button::from_icon_name(icon);
    b.add_css_class("flat");
    b.add_css_class("item-mark");
    if on {
        b.add_css_class("on");
    }
    b.set_valign(gtk::Align::Center);
    b.set_focus_on_click(false);
    thea_icons::name_it(&b, name, tip);
    let (app, ui, path) = (app.clone(), ui.clone(), path.clone());
    b.connect_clicked(move |_| {
        {
            let mut a = app.borrow_mut();
            let Some(doc) = a.doc.as_mut() else { return };
            doc.mark(&path, &f);
            let folded = doc.mark_of(&path).folded;
            a.generation += 1;
            // What is selected inside a group folded away: the group instead.
            if folded && a.selection.iter().any(|p| p.within(&path) && *p != path) {
                a.selection.retain(|p| !p.within(&path));
                a.selection.push(path.clone());
            }
        }
        // Built again once this click is over: the button is in the list.
        // The keys go to the canvas, not to a row the list would pick.
        let (app, ui) = (app.clone(), ui.clone());
        glib::idle_add_local_once(move || {
            refresh(&app, &ui);
            ui.canvas.grab_focus();
        });
    });
    b
}

/// Lets a row be dragged: the whole selection if the row is in it.
fn drag_source(app: &Shared, row: &gtk::ListBoxRow) {
    let source = gtk::DragSource::new();
    source.set_actions(gdk::DragAction::MOVE);
    {
        let app = app.clone();
        source.connect_prepare(move |s, _, _| {
            let row = s.widget()?.downcast::<gtk::ListBoxRow>().ok()?;
            let me = path_of(&row.widget_name())?;
            let sel = app.borrow().selection.clone();
            let names: Vec<String> = if sel.contains(&me) {
                tree::outermost(&sel).iter().map(name_of).collect()
            } else {
                vec![name_of(&me)]
            };
            Some(gdk::ContentProvider::for_value(&names.join(" ").to_value()))
        });
    }
    source.connect_drag_begin(|s, _| {
        if let Some(w) = s.widget() {
            s.set_icon(Some(&gtk::WidgetPaintable::new(Some(&w))), 0, 0);
        }
    });
    row.add_controller(source);
}

/// Where a drop at `y` on the list puts items: the row to mark, how, and
/// the slot (see [`tree::move_to`]).
fn place(app: &Shared, list: &gtk::ListBox, y: f64) -> Option<(gtk::ListBoxRow, &'static str, ItemPath)> {
    let a = app.borrow();
    let doc = a.doc.as_ref()?;
    let back = a.newest_first;
    let Some(row) = list.row_at_y(y as i32) else {
        // Below the last row: the end of the screen's own list.
        let mut last = list.last_child()?.downcast::<gtk::ListBoxRow>().ok();
        while let Some(r) = &last
            && r.widget_name().starts_with('h')
        {
            last = r.prev_sibling().and_then(|w| w.downcast().ok());
        }
        let end = if back { 0 } else { doc.screen.items.len() };
        return Some((last?, "drop-below", ItemPath::top(end)));
    };
    let name = row.widget_name();
    if let Some(slot) = name.strip_prefix('h') {
        return Some((row.clone(), "drop-into", path_of(slot)?));
    }
    let path = path_of(&name)?;
    let b = row.compute_bounds(list)?;
    let lower = y > f64::from(b.y() + b.height() / 2.0);
    // Shown the other way round, above a row is after it in drawing order.
    let next = |p: &ItemPath| {
        let mut p = p.clone();
        if let Some(last) = p.0.last_mut() {
            last.index += 1;
        }
        p
    };
    if !lower {
        return Some((row, "drop-above", if back { next(&path) } else { path }));
    }
    if let Some(Item::If { then, .. }) = tree::item(&doc.screen, &path)
        && !doc.mark_of(&path).folded
    {
        let at = if back { then.len() } else { 0 };
        return Some((row, "drop-into", path.child(List::Then, at)));
    }
    Some((row, "drop-below", if back { path } else { next(&path) }))
}

/// The list's drop target and its look.
pub fn connect(app: &Shared, ui: &Ui) {
    let css = gtk::CssProvider::new();
    css.load_from_string(CSS);
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&display, &css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }
    let marked: Rc<RefCell<Option<gtk::ListBoxRow>>> = Rc::default();
    let unmark = {
        let marked = marked.clone();
        move || {
            if let Some(r) = marked.borrow_mut().take() {
                for c in ["drop-above", "drop-below", "drop-into"] {
                    r.remove_css_class(c);
                }
            }
        }
    };
    let target = gtk::DropTarget::new(glib::Type::STRING, gdk::DragAction::MOVE);
    {
        let (app, list, unmark) = (app.clone(), ui.items.clone(), unmark.clone());
        target.connect_motion(move |_, _, y| {
            unmark();
            match place(&app, &list, y) {
                Some((row, how, _)) => {
                    row.add_css_class(how);
                    *marked.borrow_mut() = Some(row);
                    gdk::DragAction::MOVE
                }
                None => gdk::DragAction::empty(),
            }
        });
    }
    {
        let unmark = unmark.clone();
        target.connect_leave(move |_| unmark());
    }
    {
        let (app, ui2) = (app.clone(), ui.clone());
        target.connect_drop(move |_, value, _, y| {
            unmark();
            let Ok(names) = value.get::<String>() else {
                return false;
            };
            let paths: Vec<ItemPath> = names.split_whitespace().filter_map(path_of).collect();
            let Some((_, _, slot)) = place(&app, &ui2.items, y) else {
                return false;
            };
            let moved = {
                let mut a = app.borrow_mut();
                let Some(doc) = a.doc.as_mut() else { return false };
                let mut at = None;
                doc.change("Move in the list", |s| at = tree::move_to(s, &paths, &slot));
                if let Some(at) = &at {
                    a.selection = at.clone();
                    a.generation += 1;
                }
                at.is_some()
            };
            let (app, ui3) = (app.clone(), ui2.clone());
            glib::idle_add_local_once(move || {
                refresh(&app, &ui3);
                sync_item_list(&app, &ui3);
                say(
                    &ui3,
                    if moved {
                        Ok("Moved. Ctrl+Z takes it back.".into())
                    } else {
                        Err("It can't go there: a group can't go inside itself.".into())
                    },
                );
            });
            true
        });
    }
    ui.items.add_controller(target);
}
