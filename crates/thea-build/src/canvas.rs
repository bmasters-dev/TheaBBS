//! The canvas: drawing the screen with the builder's marks over it (rulers,
//! grid, guides, the selection and its grab handles), and what the mouse
//! and keys do there (plan-m10.md 10.3).

use super::{
    PAD, Shared, Ui, picture, refresh, save_draft, say, scale_now, show_selection, size_canvas,
    sync_item_list, undo,
};
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4 as gtk;
use thea_build::edit::{self, Handle, Resize, Snapping, Targets};
use thea_build::geom;
use thea_build::make::Tool;
use thea_build::snap::SnapBox;
use thea_build::tree::{self, ItemPath};
use thea_screen::types::{Item, Rect};

/// The grab handles' size, in widget pixels.
const HANDLE: f64 = 8.0;
/// How near (in widget pixels) a line pulls what is dragged.
const REACH: f64 = 7.0;
/// How far (in widget pixels) the mouse moves before a press becomes a drag.
const SLOP: f64 = 3.0;

/// What a drag on the canvas is doing.
#[derive(Debug, Clone)]
pub enum Drag {
    /// Pressed on an item: moves the selection once the mouse moves.
    /// `free` while Ctrl is held: no snapping, into boxes either.
    Move {
        orig: Vec<(ItemPath, Item)>,
        group: Rect,
        started: bool,
        free: bool,
    },
    /// A snap box by its tab, with what is in it.
    BoxMove {
        index: usize,
        orig: SnapBox,
        members: Vec<(ItemPath, Item)>,
        started: bool,
    },
    /// A snap box by a handle: what is in it is put in its cells again.
    BoxResize {
        index: usize,
        handle: Handle,
        orig: SnapBox,
        members: Vec<(ItemPath, Item)>,
        started: bool,
    },
    /// On a grab handle.
    Resize {
        handle: Handle,
        orig: Vec<(ItemPath, Item)>,
        group: Rect,
        started: bool,
    },
    /// On nothing: a rubber band from here (canvas units).
    /// `under` is a background pressed on: a click (no drag) selects it.
    Band {
        from: (f64, f64),
        adding: bool,
        under: Option<ItemPath>,
    },
    /// A guide line, new from a ruler or moved: `across` for a line across
    /// (a y), else a line down (an x); `index` in the list, once placed.
    Guide { across: bool, index: Option<usize> },
    /// Drawing a new item with a toolbox tool, from here (canvas units).
    Draw { tool: Tool, from: (f64, f64) },
    /// One point of a line, polygon, curve or arc, by its round handle.
    Point {
        path: ItemPath,
        index: usize,
        /// Where the point was when the drag began.
        from: thea_screen::types::Point,
        started: bool,
    },
}

/// The one item selected, if it is drawn through points: where it is and
/// its points.
fn point_item(a: &super::App) -> Option<(ItemPath, Vec<thea_screen::types::Point>)> {
    let doc = a.doc.as_ref()?;
    let [one] = movable(a).try_into().ok()?;
    let points = edit::points(tree::item(&doc.screen, &one)?)?;
    Some((one, points))
}

/// A line alone has no box handles: its ends are its handles.
fn just_a_line(a: &super::App) -> bool {
    let Some(doc) = a.doc.as_ref() else { return false };
    matches!(
        movable(a).as_slice(),
        [one] if matches!(tree::item(&doc.screen, one), Some(Item::Line { .. }))
    )
}

/// The round point handle under `(x, y)`, if any.
fn point_at(a: &super::App, ui: &Ui, x: f64, y: f64) -> Option<(ItemPath, usize)> {
    let (path, points) = point_item(a)?;
    let s = scale_now(a, ui);
    points
        .iter()
        .rposition(|p| {
            let (px, py) = (PAD + f64::from(p.0) * s, PAD + f64::from(p.1) * s);
            (x - px).abs() <= HANDLE && (y - py).abs() <= HANDLE
        })
        .map(|i| (path, i))
}

/// The selection's box, in widget pixels.
fn selection_px(a: &super::App, ui: &Ui) -> Option<(f64, f64, f64, f64)> {
    let doc = a.doc.as_ref()?;
    let r = geom::union(geom::bounds_of(&doc.screen, &movable(a)))?;
    Some(to_px(r, scale_now(a, ui)))
}

pub fn to_px(r: Rect, s: f64) -> (f64, f64, f64, f64) {
    let r = geom::normal(r);
    (
        PAD + f64::from(r.0) * s,
        PAD + f64::from(r.1) * s,
        f64::from(r.2) * s,
        f64::from(r.3) * s,
    )
}

/// Widget pixels to canvas units.
pub fn to_canvas(a: &super::App, ui: &Ui, x: f64, y: f64) -> (f64, f64) {
    let s = scale_now(a, ui);
    ((x - PAD) / s, (y - PAD) / s)
}

/// The handle under `(x, y)` (widget pixels), if any.
fn handle_at(a: &super::App, ui: &Ui, x: f64, y: f64) -> Option<Handle> {
    if just_a_line(a) {
        return None;
    }
    let (bx, by, bw, bh) = selection_px(a, ui)?;
    Handle::ALL.into_iter().find(|h| {
        let (fx, fy) = h.at();
        let (hx, hy) = (bx + bw * fx, by + bh * fy);
        (x - hx).abs() <= HANDLE && (y - hy).abs() <= HANDLE
    })
}

/// The guide under `(x, y)`, if any: (across, index).
fn guide_at(a: &super::App, ui: &Ui, x: f64, y: f64) -> Option<(bool, usize)> {
    let doc = a.doc.as_ref()?;
    let s = scale_now(a, ui);
    let near = |v: i32, p: f64| (PAD + f64::from(v) * s - p).abs() <= 4.0;
    if let Some(i) = doc.extras.guides_x.iter().position(|g| near(*g, x)) {
        return Some((false, i));
    }
    doc.extras
        .guides_y
        .iter()
        .position(|g| near(*g, y))
        .map(|i| (true, i))
}

pub fn draw_canvas(app: &Shared, ui: &Ui) {
    // Drawn again as it scrolls: the rulers keep to the view's edges.
    for adj in [ui.scroll.hadjustment(), ui.scroll.vadjustment()] {
        let canvas = ui.canvas.clone();
        adj.connect_value_changed(move |_| canvas.queue_draw());
    }
    let (app, ui2) = (app.clone(), ui.clone());
    ui.canvas.set_draw_func(move |area, cr, w, h| {
        let mut a = app.borrow_mut();
        let Some(doc) = &a.doc else { return };
        let (cw, ch) = doc.screen.canvas();
        let s = scale_now(&a, &ui2);
        let dev = f64::from(area.scale_factor().max(1));
        let (pw, ph) = (f64::from(cw) * s, f64::from(ch) * s);
        // A shadow under the canvas, then the screen.
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.25);
        cr.rectangle(PAD + 4.0, PAD + 4.0, pw, ph);
        let _ = cr.fill();
        let size = (
            (pw * dev).round().max(1.0) as u32,
            (ph * dev).round().max(1.0) as u32,
        );
        if let Some(pic) = picture(&mut a, size) {
            cr.save().ok();
            cr.translate(PAD, PAD);
            cr.scale(1.0 / dev, 1.0 / dev);
            if cr.set_source_surface(&pic, 0.0, 0.0).is_ok() {
                let _ = cr.paint();
            }
            cr.restore().ok();
        }
        // Try it shows the screen as a member does: none of the builder's
        // own lines, boxes, handles or rulers.
        if a.trying.is_some() {
            return;
        }
        let Some(doc) = &a.doc else { return };
        let extras = doc.extras.clone();

        // The grid.
        let grid = extras.grid;
        if grid.show && grid.size > 0 && f64::from(grid.size) * s >= 6.0 {
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.12);
            cr.set_line_width(1.0);
            let step = f64::from(grid.size) * s;
            let mut x = step;
            while x < pw {
                cr.move_to((PAD + x).round() + 0.5, PAD);
                cr.line_to((PAD + x).round() + 0.5, PAD + ph);
                x += step;
            }
            let mut y = step;
            while y < ph {
                cr.move_to(PAD, (PAD + y).round() + 0.5);
                cr.line_to(PAD + pw, (PAD + y).round() + 0.5);
                y += step;
            }
            let _ = cr.stroke();
        }
        // The canvas edge.
        cr.set_source_rgba(0.5, 0.5, 0.5, 0.8);
        cr.set_line_width(1.0);
        cr.rectangle(PAD - 0.5, PAD - 0.5, pw + 1.0, ph + 1.0);
        let _ = cr.stroke();

        // Guides: cyan lines across the whole canvas.
        cr.set_source_rgba(0.0, 0.85, 0.95, 0.9);
        for gx in &extras.guides_x {
            let x = (PAD + f64::from(*gx) * s).round() + 0.5;
            cr.move_to(x, PAD);
            cr.line_to(x, PAD + ph);
        }
        for gy in &extras.guides_y {
            let y = (PAD + f64::from(*gy) * s).round() + 0.5;
            cr.move_to(PAD, y);
            cr.line_to(PAD + pw, y);
        }
        let _ = cr.stroke();

        // Lines a drag lines up with: magenta, for as long as it lasts.
        cr.set_source_rgba(1.0, 0.2, 0.8, 0.95);
        cr.set_dash(&[5.0, 3.0], 0.0);
        for lx in &a.lines.0 {
            let x = (PAD + lx * s).round() + 0.5;
            cr.move_to(x, PAD);
            cr.line_to(x, PAD + ph);
        }
        for ly in &a.lines.1 {
            let y = (PAD + ly * s).round() + 0.5;
            cr.move_to(PAD, y);
            cr.line_to(PAD + pw, y);
        }
        let _ = cr.stroke();
        cr.set_dash(&[], 0.0);

        // Hotspots can't be seen on the screen itself: a faint outline
        // shows where they are (Try it leaves it out).
        cr.set_line_width(1.0);
        for path in tree::paths(&doc.screen) {
            if let Some(thea_screen::types::Item::Button {
                style: thea_screen::types::ButtonStyle::Hotspot,
                rect,
                ..
            }) = tree::item(&doc.screen, &path)
            {
                let (x, y, w, h) = to_px(*rect, s);
                for (shade, offset) in [(0.0, 0.0), (1.0, 3.0)] {
                    cr.set_source_rgba(shade, shade, shade, 0.45);
                    cr.set_dash(&[3.0, 3.0], offset);
                    cr.rectangle(x.round() + 0.5, y.round() + 0.5, w.round(), h.round());
                    let _ = cr.stroke();
                }
            }
        }
        cr.set_dash(&[], 0.0);

        super::boxes::draw(cr, &a, s);

        // The selection: a box round each item, the handles round them all.
        let boxes = geom::bounds_of(&doc.screen, &a.selection);
        cr.set_line_width(1.0);
        for r in &boxes {
            let (x, y, w, h) = to_px(*r, s);
            cr.set_source_rgba(0.2, 0.6, 1.0, 1.0);
            cr.set_dash(&[4.0, 3.0], 0.0);
            cr.rectangle(x.round() + 0.5, y.round() + 0.5, w.round(), h.round());
            let _ = cr.stroke();
        }
        cr.set_dash(&[], 0.0);
        // Locked items get their box but no handles.
        let all = geom::union(geom::bounds_of(&doc.screen, &movable(&a)));
        if let Some(r) = all {
            let (x, y, w, h) = to_px(r, s);
            let handles: &[Handle] = if just_a_line(&a) { &[] } else { &Handle::ALL };
            for handle in handles.iter().copied() {
                let (fx, fy) = handle.at();
                let (hx, hy) = ((x + w * fx).round() + 0.5, (y + h * fy).round() + 0.5);
                cr.rectangle(hx - HANDLE / 2.0, hy - HANDLE / 2.0, HANDLE, HANDLE);
                cr.set_source_rgb(1.0, 1.0, 1.0);
                let _ = cr.fill_preserve();
                cr.set_source_rgb(0.2, 0.6, 1.0);
                let _ = cr.stroke();
            }
            // A line's, polygon's, curve's or arc's points: round handles,
            // a curve's control points joined to the points they bend.
            if let Some((path, points)) = point_item(&a) {
                let at = |p: &thea_screen::types::Point| (PAD + f64::from(p.0) * s, PAD + f64::from(p.1) * s);
                if matches!(tree::item(&doc.screen, &path), Some(Item::Bezier { .. })) {
                    cr.set_source_rgba(0.95, 0.2, 0.55, 0.7);
                    cr.set_dash(&[3.0, 3.0], 0.0);
                    for (i, p) in points.iter().enumerate() {
                        // Points 1 and 2 of each three bend the curve
                        // from the point before and into the one after.
                        let (from, to) = match i % 3 {
                            1 => (points.get(i - 1), Some(p)),
                            2 => (Some(p), points.get(i + 1)),
                            _ => (None, None),
                        };
                        if let (Some(f), Some(t)) = (from, to) {
                            cr.move_to(at(f).0, at(f).1);
                            cr.line_to(at(t).0, at(t).1);
                        }
                    }
                    let _ = cr.stroke();
                    cr.set_dash(&[], 0.0);
                }
                for p in &points {
                    let (px, py) = at(p);
                    cr.arc(px, py, HANDLE / 2.0 + 1.0, 0.0, std::f64::consts::TAU);
                    cr.set_source_rgb(1.0, 1.0, 1.0);
                    let _ = cr.fill_preserve();
                    cr.set_source_rgb(0.95, 0.2, 0.55);
                    let _ = cr.stroke();
                }
            }
            // While moving or resizing: where it is and how big, by the box.
            if a.drag.as_ref().is_some_and(|d| {
                matches!(
                    d,
                    Drag::Move { started: true, .. } | Drag::Resize { started: true, .. }
                )
            }) {
                let text = match a.drag {
                    Some(Drag::Resize { .. }) => format!("{} × {}", r.2, r.3),
                    _ => format!("{}, {}", r.0, r.1),
                };
                // Below the box, kept inside the view.
                let below = (y + h + 6.0).min(f64::from(area.height()) - 22.0).max(0.0);
                tag(cr, &text, x.max(0.0), below);
                // How far it is from its neighbors, or the canvas's edges.
                let moving = movable(&a);
                let others: Vec<Rect> = geom::placed(&doc.screen, &a.samples)
                    .into_iter()
                    .filter(|(p, _, shows)| *shows && !doc.hidden(p) && !moving.iter().any(|m| p.within(m)))
                    .map(|(_, r, _)| r)
                    .collect();
                for g in geom::gaps(r, &others, (cw, ch)) {
                    let at = |p: (i32, i32)| (PAD + f64::from(p.0) * s, PAD + f64::from(p.1) * s);
                    let (from, to) = (at(g.from), at(g.to));
                    let flat = g.from.1 == g.to.1;
                    cr.set_source_rgba(0.95, 0.2, 0.55, 0.9);
                    cr.set_line_width(1.0);
                    cr.move_to(from.0.round() + 0.5, from.1.round() + 0.5);
                    cr.line_to(to.0.round() + 0.5, to.1.round() + 0.5);
                    // Small bars at both ends.
                    for (ex, ey) in [from, to] {
                        if flat {
                            cr.move_to(ex.round() + 0.5, ey - 4.0);
                            cr.line_to(ex.round() + 0.5, ey + 4.0);
                        } else {
                            cr.move_to(ex - 4.0, ey.round() + 0.5);
                            cr.line_to(ex + 4.0, ey.round() + 0.5);
                        }
                    }
                    let _ = cr.stroke();
                    if (to.0 - from.0).abs() + (to.1 - from.1).abs() > 30.0 {
                        let (mx, my) = ((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
                        tag(cr, &g.length.to_string(), mx - 12.0, my - 9.0);
                    }
                }
            }
        }

        // The rubber band.
        if let Some(b) = a.band {
            let (x, y, w, h) = to_px(b, s);
            cr.set_source_rgba(0.2, 0.6, 1.0, 0.15);
            cr.rectangle(x, y, w, h);
            let _ = cr.fill_preserve();
            cr.set_source_rgba(0.2, 0.6, 1.0, 0.9);
            let _ = cr.stroke();
        }

        if a.tab_mode.is_some() {
            super::checking::draw_tab_order(&a, cr, s);
        }

        rulers(cr, s, (cw, ch), f64::from(w), f64::from(h), view_origin(&ui2));
    });
}

/// A small label with a dark back, at `(x, y)` (its top left).
fn tag(cr: &gtk::cairo::Context, text: &str, x: f64, y: f64) {
    cr.select_font_face(
        "sans-serif",
        gtk::cairo::FontSlant::Normal,
        gtk::cairo::FontWeight::Normal,
    );
    cr.set_font_size(11.0);
    let Ok(ext) = cr.text_extents(text) else { return };
    cr.set_source_rgba(0.1, 0.1, 0.15, 0.85);
    cr.rectangle(x, y, ext.width() + 10.0, 18.0);
    let _ = cr.fill();
    cr.set_source_rgb(1.0, 1.0, 1.0);
    cr.move_to(x + 5.0, y + 13.0);
    let _ = cr.show_text(text);
}

/// How far the canvas is scrolled: where the view's top left corner is on
/// it. The rulers stay there.
fn view_origin(ui: &Ui) -> (f64, f64) {
    (
        ui.scroll.hadjustment().value().max(0.0),
        ui.scroll.vadjustment().value().max(0.0),
    )
}

/// A point on the canvas as seen in the view, for what stays in view.
fn in_view(ui: &Ui, x: f64, y: f64) -> (f64, f64) {
    let (ox, oy) = view_origin(ui);
    (x - ox, y - oy)
}

/// The rulers along the top and the left of the view, in canvas units.
fn rulers(cr: &gtk::cairo::Context, s: f64, canvas: (u32, u32), w: f64, h: f64, origin: (f64, f64)) {
    const THICK: f64 = 18.0;
    let top = PAD - THICK - 4.0 + origin.1;
    let left = PAD - THICK - 4.0 + origin.0;
    // The bands cover what is scrolled under them, up to the view's edge.
    cr.set_source_rgba(0.92, 0.92, 0.92, 1.0);
    cr.rectangle(0.0, origin.1, w, top - origin.1 + THICK);
    cr.rectangle(origin.0, 0.0, left - origin.0 + THICK, h);
    let _ = cr.fill();
    // Labels at least 60 pixels apart: 10, 20, 50, 100, 200, 500 units...
    let step = [10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0]
        .into_iter()
        .find(|u| u * s >= 60.0)
        .unwrap_or(1000.0);
    let minor = step / 5.0;
    cr.set_source_rgba(0.3, 0.3, 0.3, 1.0);
    cr.set_line_width(1.0);
    cr.select_font_face(
        "sans-serif",
        gtk::cairo::FontSlant::Normal,
        gtk::cairo::FontWeight::Normal,
    );
    cr.set_font_size(9.0);
    let mut u = 0.0;
    while u <= f64::from(canvas.0) {
        let x = (PAD + u * s).round() + 0.5;
        let major = (u / step).fract().abs() < 1e-9;
        cr.move_to(x, top + THICK);
        cr.line_to(x, top + THICK - if major { 9.0 } else { 4.0 });
        if major {
            cr.move_to(x + 2.0, top + 9.0);
            let _ = cr.show_text(&format!("{u}"));
        }
        u += minor;
    }
    let mut u = 0.0;
    while u <= f64::from(canvas.1) {
        let y = (PAD + u * s).round() + 0.5;
        let major = (u / step).fract().abs() < 1e-9;
        cr.move_to(left + THICK, y);
        cr.line_to(left + THICK - if major { 9.0 } else { 4.0 }, y);
        if major {
            cr.save().ok();
            cr.move_to(left + 9.0, y + 2.0);
            cr.rotate(-std::f64::consts::FRAC_PI_2);
            let _ = cr.show_text(&format!("{u}"));
            cr.restore().ok();
        }
        u += minor;
    }
    let _ = cr.stroke();
}

pub fn canvas_input(app: &Shared, ui: &Ui) {
    let drag = gtk::GestureDrag::builder().button(gdk::BUTTON_PRIMARY).build();
    {
        let (app, ui2) = (app.clone(), ui.clone());
        drag.connect_drag_begin(move |g, x, y| {
            ui2.canvas.grab_focus();
            let mods = g.current_event_state();
            let adding = mods.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK);
            begin(&app, &ui2, x, y, adding);
        });
    }
    {
        let (app, ui2) = (app.clone(), ui.clone());
        drag.connect_drag_update(move |g, ox, oy| {
            let mods = g.current_event_state();
            let start = g.start_point().unwrap_or((0.0, 0.0));
            update(&app, &ui2, start, (ox, oy), mods);
        });
    }
    {
        let (app, ui2) = (app.clone(), ui.clone());
        drag.connect_drag_end(move |g, ox, oy| {
            let start = g.start_point().unwrap_or((0.0, 0.0));
            end(&app, &ui2, start, (ox, oy));
        });
    }
    ui.canvas.add_controller(drag);

    // A double-click on text or a captioned button changes its words.
    let twice = gtk::GestureClick::builder().button(gdk::BUTTON_PRIMARY).build();
    {
        let (app, ui2) = (app.clone(), ui.clone());
        twice.connect_pressed(move |_, n, x, y| {
            if n != 2 {
                return;
            }
            if points_twice(&app, &ui2, x, y) {
                return;
            }
            let tab = super::boxes::tab_at(&app.borrow(), &ui2, x, y);
            if let Some(i) = tab {
                let (app, ui3) = (app.clone(), ui2.clone());
                glib::idle_add_local_once(move || super::boxes::settings(&app, &ui3, i));
                return;
            }
            let path = {
                let a = app.borrow();
                if a.tool.is_some() {
                    return;
                }
                let Some(doc) = &a.doc else { return };
                let at = to_canvas(&a, &ui2, x, y);
                let no_words = |p: &ItemPath| {
                    tree::item(&doc.screen, p)
                        .and_then(thea_build::make::words)
                        .is_none()
                        || doc.untouchable(p)
                };
                geom::pick(&doc.screen, &a.samples, at, false, &no_words)
            };
            if let Some(path) = path {
                // Let the press finish before the box opens over it.
                let (app, ui3) = (app.clone(), ui2.clone());
                glib::idle_add_local_once(move || super::tools::edit_words(&app, &ui3, &path));
            }
        });
    }
    ui.canvas.add_controller(twice);

    // Files from the file manager, pictures from a web browser or another
    // program, and tools from the toolbox, dropped. A browser's HTML comes
    // first: it has the picture's own address, where its address list may
    // have the link the picture is on.
    let formats = gdk::ContentFormatsBuilder::new()
        .add_mime_type("text/html")
        .add_type(gdk::FileList::static_type())
        .add_type(glib::Type::STRING)
        .add_type(gdk::Texture::static_type())
        .build();
    let target = gtk::DropTargetAsync::new(Some(formats), gdk::DragAction::COPY);
    {
        let app = app.clone();
        target.connect_accept(move |_, _| app.borrow().doc.is_some());
    }
    target.connect_drag_enter(|_, _, _, _| gdk::DragAction::COPY);
    target.connect_drag_motion(|_, _, _, _| gdk::DragAction::COPY);
    {
        let (app, ui2) = (app.clone(), ui.clone());
        target.connect_drop(move |_, drop, x, y| {
            let at = {
                let a = app.borrow();
                if a.doc.is_none() {
                    return false;
                }
                to_canvas(&a, &ui2, x, y)
            };
            let (app, ui2, drop) = (app.clone(), ui2.clone(), drop.clone());
            glib::spawn_future_local(async move {
                let ok = read_drop(&app, &ui2, &drop, at).await;
                drop.finish(if ok {
                    gdk::DragAction::COPY
                } else {
                    gdk::DragAction::empty()
                });
            });
            true
        });
    }
    ui.canvas.add_controller(target);

    let motion = gtk::EventControllerMotion::new();
    {
        let (app, ui2) = (app.clone(), ui.clone());
        motion.connect_motion(move |_, x, y| {
            let a = app.borrow();
            if a.doc.is_none() {
                return;
            }
            let (cx, cy) = to_canvas(&a, &ui2, x, y);
            ui2.pointer
                .set_text(&format!("{:>5}, {:>5}", cx.round() as i64, cy.round() as i64));
            if a.drag.is_some() {
                return;
            }
            // The pointer says what a press would do.
            let cursor = if a.tool.is_some() {
                Some("crosshair")
            } else if let Some(h) = super::boxes::handle_at(&a, &ui2, x, y) {
                Some(h.cursor())
            } else if super::boxes::tab_at(&a, &ui2, x, y).is_some() {
                Some("move")
            } else if point_at(&a, &ui2, x, y).is_some() {
                Some("crosshair")
            } else if let Some(h) = handle_at(&a, &ui2, x, y) {
                Some(h.cursor())
            } else if let Some((across, _)) = guide_at(&a, &ui2, x, y) {
                Some(if across { "row-resize" } else { "col-resize" })
            } else if in_view(&ui2, x, y).1 < PAD || in_view(&ui2, x, y).0 < PAD {
                Some("crosshair")
            } else {
                let doc = a.doc.as_ref();
                let over = doc.and_then(|d| {
                    geom::pick(&d.screen, &a.samples, (cx, cy), a.faded, &|p| d.untouchable(p))
                });
                over.filter(|p| a.selection.contains(p)).map(|_| "move")
            };
            ui2.canvas.set_cursor_from_name(cursor);
        });
    }
    {
        let ui2 = ui.clone();
        motion.connect_leave(move |_| ui2.pointer.set_text(""));
    }
    ui.canvas.add_controller(motion);

    // The middle button pans, and the left one while space is held. Seen
    // before the canvas's own drag, which then never starts.
    let pan = gtk::GestureDrag::builder().button(0).build();
    pan.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let ui2 = ui.clone();
        let from = std::rc::Rc::new(std::cell::Cell::new((0.0, 0.0)));
        let f2 = from.clone();
        let (ui3, app3) = (ui.clone(), app.clone());
        pan.connect_drag_begin(move |g, _, _| {
            let button = g.current_button();
            let space = app3.borrow().space;
            if !(button == gdk::BUTTON_MIDDLE || (button == gdk::BUTTON_PRIMARY && space)) {
                g.set_state(gtk::EventSequenceState::Denied);
                return;
            }
            g.set_state(gtk::EventSequenceState::Claimed);
            f2.set((ui3.scroll.hadjustment().value(), ui3.scroll.vadjustment().value()));
            ui3.canvas.set_cursor_from_name(Some("grabbing"));
        });
        pan.connect_drag_update(move |_, dx, dy| {
            let (h, v) = from.get();
            ui2.scroll.hadjustment().set_value(h - dx);
            ui2.scroll.vadjustment().set_value(v - dy);
        });
    }
    {
        let ui2 = ui.clone();
        let app2 = app.clone();
        pan.connect_drag_end(move |_, _, _| {
            let held = app2.borrow().space;
            ui2.canvas
                .set_cursor_from_name(if held { Some("grab") } else { None });
        });
    }
    ui.scroll.add_controller(pan);

    // Ctrl+wheel zooms, keeping the point under the pointer where it is,
    // both ways.
    let pointer = std::rc::Rc::new(std::cell::Cell::new(None::<(f64, f64)>));
    {
        let motion = gtk::EventControllerMotion::new();
        let (p1, p2) = (pointer.clone(), pointer.clone());
        motion.connect_motion(move |_, x, y| p1.set(Some((x, y))));
        motion.connect_leave(move |_| p2.set(None));
        ui.canvas.add_controller(motion);
    }
    let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    {
        let (app, ui2) = (app.clone(), ui.clone());
        wheel.connect_scroll(move |c, _, dy| {
            if !c.current_event_state().contains(gdk::ModifierType::CONTROL_MASK) {
                return glib::Propagation::Proceed;
            }
            let now = scale_now(&app.borrow(), &ui2);
            let next = if dy < 0.0 { now * 1.15 } else { now / 1.15 };
            let (h, v) = (ui2.scroll.hadjustment(), ui2.scroll.vadjustment());
            // The canvas point under the pointer, and where in the view
            // the pointer is.
            let anchor = pointer.get().map(|(x, y)| {
                let (cx, cy) = to_canvas(&app.borrow(), &ui2, x, y);
                ((cx, cy), (x - h.value(), y - v.value()))
            });
            super::set_zoom(&app, &ui2, next.clamp(0.05, 8.0));
            if let Some(((cx, cy), (vx, vy))) = anchor {
                let s = scale_now(&app.borrow(), &ui2);
                let (want_x, want_y) = (PAD + cx * s - vx, PAD + cy * s - vy);
                let ticks = std::cell::Cell::new(0);
                // Once the canvas has its new size (laid out by the
                // second frame).
                ui2.canvas.add_tick_callback(move |_, _| {
                    ticks.set(ticks.get() + 1);
                    if ticks.get() < 2 {
                        return glib::ControlFlow::Continue;
                    }
                    h.set_value(want_x);
                    v.set_value(want_y);
                    glib::ControlFlow::Break
                });
            }
            glib::Propagation::Stop
        });
    }
    ui.canvas.add_controller(wheel);

    // Fit follows the window's size.
    {
        let (app, ui2) = (app.clone(), ui.clone());
        let last = std::rc::Rc::new(std::cell::Cell::new((0, 0)));
        ui.scroll.add_tick_callback(move |w, _| {
            let now = (w.width(), w.height());
            if now != last.get() {
                last.set(now);
                if app.borrow().zoom == 0.0 {
                    size_canvas(&app, &ui2);
                }
            }
            glib::ControlFlow::Continue
        });
    }
}

/// The items at `paths`, as they are now.
/// The selected items the mouse and arrow keys may move: not locked, and
/// not hidden from the canvas.
pub fn movable(a: &super::App) -> Vec<ItemPath> {
    let Some(doc) = &a.doc else { return Vec::new() };
    a.selection
        .iter()
        .filter(|p| !doc.untouchable(p))
        .cloned()
        .collect()
}

fn originals(a: &super::App, paths: &[ItemPath]) -> Vec<(ItemPath, Item)> {
    let Some(doc) = &a.doc else { return Vec::new() };
    paths
        .iter()
        .filter(|p| !doc.untouchable(p))
        .filter_map(|p| tree::item(&doc.screen, p).map(|i| (p.clone(), i.clone())))
        .collect()
}

fn begin(app: &Shared, ui: &Ui, x: f64, y: f64, adding: bool) {
    let mut a = app.borrow_mut();
    if a.doc.is_none() {
        return;
    }
    // The second press of a double-click that took a point out.
    if a.took_point.take().is_some_and(|t| t.elapsed().as_millis() < 100) {
        return;
    }
    // A tool from the toolbox: a new item drawn from here.
    if let Some(tool) = a.tool {
        let at = to_canvas(&a, ui, x, y);
        let from = match a.doc.as_ref().filter(|d| d.extras.grid.snap) {
            Some(d) => (
                edit::to_grid(at.0, d.extras.grid.size),
                edit::to_grid(at.1, d.extras.grid.size),
            ),
            None => at,
        };
        a.drag = Some(Drag::Draw { tool, from });
        return;
    }
    // The chosen snap box's handles, then any box's tab.
    if let Some(handle) = super::boxes::handle_at(&a, ui, x, y)
        && let Some(index) = a.boxsel
        && let Some(orig) = a.doc.as_ref().and_then(|d| d.extras.boxes.get(index)).cloned()
    {
        let members = super::boxes::members(&a, index)
            .into_iter()
            .filter(|(_, i)| orig.takes(i))
            .collect();
        a.drag = Some(Drag::BoxResize {
            index,
            handle,
            orig,
            members,
            started: false,
        });
        return;
    }
    if let Some(index) = super::boxes::tab_at(&a, ui, x, y)
        && let Some(orig) = a.doc.as_ref().and_then(|d| d.extras.boxes.get(index)).cloned()
    {
        let members = super::boxes::members(&a, index);
        a.boxsel = Some(index);
        a.selection.clear();
        a.drag = Some(Drag::BoxMove {
            index,
            orig,
            members,
            started: false,
        });
        drop(a);
        sync_item_list(app, ui);
        show_selection(app, ui);
        ui.canvas.queue_draw();
        return;
    }
    // A ruler: a new guide line.
    let (vx, vy) = in_view(ui, x, y);
    if vy < PAD - 2.0 && vx >= PAD {
        a.drag = Some(Drag::Guide {
            across: true,
            index: None,
        });
        return;
    }
    if vx < PAD - 2.0 && vy >= PAD {
        a.drag = Some(Drag::Guide {
            across: false,
            index: None,
        });
        return;
    }
    if let Some((path, index)) = point_at(&a, ui, x, y)
        && let Some(from) = a
            .doc
            .as_ref()
            .and_then(|d| tree::item(&d.screen, &path))
            .and_then(edit::points)
            .and_then(|p| p.get(index).copied())
    {
        a.drag = Some(Drag::Point {
            path,
            index,
            from,
            started: false,
        });
        return;
    }
    if let Some(handle) = handle_at(&a, ui, x, y) {
        let orig = originals(&a, &a.selection.clone());
        let group = geom::union(orig.iter().filter_map(|(_, i)| geom::bounds(i)));
        if let Some(group) = group {
            a.drag = Some(Drag::Resize {
                handle,
                orig,
                group,
                started: false,
            });
            return;
        }
    }
    // A guide line: move it.
    if let Some((across, index)) = guide_at(&a, ui, x, y) {
        a.drag = Some(Drag::Guide {
            across,
            index: Some(index),
        });
        return;
    }
    a.boxsel = None;
    let at = to_canvas(&a, ui, x, y);
    let picked = a
        .doc
        .as_ref()
        .and_then(|d| geom::pick(&d.screen, &a.samples, at, a.faded, &|p| d.untouchable(p)));
    // A background (an item over the whole canvas) not yet selected is
    // where a rubber band starts, as on an empty form.
    let background = picked
        .as_ref()
        .filter(|p| !a.selection.contains(p) && covers_canvas(&a, p))
        .cloned();
    match (picked, background) {
        (_, Some(under)) => {
            if !adding {
                a.selection.clear();
            }
            a.drag = Some(Drag::Band {
                from: at,
                adding,
                under: Some(under),
            });
        }
        (Some(p), None) if adding => {
            if let Some(i) = a.selection.iter().position(|s| *s == p) {
                a.selection.remove(i);
            } else {
                a.selection.push(p);
            }
            a.drag = None;
        }
        (Some(p), None) => {
            if !a.selection.contains(&p) {
                a.selection = vec![p];
            }
            let orig = originals(&a, &a.selection.clone());
            let group = geom::union(orig.iter().filter_map(|(_, i)| geom::bounds(i)));
            a.drag = group.map(|group| Drag::Move {
                orig,
                group,
                started: false,
                free: false,
            });
        }
        (None, None) => {
            if !adding {
                a.selection.clear();
            }
            a.drag = Some(Drag::Band {
                from: at,
                adding,
                under: None,
            });
        }
    }
    drop(a);
    sync_item_list(app, ui);
    show_selection(app, ui);
    ui.canvas.queue_draw();
}

/// Whether the item at `path` covers the whole canvas (a background).
fn covers_canvas(a: &super::App, path: &ItemPath) -> bool {
    let Some(doc) = &a.doc else { return false };
    let (cw, ch) = doc.screen.canvas();
    tree::item(&doc.screen, path)
        .and_then(geom::bounds)
        .map(geom::normal)
        .is_some_and(|r| {
            r.0 <= 0
                && r.1 <= 0
                && i64::from(r.0 + r.2) >= i64::from(cw)
                && i64::from(r.1 + r.3) >= i64::from(ch)
        })
}

/// The boxes snapping lines up with: every item showing but those moving,
/// the canvas, and the guides.
fn targets(a: &super::App, moving: &[ItemPath]) -> Targets {
    let Some(doc) = &a.doc else {
        return Targets::default();
    };
    let others: Vec<Rect> = geom::placed(&doc.screen, &a.samples)
        .into_iter()
        .filter(|(p, _, shows)| *shows && !moving.iter().any(|m| p.within(m)))
        .map(|(_, r, _)| geom::normal(r))
        .collect();
    Targets::from(
        doc.screen.canvas(),
        &others,
        (&doc.extras.guides_x, &doc.extras.guides_y),
    )
}

fn update(app: &Shared, ui: &Ui, start: (f64, f64), off: (f64, f64), mods: gdk::ModifierType) {
    let mut a = app.borrow_mut();
    let Some(drag) = a.drag.clone() else { return };
    let s = scale_now(&a, ui);
    let (dx, dy) = (off.0 / s, off.1 / s);
    let far_enough = off.0.hypot(off.1) >= SLOP;
    // Ctrl held while dragging: no snapping at all.
    let free = mods.contains(gdk::ModifierType::CONTROL_MASK);
    let Some(doc) = a.doc.as_ref() else { return };
    let snapping = Snapping {
        grid: (doc.extras.grid.snap && !free).then_some(doc.extras.grid.size),
        items: doc.extras.snap_items && !free,
        reach: REACH / s,
    };
    match drag {
        Drag::Move {
            orig, group, started, ..
        } => {
            if !started && !far_enough {
                return;
            }
            let moving: Vec<ItemPath> = orig.iter().map(|(p, _)| p.clone()).collect();
            let t = targets(&a, &moving);
            let snapped = edit::snap_move(group, dx, dy, &t, snapping);
            let (mx, my) = (snapped.dx.round() as i32, snapped.dy.round() as i32);
            let what = if orig.len() == 1 {
                "Move".to_string()
            } else {
                format!("Move {} items", orig.len())
            };
            let put = |screen: &mut thea_screen::types::Screen| {
                for (p, item) in &orig {
                    if let Some(slot) = tree::item_mut(screen, p) {
                        let mut moved = item.clone();
                        edit::move_item(&mut moved, mx, my);
                        *slot = moved;
                    }
                }
            };
            let Some(doc) = a.doc.as_mut() else { return };
            // A step is kept from the first frame that changes something.
            let started = if started {
                doc.change_more(put);
                true
            } else {
                doc.change(&what, put)
            };
            a.lines = (snapped.lines_x, snapped.lines_y);
            // Where the first of them would snap, shown in its box.
            a.hint = None;
            if !free
                && let Some(doc) = a.doc.as_ref()
                && let Some((p, _)) = orig.first()
                && let Some(item) = tree::item(&doc.screen, p)
                && let Some(now) = geom::bounds(item)
            {
                a.hint =
                    thea_build::snap::target(&doc.extras.boxes, &doc.screen, &a.samples, item, now, &moving);
            }
            a.drag = Some(Drag::Move {
                orig,
                group,
                started,
                free,
            });
            a.generation += 1;
        }
        Drag::BoxMove {
            index,
            orig,
            members,
            started,
        } => {
            if !started && !far_enough {
                return;
            }
            let mut to = (
                (f64::from(orig.rect.0) + dx).round(),
                (f64::from(orig.rect.1) + dy).round(),
            );
            if let Some(g) = snapping.grid {
                to = (edit::to_grid(to.0, g), edit::to_grid(to.1, g));
            }
            let to = (to.0 as i32, to.1 as i32);
            let Some(doc) = a.doc.as_mut() else { return };
            let put = |screen: &mut thea_screen::types::Screen, boxes: &mut Vec<SnapBox>| {
                super::boxes::put_moved(screen, boxes, index, &orig, &members, to);
            };
            let started = if started {
                doc.change_all_more(put);
                true
            } else {
                doc.change_all("Move a snap box", put)
            };
            a.drag = Some(Drag::BoxMove {
                index,
                orig,
                members,
                started,
            });
            a.generation += 1;
        }
        Drag::BoxResize {
            index,
            handle,
            orig,
            members,
            started,
        } => {
            if !started && !far_enough {
                return;
            }
            let mut r = edit::resize(orig.rect, handle, dx, dy, edit::Resize::default());
            if let Some(g) = snapping.grid {
                let x0 = edit::to_grid(f64::from(r.0), g) as i32;
                let y0 = edit::to_grid(f64::from(r.1), g) as i32;
                let x1 = edit::to_grid(f64::from(r.0 + r.2), g) as i32;
                let y1 = edit::to_grid(f64::from(r.1 + r.3), g) as i32;
                r = (x0, y0, (x1 - x0).max(g as i32), (y1 - y0).max(g as i32));
            }
            let to = SnapBox {
                rect: geom::normal(r),
                ..orig.clone()
            };
            let Some(doc) = a.doc.as_mut() else { return };
            let put = |screen: &mut thea_screen::types::Screen, boxes: &mut Vec<SnapBox>| {
                super::boxes::put_resized(screen, boxes, index, &orig, &members, to);
            };
            let started = if started {
                doc.change_all_more(put);
                true
            } else {
                doc.change_all("Resize a snap box", put)
            };
            a.drag = Some(Drag::BoxResize {
                index,
                handle,
                orig,
                members,
                started,
            });
            a.generation += 1;
        }
        Drag::Resize {
            handle,
            orig,
            group,
            started,
        } => {
            if !started && !far_enough {
                return;
            }
            let how = Resize {
                keep_shape: mods.contains(gdk::ModifierType::SHIFT_MASK),
                from_center: mods.contains(gdk::ModifierType::ALT_MASK),
            };
            let sized = edit::resize(group, handle, dx, dy, how);
            // Snapping the edges would break a kept shape or a centered resize.
            let (to, lx, ly) = if how.keep_shape || how.from_center {
                (sized, Vec::new(), Vec::new())
            } else {
                let moving: Vec<ItemPath> = orig.iter().map(|(p, _)| p.clone()).collect();
                edit::snap_resize(sized, handle, &targets(&a, &moving), snapping)
            };
            let what = if orig.len() == 1 {
                "Resize".to_string()
            } else {
                format!("Resize {} items", orig.len())
            };
            let put = |screen: &mut thea_screen::types::Screen| {
                for (p, item) in &orig {
                    let Some(from) = geom::bounds(item) else { continue };
                    let into = edit::scaled(geom::normal(from), group, to);
                    if let Some(slot) = tree::item_mut(screen, p) {
                        let mut sized = item.clone();
                        edit::fit_item(&mut sized, geom::normal(from), into);
                        *slot = sized;
                    }
                }
            };
            let Some(doc) = a.doc.as_mut() else { return };
            // A step is kept from the first frame that changes something.
            let started = if started {
                doc.change_more(put);
                true
            } else {
                doc.change(&what, put)
            };
            a.lines = (lx, ly);
            a.drag = Some(Drag::Resize {
                handle,
                orig,
                group,
                started,
            });
            a.generation += 1;
        }
        Drag::Point {
            path,
            index,
            from,
            started,
        } => {
            if !started && !far_enough {
                return;
            }
            let was = from;
            let mut to = (f64::from(was.0) + dx, f64::from(was.1) + dy);
            if let Some(g) = snapping.grid {
                to = (edit::to_grid(to.0, g), edit::to_grid(to.1, g));
            }
            let to = (to.0.round() as i32, to.1.round() as i32);
            let put = |screen: &mut thea_screen::types::Screen| {
                if let Some(item) = tree::item_mut(screen, &path) {
                    edit::set_point(item, index, to);
                }
            };
            let Some(doc) = a.doc.as_mut() else { return };
            let started = if started {
                doc.change_more(put);
                true
            } else {
                doc.change("Move a point", put)
            };
            a.drag = Some(Drag::Point {
                path,
                index,
                from,
                started,
            });
            a.generation += 1;
        }
        Drag::Draw { from, .. } => {
            if a.band.is_none() && !far_enough {
                return;
            }
            let at = to_canvas(&a, ui, start.0 + off.0, start.1 + off.1);
            let to = match snapping.grid {
                Some(g) => (edit::to_grid(at.0, g), edit::to_grid(at.1, g)),
                None => at,
            };
            let (x0, y0) = (from.0.min(to.0), from.1.min(to.1));
            let (x1, y1) = (from.0.max(to.0), from.1.max(to.1));
            a.band = Some((
                x0.round() as i32,
                y0.round() as i32,
                (x1 - x0).round() as i32,
                (y1 - y0).round() as i32,
            ));
        }
        Drag::Band { from, .. } => {
            if a.band.is_none() && !far_enough {
                return;
            }
            let to = to_canvas(&a, ui, start.0 + off.0, start.1 + off.1);
            let (x0, y0) = (from.0.min(to.0), from.1.min(to.1));
            let (x1, y1) = (from.0.max(to.0), from.1.max(to.1));
            a.band = Some((x0 as i32, y0 as i32, (x1 - x0) as i32, (y1 - y0) as i32));
        }
        Drag::Guide { across, index } => {
            let at = to_canvas(&a, ui, start.0 + off.0, start.1 + off.1);
            let v = if across { at.1 } else { at.0 };
            let v = match snapping.grid {
                Some(g) => edit::to_grid(v, g),
                None => v,
            }
            .round() as i32;
            let Some(doc) = a.doc.as_mut() else { return };
            let list = if across {
                &mut doc.extras.guides_y
            } else {
                &mut doc.extras.guides_x
            };
            let index = match index {
                Some(i) if i < list.len() => {
                    list[i] = v;
                    i
                }
                _ => {
                    list.push(v);
                    list.len() - 1
                }
            };
            doc.dirty = true;
            a.drag = Some(Drag::Guide {
                across,
                index: Some(index),
            });
            ui.status.set_text(&format!(
                "Guide {} at {v}. Drag it back onto the ruler to remove it.",
                if across { "across" } else { "down" }
            ));
        }
    }
    drop(a);
    show_selection(app, ui);
    ui.canvas.queue_draw();
}

fn end(app: &Shared, ui: &Ui, start: (f64, f64), off: (f64, f64)) {
    let drag = app.borrow_mut().drag.take();
    let mut changed = false;
    let mut new = None;
    match drag {
        Some(Drag::Draw { tool, from }) => {
            // Dragged out, or a click: the tool's usual size from there.
            let drawn = app.borrow_mut().band.take().filter(|b| b.2 >= 2 && b.3 >= 2);
            let (w, h) = tool.usual_size();
            // Placed by a click: its usual size, kept on the canvas.
            let (cw, ch) = app
                .borrow()
                .doc
                .as_ref()
                .map_or((1920, 1080), |d| d.screen.canvas());
            let rect = drawn.unwrap_or((
                edit::keep_on(from.0.round() as i32, w, cw),
                edit::keep_on(from.1.round() as i32, h, ch),
                w,
                h,
            ));
            // Which way it was dragged: a line goes the way the pointer went.
            let right = f64::from(rect.0) >= from.0 - 1.0;
            let down = f64::from(rect.1) >= from.1 - 1.0;
            new = Some((tool, rect, drawn.is_some() && right == down));
        }
        Some(Drag::Band { adding, under, .. }) => {
            let mut a = app.borrow_mut();
            let band = a.band.take();
            if band.is_none()
                && let Some(under) = under
            {
                // Only a click: the background itself.
                if !a.selection.contains(&under) {
                    a.selection.push(under);
                }
            }
            if let (Some(band), Some(doc)) = (band, a.doc.as_ref()) {
                let inside: Vec<ItemPath> = geom::placed(&doc.screen, &a.samples)
                    .into_iter()
                    .filter(|(p, r, shows)| {
                        *shows
                            && edit::touches(geom::normal(*r), band)
                            && !covers_canvas(&a, p)
                            && !doc.untouchable(p)
                    })
                    .map(|(p, ..)| p)
                    .collect();
                if !adding {
                    a.selection.clear();
                }
                for p in inside {
                    if !a.selection.contains(&p) {
                        a.selection.push(p);
                    }
                }
            }
        }
        Some(Drag::Guide {
            across,
            index: Some(i),
        }) => {
            changed = true;
            // Dropped back on its ruler (or off the canvas): gone.
            let (x, y) = (start.0 + off.0, start.1 + off.1);
            let (vx, vy) = in_view(ui, x, y);
            let off_canvas = if across { vy < PAD } else { vx < PAD };
            if off_canvas {
                let mut a = app.borrow_mut();
                if let Some(doc) = a.doc.as_mut() {
                    let list = if across {
                        &mut doc.extras.guides_y
                    } else {
                        &mut doc.extras.guides_x
                    };
                    if i < list.len() {
                        list.remove(i);
                    }
                }
                drop(a);
                say(ui, Ok("Guide removed.".into()));
            }
        }
        Some(Drag::Move {
            started: true,
            free,
            orig,
            ..
        }) => {
            changed = true;
            // Dropped in a snap box: into its cell.
            if !free {
                let mut a = app.borrow_mut();
                let paths: Vec<ItemPath> = orig.into_iter().map(|(p, _)| p).collect();
                let super::App { doc, samples, .. } = &mut *a;
                let mut full = 0;
                if let Some(doc) = doc.as_mut() {
                    let boxes = doc.extras.boxes.clone();
                    doc.change_more(|screen| {
                        full = super::boxes::snap_items(screen, &boxes, samples, &paths);
                    });
                }
                a.generation += 1;
                drop(a);
                if full > 0 {
                    say(
                        ui,
                        Ok("That snap box is full, so it stays where you dropped it. Make the box bigger, or split it into more cells (double-click its tab).".into()),
                    );
                }
            }
        }
        Some(
            Drag::Resize { started: true, .. }
            | Drag::Point { started: true, .. }
            | Drag::BoxMove { started: true, .. }
            | Drag::BoxResize { started: true, .. },
        ) => changed = true,
        _ => {}
    }
    {
        let mut a = app.borrow_mut();
        a.lines = (Vec::new(), Vec::new());
        a.band = None;
        a.hint = None;
    }
    if changed {
        refresh(app, ui);
    } else {
        sync_item_list(app, ui);
        show_selection(app, ui);
        ui.canvas.queue_draw();
    }
    match new {
        Some((Tool::SnapBox, rect, _)) => {
            super::tools::set_tool(app, ui, None);
            super::boxes::add(app, ui, rect);
        }
        Some((tool, rect, falling)) => super::tools::draw(app, ui, tool, rect, falling),
        None => {}
    }
}

/// Moves the selection by whole units, as one undo step.
fn nudge(app: &Shared, ui: &Ui, dx: i32, dy: i32) {
    {
        let mut a = app.borrow_mut();
        let sel = movable(&a);
        let Some(doc) = a.doc.as_mut() else { return };
        if sel.is_empty() {
            return;
        }
        // A run of nudges to the same items is one undo step (#117 C11).
        let by = format!("nudge{sel:?}");
        doc.change_joining("Nudge", &by, |screen| {
            for p in &sel {
                if let Some(item) = tree::item_mut(screen, p) {
                    edit::move_item(item, dx, dy);
                }
            }
        });
        a.generation += 1;
    }
    refresh(app, ui);
}

/// Deletes the selected items.
pub fn delete(app: &Shared, ui: &Ui) {
    let n = {
        let mut a = app.borrow_mut();
        let mut sel = a.selection.clone();
        // From the last, so the places of the others stay right; an item
        // inside a group deleted too goes with the group.
        sel.sort();
        sel.dedup();
        let keep: Vec<ItemPath> = sel
            .iter()
            .filter(|p| !sel.iter().any(|q| q != *p && p.within(q)))
            .cloned()
            .collect();
        let Some(doc) = a.doc.as_mut() else { return };
        // A locked item is safe from Delete (and Cut) too.
        let locked = keep.iter().filter(|p| doc.locked(p)).count();
        let keep: Vec<ItemPath> = keep.into_iter().filter(|p| !doc.locked(p)).collect();
        if keep.is_empty() {
            drop(a);
            if locked > 0 {
                say(
                    ui,
                    Err(if locked == 1 {
                        "That item is locked: unlock it in Items (the padlock) to delete it.".into()
                    } else {
                        "Those items are locked: unlock them in Items (the padlock) to delete them.".into()
                    }),
                );
            }
            return;
        }
        let what = if keep.len() == 1 {
            "Delete".to_string()
        } else {
            format!("Delete {} items", keep.len())
        };
        doc.change(&what, |screen| {
            for p in keep.iter().rev() {
                let Some(last) = p.last() else { continue };
                if let Some(list) = tree::list_of_mut(screen, p)
                    && last.index < list.len()
                {
                    list.remove(last.index);
                }
            }
        });
        a.selection.clear();
        a.generation += 1;
        (keep.len(), locked)
    };
    let (n, locked) = n;
    refresh(app, ui);
    say(
        ui,
        Ok(format!(
            "Deleted {}{}. Ctrl+Z brings it back.",
            if n == 1 {
                "1 item".into()
            } else {
                format!("{n} items")
            },
            match locked {
                0 => String::new(),
                1 => " (the locked one stays)".into(),
                l => format!(" (the {l} locked ones stay)"),
            }
        )),
    );
}

/// Selects the next (or previous) item with a place on the canvas.
fn step(app: &Shared, ui: &Ui, back: bool) {
    {
        let mut a = app.borrow_mut();
        let Some(doc) = &a.doc else { return };
        let all: Vec<ItemPath> = geom::placed(&doc.screen, &a.samples)
            .into_iter()
            // Faded items too (they can be clicked); not those hidden or
            // locked, which clicks leave alone too.
            .filter(|(p, ..)| !doc.untouchable(p))
            .map(|(p, ..)| p)
            .collect();
        if all.is_empty() {
            return;
        }
        let at = a.selection.last().and_then(|s| all.iter().position(|p| p == s));
        let n = all.len();
        let next = match (at, back) {
            (None, false) => 0,
            (None, true) => n - 1,
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
        };
        a.selection = vec![all[next].clone()];
    }
    sync_item_list(app, ui);
    show_selection(app, ui);
    ui.canvas.queue_draw();
}

fn select_all(app: &Shared, ui: &Ui) {
    {
        let mut a = app.borrow_mut();
        let Some(doc) = &a.doc else { return };
        a.selection = geom::placed(&doc.screen, &a.samples)
            .into_iter()
            // Faded items too (they can be clicked); not those hidden or
            // locked, which clicks leave alone too.
            .filter(|(p, ..)| !doc.untouchable(p))
            .map(|(p, ..)| p)
            .collect();
    }
    sync_item_list(app, ui);
    show_selection(app, ui);
    ui.canvas.queue_draw();
}

/// Runs one of the window's actions (menus.rs), if it can be used now.
pub fn act(ui: &Ui, name: &str) {
    let (name, arg) = match name.split_once("::") {
        Some((n, a)) => (n, Some(a.to_variant())),
        None => (name, None),
    };
    if ui.window.lookup_action(name).is_some_and(|a| a.is_enabled()) {
        gtk::prelude::ActionGroupExt::activate_action(&ui.window, name, arg.as_ref());
    }
}

pub fn keys(app: &Shared, ui: &Ui) {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        // Letting go of space ends panning with the left button.
        let (app, ui2) = (app.clone(), ui.clone());
        keys.connect_key_released(move |_, key, _, _| {
            if key == gdk::Key::space && std::mem::take(&mut app.borrow_mut().space) {
                ui2.canvas.set_cursor_from_name(None);
            }
        });
    }
    let (app, ui2) = (app.clone(), ui.clone());
    keys.connect_key_pressed(move |_, key, _, mods| {
        let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
        let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
        // Typing in a box keeps its own keys.
        if GtkWindowExt::focus(&ui2.window).is_some_and(|f| {
            // A box left behind in a closed popover is not typing.
            f.is_mapped() && (f.is::<gtk::Text>() || f.is::<gtk::TextView>() || f.is::<gtk::SpinButton>())
        }) {
            return glib::Propagation::Proceed;
        }
        // The canvas is the window's focus (has_focus would also want the
        // window active, which it may not be just after a dialog closes).
        let on_canvas = ui2.canvas.is_focus();
        let grid = app
            .borrow()
            .doc
            .as_ref()
            .map_or(10, |d| d.extras.grid.size.max(1) as i32);
        let by = if shift { grid } else { 1 };
        match (key, ctrl, shift) {
            (gdk::Key::z | gdk::Key::Z, true, false) => undo(&app, &ui2, true),
            (gdk::Key::z | gdk::Key::Z, true, true) | (gdk::Key::y | gdk::Key::Y, true, _) => {
                undo(&app, &ui2, false)
            }
            (gdk::Key::s | gdk::Key::S, true, _) => save_draft(&app, &ui2, false),
            (gdk::Key::a | gdk::Key::A, true, _) if on_canvas => select_all(&app, &ui2),
            (gdk::Key::c | gdk::Key::C, true, false) => act(&ui2, "copy"),
            (gdk::Key::x | gdk::Key::X, true, false) => act(&ui2, "cut"),
            (gdk::Key::v | gdk::Key::V, true, false) => act(&ui2, "paste"),
            (gdk::Key::d | gdk::Key::D, true, false) => act(&ui2, "duplicate"),
            (gdk::Key::g | gdk::Key::G, true, false) => act(&ui2, "group"),
            (gdk::Key::bracketright | gdk::Key::braceright, true, false) => act(&ui2, "stack::forward"),
            (gdk::Key::bracketleft | gdk::Key::braceleft, true, false) => act(&ui2, "stack::backward"),
            (gdk::Key::bracketright | gdk::Key::braceright, true, true) => act(&ui2, "stack::front"),
            (gdk::Key::bracketleft | gdk::Key::braceleft, true, true) => act(&ui2, "stack::back"),
            (gdk::Key::Escape, false, _) => {
                if super::seeing::stop_trying(&ui2) || super::checking::stop_tab_order(&app, &ui2) {
                    return glib::Propagation::Stop;
                }
                if app.borrow().tool.is_some() {
                    super::tools::set_tool(&app, &ui2, None);
                    say(&ui2, Ok("Back to the pointer.".into()));
                    return glib::Propagation::Stop;
                }
                app.borrow_mut().selection.clear();
                app.borrow_mut().boxsel = None;
                sync_item_list(&app, &ui2);
                show_selection(&app, &ui2);
                ui2.canvas.queue_draw();
            }
            (gdk::Key::Delete | gdk::Key::BackSpace, false, _) if on_canvas => {
                let chosen = app.borrow().boxsel;
                match chosen {
                    Some(i) => super::boxes::remove(&app, &ui2, i),
                    None => delete(&app, &ui2),
                }
            }
            (gdk::Key::Left, false, _) if on_canvas => nudge(&app, &ui2, -by, 0),
            (gdk::Key::Right, false, _) if on_canvas => nudge(&app, &ui2, by, 0),
            (gdk::Key::Up, false, _) if on_canvas => nudge(&app, &ui2, 0, -by),
            (gdk::Key::Down, false, _) if on_canvas => nudge(&app, &ui2, 0, by),
            (gdk::Key::Tab, false, false) if on_canvas => step(&app, &ui2, false),
            (gdk::Key::ISO_Left_Tab | gdk::Key::Tab, false, true) if on_canvas => step(&app, &ui2, true),
            (gdk::Key::space, false, _) if on_canvas => {
                if !std::mem::replace(&mut app.borrow_mut().space, true) {
                    ui2.canvas.set_cursor_from_name(Some("grab"));
                }
            }
            (gdk::Key::_0, true, _) => super::set_zoom(&app, &ui2, 0.0),
            (gdk::Key::_1, true, _) => super::set_zoom(&app, &ui2, 1.0),
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    });
    ui.window.add_controller(keys);
}

/// The Grid menu: show it, its size, and what dragging snaps to.
pub fn grid_menu(app: &Shared, ui: &Ui) -> gtk::MenuButton {
    let show = gtk::CheckButton::with_label("Show the grid");
    let snap = gtk::CheckButton::with_label("Snap to the grid");
    let items = gtk::CheckButton::with_label("Snap to items, the middle and guides");
    let size = gtk::SpinButton::with_range(2.0, 400.0, 1.0);
    let size_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    size_row.append(&gtk::Label::new(Some("Grid size")));
    size_row.append(&size);
    let hint = gtk::Label::new(Some(
        "Hold Ctrl while dragging to place freely. Drag a guide out of a ruler; drag it back to remove it.",
    ));
    hint.set_wrap(true);
    hint.set_max_width_chars(36);
    hint.set_xalign(0.0);
    hint.add_css_class("dim-label");
    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.set_margin_start(8);
    body.set_margin_end(8);
    body.set_margin_top(8);
    body.set_margin_bottom(8);
    for w in [
        show.upcast_ref::<gtk::Widget>(),
        snap.upcast_ref(),
        items.upcast_ref(),
        size_row.upcast_ref(),
        hint.upcast_ref(),
    ] {
        body.append(w);
    }
    let pop = gtk::Popover::new();
    pop.set_child(Some(&body));
    let button = gtk::MenuButton::builder()
        .icon_name("view-grid-symbolic")
        .popover(&pop)
        .build();
    thea_icons::name_it(&button, "Grid", "The grid, and what moving and resizing snap to");
    {
        // Shown as the open screen has them.
        let (app, show, snap, items, size) = (
            app.clone(),
            show.clone(),
            snap.clone(),
            items.clone(),
            size.clone(),
        );
        pop.connect_show(move |_| {
            // Copied out first: setting a box runs its handler, which
            // borrows the app again.
            let extras = app.borrow().doc.as_ref().map(|d| d.extras.clone());
            if let Some(e) = extras {
                show.set_active(e.grid.show);
                snap.set_active(e.grid.snap);
                items.set_active(e.snap_items);
                size.set_value(f64::from(e.grid.size));
            }
        });
    }
    let set = {
        let (app, ui) = (app.clone(), ui.clone());
        move |f: &dyn Fn(&mut thea_build::doc::Extras)| {
            let changed = app.borrow_mut().doc.as_mut().is_some_and(|d| {
                let before = d.extras.clone();
                f(&mut d.extras);
                d.dirty |= d.extras != before;
                d.extras != before
            });
            if changed {
                refresh(&app, &ui);
            }
        }
    };
    {
        let set = set.clone();
        show.connect_toggled(move |b| set(&|e| e.grid.show = b.is_active()));
    }
    {
        let set = set.clone();
        snap.connect_toggled(move |b| set(&|e| e.grid.snap = b.is_active()));
    }
    {
        let set = set.clone();
        items.connect_toggled(move |b| set(&|e| e.snap_items = b.is_active()));
    }
    size.connect_value_changed(move |b| {
        let v = b.value() as u32;
        set(&|e| e.grid.size = v);
    });
    button
}

/// A double-click on a line or polygon selected alone: on a point, takes it
/// out; on an edge, puts a new point there. Says whether it was one.
fn points_twice(app: &Shared, ui: &Ui, x: f64, y: f64) -> bool {
    let (what, done) = {
        let mut a = app.borrow_mut();
        let Some((path, _)) = point_item(&a) else {
            return false;
        };
        let on_point = point_at(&a, ui, x, y).map(|(_, i)| i);
        let at = to_canvas(&a, ui, x, y);
        let reach = HANDLE / scale_now(&a, ui);
        let Some(doc) = a.doc.as_mut() else { return false };
        let mut done = false;
        let what = if let Some(i) = on_point {
            doc.change("Remove a point", |s| {
                if let Some(item) = tree::item_mut(s, &path) {
                    done = edit::remove_point(item, i);
                }
            });
            if done {
                a.took_point = Some(std::time::Instant::now());
                "Point removed"
            } else {
                "It needs the points it has"
            }
        } else {
            doc.change("Add a point", |s| {
                if let Some(item) = tree::item_mut(s, &path) {
                    done = edit::insert_point(item, at, reach).is_some();
                }
            });
            if !done {
                return false;
            }
            "Point added"
        };
        if done {
            a.generation += 1;
        }
        (what, done)
    };
    refresh(app, ui);
    say(
        ui,
        if done {
            Ok(format!("{what}. Ctrl+Z takes it back."))
        } else {
            Err(format!("{what}: a line keeps two, a polygon three."))
        },
    );
    true
}

/// Reads what was dropped on the canvas, in the order the builder prefers.
async fn read_drop(app: &Shared, ui: &Ui, drop: &gdk::Drop, at: (f64, f64)) -> bool {
    let formats = drop.formats();
    if formats.contain_mime_type("text/html")
        && let Ok((stream, _)) = drop.read_future(&["text/html"], glib::Priority::DEFAULT).await
        && let Some(bytes) = read_all(&stream).await
        && super::tools::dropped_html(app, ui, &bytes, at)
    {
        return true;
    }
    let can = formats.union_deserialize_types();
    for ty in [
        gdk::FileList::static_type(),
        glib::Type::STRING,
        gdk::Texture::static_type(),
    ] {
        if can.contains_type(ty)
            && let Ok(value) = drop.read_value_future(ty, glib::Priority::DEFAULT).await
        {
            return super::tools::dropped(app, ui, &value, at);
        }
    }
    false
}

/// All of a stream, up to 4 MiB (a browser's HTML for one picture is small).
async fn read_all(stream: &gio::InputStream) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let chunk = stream
            .read_bytes_future(64 * 1024, glib::Priority::DEFAULT)
            .await
            .ok()?;
        if chunk.is_empty() || out.len() > 4 * 1024 * 1024 {
            return Some(out);
        }
        out.extend_from_slice(&chunk);
    }
}
