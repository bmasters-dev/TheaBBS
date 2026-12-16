//! Snap boxes in the window (plan-m10.md 10.5): drawn over the screen in
//! orange with a name tab, chosen by their tab, moved and resized with
//! what is in them, and set up in a box of settings. What snaps where is
//! `thea_build::snap`'s.

use super::{PAD, Shared, Ui, refresh, say, scale_now};
use gtk::prelude::*;
use gtk::{gdk, glib};
use gtk4 as gtk;
use thea_build::edit::{self, Handle};
use thea_build::geom;
use thea_build::snap::{self, Anchor, Holds, SnapBox};
use thea_build::tree::{self, ItemPath};
use thea_screen::types::{Item, Rect};

const ORANGE: (f64, f64, f64) = (1.0, 0.58, 0.1);
const TAB_H: f64 = 18.0;
const HANDLE: f64 = 8.0;

fn px(r: Rect, s: f64) -> (f64, f64, f64, f64) {
    let r = geom::normal(r);
    (
        PAD + f64::from(r.0) * s,
        PAD + f64::from(r.1) * s,
        f64::from(r.2) * s,
        f64::from(r.3) * s,
    )
}

fn font(cr: &gtk::cairo::Context) {
    cr.select_font_face(
        "sans-serif",
        gtk::cairo::FontSlant::Normal,
        gtk::cairo::FontWeight::Bold,
    );
    cr.set_font_size(11.0);
}

/// The label on a box's tab: its name and its rows and columns.
fn label(b: &SnapBox) -> String {
    if b.rows > 1 || b.columns > 1 {
        format!("{} · {}×{}", b.name, b.columns.max(1), b.rows.max(1))
    } else {
        b.name.clone()
    }
}

/// A box's name tab, in widget pixels: over its top left corner, or just
/// inside it when the box is at the top of the canvas.
fn tab(b: &SnapBox, s: f64) -> (f64, f64, f64, f64) {
    let (x, y, _, _) = px(b.rect, s);
    let width = gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, 1, 1)
        .ok()
        .and_then(|sf| gtk::cairo::Context::new(&sf).ok())
        .and_then(|cr| {
            font(&cr);
            cr.text_extents(&label(b)).ok().map(|e| e.x_advance())
        })
        .unwrap_or(80.0);
    let top = if y - TAB_H < PAD { y } else { y - TAB_H };
    (x, top, width + 12.0, TAB_H)
}

/// Draws every snap box: outline, cells (empty ones tinted), the tab,
/// and for the chosen one its handles; then where a dragged item would
/// snap.
pub fn draw(cr: &gtk::cairo::Context, a: &super::App, s: f64) {
    let Some(doc) = &a.doc else { return };
    let (r, g, b) = ORANGE;
    for (i, sb) in doc.extras.boxes.iter().enumerate() {
        let chosen = a.boxsel == Some(i);
        for cell in sb.cells() {
            let (x, y, w, h) = px(cell, s);
            let empty = snap::inside(&doc.screen, &a.samples, cell, &[]).is_empty();
            if empty {
                cr.set_source_rgba(r, g, b, 0.10);
                cr.rectangle(x, y, w, h);
                let _ = cr.fill();
            }
            cr.set_source_rgba(r, g, b, if empty { 0.55 } else { 0.3 });
            cr.set_line_width(1.0);
            cr.set_dash(&[3.0, 3.0], 0.0);
            cr.rectangle(x.round() + 0.5, y.round() + 0.5, w.round() - 1.0, h.round() - 1.0);
            let _ = cr.stroke();
        }
        let (x, y, w, h) = px(sb.rect, s);
        cr.set_source_rgba(r, g, b, 0.95);
        cr.set_line_width(if chosen { 2.0 } else { 1.5 });
        cr.set_dash(if chosen { &[] } else { &[7.0, 4.0] }, 0.0);
        cr.rectangle(x.round() + 0.5, y.round() + 0.5, w.round(), h.round());
        let _ = cr.stroke();
        cr.set_dash(&[], 0.0);
        let (tx, ty, tw, th) = tab(sb, s);
        cr.set_source_rgba(r, g, b, if chosen { 1.0 } else { 0.85 });
        cr.rectangle(tx, ty, tw, th);
        let _ = cr.fill();
        cr.set_source_rgb(0.1, 0.05, 0.0);
        font(cr);
        cr.move_to(tx + 6.0, ty + 13.0);
        let _ = cr.show_text(&label(sb));
        if chosen {
            for handle in Handle::ALL {
                let (fx, fy) = handle.at();
                let (hx, hy) = ((x + w * fx).round() + 0.5, (y + h * fy).round() + 0.5);
                cr.rectangle(hx - HANDLE / 2.0, hy - HANDLE / 2.0, HANDLE, HANDLE);
                cr.set_source_rgb(1.0, 1.0, 1.0);
                let _ = cr.fill_preserve();
                cr.set_source_rgb(r, g, b);
                let _ = cr.stroke();
            }
        }
    }
    if let Some(hint) = a.hint {
        let (x, y, w, h) = px(hint, s);
        cr.set_source_rgba(r, g, b, 0.35);
        cr.rectangle(x, y, w, h);
        let _ = cr.fill_preserve();
        cr.set_source_rgba(r, g, b, 1.0);
        cr.set_line_width(2.0);
        let _ = cr.stroke();
    }
}

/// The box whose tab is under `(x, y)` (widget pixels), the topmost.
pub fn tab_at(a: &super::App, ui: &Ui, x: f64, y: f64) -> Option<usize> {
    let doc = a.doc.as_ref()?;
    let s = scale_now(a, ui);
    doc.extras.boxes.iter().enumerate().rev().find_map(|(i, b)| {
        let (tx, ty, tw, th) = tab(b, s);
        (x >= tx && x <= tx + tw && y >= ty && y <= ty + th).then_some(i)
    })
}

/// The chosen box's handle under `(x, y)`.
pub fn handle_at(a: &super::App, ui: &Ui, x: f64, y: f64) -> Option<Handle> {
    let b = a.doc.as_ref()?.extras.boxes.get(a.boxsel?)?;
    let (bx, by, bw, bh) = px(b.rect, scale_now(a, ui));
    Handle::ALL.into_iter().find(|h| {
        let (fx, fy) = h.at();
        (x - (bx + bw * fx)).abs() <= HANDLE && (y - (by + bh * fy)).abs() <= HANDLE
    })
}

/// What is in box `index` now: each item's path and the item.
pub fn members(a: &super::App, index: usize) -> Vec<(ItemPath, Item)> {
    let Some(doc) = &a.doc else { return Vec::new() };
    let Some(b) = doc.extras.boxes.get(index) else {
        return Vec::new();
    };
    snap::inside(&doc.screen, &a.samples, b.rect, &[])
        .into_iter()
        .filter_map(|(p, _)| tree::item(&doc.screen, &p).map(|i| (p, i.clone())))
        .collect()
}

/// Moves box `index` to `to`, and what was in it by as much.
pub fn put_moved(
    screen: &mut thea_screen::types::Screen,
    boxes: &mut [SnapBox],
    index: usize,
    orig: &SnapBox,
    members: &[(ItemPath, Item)],
    to: (i32, i32),
) {
    let (dx, dy) = (to.0 - orig.rect.0, to.1 - orig.rect.1);
    if let Some(b) = boxes.get_mut(index) {
        b.rect = (to.0, to.1, orig.rect.2, orig.rect.3);
    }
    for (p, item) in members {
        if let Some(slot) = tree::item_mut(screen, p) {
            let mut moved = item.clone();
            edit::move_item(&mut moved, dx, dy);
            *slot = moved;
        }
    }
}

/// Turns box `index` from `from` into `to` (resized, or split anew), and
/// puts what was in its cells into the cells again ([`snap::reflow`]).
pub fn put_resized(
    screen: &mut thea_screen::types::Screen,
    boxes: &mut [SnapBox],
    index: usize,
    from: &SnapBox,
    members: &[(ItemPath, Item)],
    to: SnapBox,
) {
    for (p, item) in members {
        if let Some(slot) = tree::item_mut(screen, p) {
            *slot = item.clone();
        }
    }
    for (p, into) in snap::reflow(from, &to, members) {
        if let Some(slot) = tree::item_mut(screen, &p)
            && let Some(from) = geom::bounds(slot)
        {
            edit::fit_item(slot, geom::normal(from), into);
        }
    }
    if let Some(b) = boxes.get_mut(index) {
        *b = to;
    }
}

/// Snaps each of `paths` into the box under it, one after another, so two
/// dropped together take two cells. Says how many were dropped on a box
/// with no cell free (those stay where they were dropped).
pub fn snap_items(
    screen: &mut thea_screen::types::Screen,
    boxes: &[SnapBox],
    env: &dyn thea_expr::Env,
    paths: &[ItemPath],
) -> usize {
    let mut full = 0;
    for (i, p) in paths.iter().enumerate() {
        let later = &paths[i + 1..];
        let Some(item) = tree::item(screen, p).cloned() else {
            continue;
        };
        let Some(now) = geom::bounds(&item) else {
            continue;
        };
        let mut skip = later.to_vec();
        skip.push(p.clone());
        if let Some(into) = snap::target(boxes, screen, env, &item, now, &skip) {
            if let Some(slot) = tree::item_mut(screen, p) {
                edit::fit_item(slot, geom::normal(now), into);
            }
        } else if snap::over_full_box(boxes, screen, env, &item, now, &skip) {
            full += 1;
        }
    }
    full
}

/// A new snap box in `rect`, chosen, with its settings open.
pub fn add(app: &Shared, ui: &Ui, rect: Rect) {
    let index = {
        let mut a = app.borrow_mut();
        let Some(doc) = a.doc.as_mut() else { return };
        let n = doc.extras.boxes.len() + 1;
        let b = SnapBox {
            name: format!("Box {n}"),
            rect: geom::normal(rect),
            ..SnapBox::default()
        };
        doc.change_all("Add a snap box", |_, boxes| boxes.push(b));
        let index = doc.extras.boxes.len() - 1;
        a.boxsel = Some(index);
        a.selection.clear();
        index
    };
    refresh(app, ui);
    settings(app, ui, index);
}

/// Takes box `index` away; what was in it stays.
pub fn remove(app: &Shared, ui: &Ui, index: usize) {
    let name = {
        let mut a = app.borrow_mut();
        let Some(doc) = a.doc.as_mut() else { return };
        let Some(b) = doc.extras.boxes.get(index) else {
            return;
        };
        let name = b.name.clone();
        doc.change_all("Remove a snap box", |_, boxes| {
            boxes.remove(index);
        });
        a.boxsel = None;
        name
    };
    refresh(app, ui);
    say(
        ui,
        Ok(format!(
            "Removed the snap box {name}; what was in it stays. Ctrl+Z brings it back."
        )),
    );
}

/// What the Selected panel says about box `index`.
pub fn describe(a: &super::App, index: usize) -> Option<String> {
    let doc = a.doc.as_ref()?;
    let b = doc.extras.boxes.get(index)?;
    let cells = b.cells();
    let full = cells
        .iter()
        .filter(|c| !snap::inside(&doc.screen, &a.samples, **c, &[]).is_empty())
        .count();
    let r = geom::normal(b.rect);
    Some(format!(
        "Snap box \"{}\"\nAt {}, {}  ·  {} × {}\n{} across, {} down · holds {}\n{full} of {} cells full\n\nDouble-click its tab to change it; Delete removes it (what's in it stays). Members never see it.",
        b.name,
        r.0,
        r.1,
        r.2,
        r.3,
        b.columns.max(1),
        b.rows.max(1),
        b.holds.word().to_lowercase(),
        cells.len()
    ))
}

/// The settings of box `index`, in a box over its tab. Each change is an
/// undo step, and what is in the box is put into its cells again.
pub fn settings(app: &Shared, ui: &Ui, index: usize) {
    let (b, at) = {
        let a = app.borrow();
        let Some(b) = a.doc.as_ref().and_then(|d| d.extras.boxes.get(index)).cloned() else {
            return;
        };
        let (x, y, w, h) = tab(&b, scale_now(&a, ui));
        (b, gdk::Rectangle::new(x as i32, y as i32, w as i32, h as i32))
    };
    let name = gtk::Entry::new();
    name.set_text(&b.name);
    let holds = gtk::DropDown::from_strings(&Holds::ALL.map(Holds::word));
    holds.set_selected(Holds::ALL.iter().position(|h| *h == b.holds).unwrap_or(0) as u32);
    let spin = |lo: f64, hi: f64, v: i64| {
        let s = gtk::SpinButton::with_range(lo, hi, 1.0);
        s.set_value(v as f64);
        s
    };
    let columns = spin(1.0, 24.0, i64::from(b.columns.max(1)));
    let rows = spin(1.0, 24.0, i64::from(b.rows.max(1)));
    let gap = spin(0.0, 400.0, i64::from(b.gap));
    let padding = spin(0.0, 400.0, i64::from(b.padding));
    let pictures = gtk::DropDown::from_strings(&["Keep their shape", "Fill the cell"]);
    pictures.set_selected(u32::from(b.fill_pictures));
    let anchor = gtk::DropDown::from_strings(&Anchor::ALL.map(Anchor::word));
    anchor.set_selected(Anchor::ALL.iter().position(|x| *x == b.anchor).unwrap_or(4) as u32);
    let delete = thea_icons::tool(
        "user-trash-symbolic",
        "Remove the box",
        "Take the snap box away; what it holds stays where it is",
    );
    delete.add_css_class("destructive-action");
    delete.set_halign(gtk::Align::Start);

    let grid = gtk::Grid::new();
    grid.set_row_spacing(6);
    grid.set_column_spacing(10);
    let rows_of: [(&str, &gtk::Widget); 8] = [
        ("Name", name.upcast_ref()),
        ("Holds", holds.upcast_ref()),
        ("Across", columns.upcast_ref()),
        ("Down", rows.upcast_ref()),
        ("Gap", gap.upcast_ref()),
        ("Padding", padding.upcast_ref()),
        ("Pictures", pictures.upcast_ref()),
        ("Pictures sit", anchor.upcast_ref()),
    ];
    for (i, (label, w)) in rows_of.iter().enumerate() {
        let l = gtk::Label::new(Some(label));
        l.set_xalign(1.0);
        l.set_mnemonic_widget(Some(*w));
        grid.attach(&l, 0, i as i32, 1, 1);
        grid.attach(*w, 1, i as i32, 1, 1);
    }
    let note = gtk::Label::new(Some(
        "Drop buttons, pictures and text in it and they snap into its cells, one after another.",
    ));
    note.set_wrap(true);
    note.set_max_width_chars(34);
    note.set_xalign(0.0);
    note.add_css_class("dim-label");
    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.set_margin_start(6);
    body.set_margin_end(6);
    body.set_margin_top(6);
    body.set_margin_bottom(6);
    body.append(&grid);
    body.append(&note);
    body.append(&delete);
    let pop = gtk::Popover::new();
    pop.set_child(Some(&body));
    pop.set_parent(&ui.canvas);
    pop.set_pointing_to(Some(&at));
    pop.set_position(gtk::PositionType::Bottom);

    // Every change: the box as the settings say, its items put in again.
    let apply = {
        let (app, ui) = (app.clone(), ui.clone());
        let (name, holds, columns, rows, gap, padding, pictures, anchor) = (
            name.clone(),
            holds.clone(),
            columns.clone(),
            rows.clone(),
            gap.clone(),
            padding.clone(),
            pictures.clone(),
            anchor.clone(),
        );
        move || {
            let changed = {
                let mut a = app.borrow_mut();
                let members = members(&a, index);
                let Some(doc) = a.doc.as_mut() else { return };
                let Some(old) = doc.extras.boxes.get(index).cloned() else {
                    return;
                };
                let to = SnapBox {
                    name: name.text().trim().to_string(),
                    holds: Holds::ALL[(holds.selected() as usize).min(3)],
                    columns: columns.value() as u32,
                    rows: rows.value() as u32,
                    gap: gap.value() as i32,
                    padding: padding.value() as i32,
                    fill_pictures: pictures.selected() == 1,
                    anchor: Anchor::ALL[(anchor.selected() as usize).min(8)],
                    rect: old.rect,
                };
                if to == old {
                    return;
                }
                // Only what the box takes is put in again.
                let kept: Vec<(ItemPath, Item)> = members.into_iter().filter(|(_, i)| to.takes(i)).collect();
                doc.change_all("Change a snap box", |screen, boxes| {
                    put_resized(screen, boxes, index, &old, &kept, to);
                });
                a.generation += 1;
                true
            };
            if changed {
                refresh(&app, &ui);
            }
        }
    };
    let apply = std::rc::Rc::new(apply);
    {
        let apply = apply.clone();
        name.connect_activate(move |_| apply());
    }
    {
        let (apply, ui2) = (apply.clone(), ui.clone());
        pop.connect_closed(move |p| {
            apply();
            let p = p.clone();
            let canvas = ui2.canvas.clone();
            glib::idle_add_local_once(move || {
                p.unparent();
                canvas.grab_focus();
            });
        });
    }
    for s in [&columns, &rows, &gap, &padding] {
        let apply = apply.clone();
        s.connect_value_changed(move |_| apply());
    }
    for d in [&holds, &pictures, &anchor] {
        let apply = apply.clone();
        d.connect_selected_notify(move |_| apply());
    }
    {
        let (app, ui2, pop2) = (app.clone(), ui.clone(), pop.clone());
        delete.connect_clicked(move |_| {
            pop2.popdown();
            remove(&app, &ui2, index);
        });
    }
    pop.popup();
    name.grab_focus();
    name.select_region(0, -1);
}
