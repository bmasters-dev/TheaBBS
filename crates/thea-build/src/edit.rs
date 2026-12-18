//! Moving and resizing on the canvas (plan-m10.md 10.3): the grab handles,
//! snapping to the grid, to other items and to guides, and what a move or a
//! new size does to each kind of item. All in canvas units.

use thea_screen::types::{Item, Point, Rect};

/// One of the eight grab handles round a selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handle {
    N,
    NE,
    E,
    SE,
    S,
    SW,
    W,
    NW,
}

impl Handle {
    pub const ALL: [Handle; 8] = [
        Handle::NW,
        Handle::N,
        Handle::NE,
        Handle::E,
        Handle::SE,
        Handle::S,
        Handle::SW,
        Handle::W,
    ];

    /// Where it sits on a box, as fractions of its width and height.
    pub fn at(self) -> (f64, f64) {
        match self {
            Handle::NW => (0.0, 0.0),
            Handle::N => (0.5, 0.0),
            Handle::NE => (1.0, 0.0),
            Handle::E => (1.0, 0.5),
            Handle::SE => (1.0, 1.0),
            Handle::S => (0.5, 1.0),
            Handle::SW => (0.0, 1.0),
            Handle::W => (0.0, 0.5),
        }
    }

    /// Which edges it moves: (left, top, right, bottom).
    fn edges(self) -> (bool, bool, bool, bool) {
        let (fx, fy) = self.at();
        (fx == 0.0, fy == 0.0, fx == 1.0, fy == 1.0)
    }

    /// The mouse pointer's name over it (CSS cursor names).
    pub fn cursor(self) -> &'static str {
        match self {
            Handle::N | Handle::S => "ns-resize",
            Handle::E | Handle::W => "ew-resize",
            Handle::NE | Handle::SW => "nesw-resize",
            Handle::NW | Handle::SE => "nwse-resize",
        }
    }
}

/// How a resize goes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Resize {
    /// Keep the box's shape (Shift; a picture's proportions).
    pub keep_shape: bool,
    /// Grow and shrink round the middle (Alt).
    pub from_center: bool,
}

/// `r` resized by dragging `handle` by `(dx, dy)`. Never smaller than one
/// unit; dragged past the opposite edge, it stops there.
pub fn resize(r: Rect, handle: Handle, dx: f64, dy: f64, how: Resize) -> Rect {
    let (l, t, rr, b) = handle.edges();
    let (x0, y0) = (f64::from(r.0), f64::from(r.1));
    let (x1, y1) = (x0 + f64::from(r.2), y0 + f64::from(r.3));
    let (mut nx0, mut ny0, mut nx1, mut ny1) = (x0, y0, x1, y1);
    if l {
        nx0 += dx;
    }
    if rr {
        nx1 += dx;
    }
    if t {
        ny0 += dy;
    }
    if b {
        ny1 += dy;
    }
    if how.from_center {
        if l {
            nx1 -= dx;
        }
        if rr {
            nx0 -= dx;
        }
        if t {
            ny1 -= dy;
        }
        if b {
            ny0 -= dy;
        }
    }
    if how.keep_shape && r.2 != 0 && r.3 != 0 {
        let ratio = f64::from(r.2) / f64::from(r.3);
        let (w, h) = (nx1 - nx0, ny1 - ny0);
        // A side handle sets one side; a corner the larger change.
        let by_width = match handle {
            Handle::E | Handle::W => true,
            Handle::N | Handle::S => false,
            _ => (w / f64::from(r.2)).abs() >= (h / f64::from(r.3)).abs(),
        };
        let (w, h) = if by_width { (w, w / ratio) } else { (h * ratio, h) };
        // The handle's opposite corner (or the middle) stays put.
        let (cx, cy) = ((nx0 + nx1) / 2.0, (ny0 + ny1) / 2.0);
        if how.from_center || (!l && !rr) {
            nx0 = cx - w / 2.0;
            nx1 = cx + w / 2.0;
        } else if l {
            nx0 = nx1 - w;
        } else {
            nx1 = nx0 + w;
        }
        if how.from_center || (!t && !b) {
            ny0 = cy - h / 2.0;
            ny1 = cy + h / 2.0;
        } else if t {
            ny0 = ny1 - h;
        } else {
            ny1 = ny0 + h;
        }
    }
    // Not past the opposite edge, and at least one unit.
    let (nx0, nx1) = if l && !how.from_center {
        (nx0.min(nx1 - 1.0), nx1)
    } else {
        (nx0, nx1.max(nx0 + 1.0))
    };
    let (ny0, ny1) = if t && !how.from_center {
        (ny0.min(ny1 - 1.0), ny1)
    } else {
        (ny0, ny1.max(ny0 + 1.0))
    };
    let (x, y) = (nx0.round() as i32, ny0.round() as i32);
    (
        x,
        y,
        (nx1.round() as i32 - x).max(1),
        (ny1.round() as i32 - y).max(1),
    )
}

/// `v` to the nearest multiple of `grid`.
/// Where something `size` long starting at `at` keeps on a canvas
/// `canvas` long (at its start if it is longer than the canvas).
pub fn keep_on(at: i32, size: i32, canvas: u32) -> i32 {
    let canvas = canvas as i32;
    at.min(canvas - size).max(0)
}

pub fn to_grid(v: f64, grid: u32) -> f64 {
    if grid == 0 {
        return v;
    }
    let g = f64::from(grid);
    (v / g).round() * g
}

/// What a moving or resizing box snaps to.
#[derive(Debug, Clone, Default)]
pub struct Targets {
    /// Lines across: x positions (other items' edges and middles, the
    /// canvas's middle and edges, guides).
    pub xs: Vec<f64>,
    /// Lines down: y positions.
    pub ys: Vec<f64>,
}

impl Targets {
    /// The canvas's edges and middle, and the edges and middles of `others`.
    pub fn from(canvas: (u32, u32), others: &[Rect], guides: (&[i32], &[i32])) -> Targets {
        let (w, h) = (f64::from(canvas.0), f64::from(canvas.1));
        let mut xs = vec![0.0, w / 2.0, w];
        let mut ys = vec![0.0, h / 2.0, h];
        for r in others {
            let (x, y, rw, rh) = (f64::from(r.0), f64::from(r.1), f64::from(r.2), f64::from(r.3));
            xs.extend([x, x + rw / 2.0, x + rw]);
            ys.extend([y, y + rh / 2.0, y + rh]);
        }
        xs.extend(guides.0.iter().map(|g| f64::from(*g)));
        ys.extend(guides.1.iter().map(|g| f64::from(*g)));
        Targets { xs, ys }
    }
}

/// How snapping goes for one move.
#[derive(Debug, Clone, Copy)]
pub struct Snapping {
    /// The grid's size, if snapping to it.
    pub grid: Option<u32>,
    /// To other items, the canvas and guides.
    pub items: bool,
    /// How near (in canvas units) a line pulls.
    pub reach: f64,
}

/// Where a move ends after snapping, and the lines it lined up with (to
/// show while dragging).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapped {
    pub dx: f64,
    pub dy: f64,
    pub lines_x: Vec<f64>,
    pub lines_y: Vec<f64>,
}

/// Snaps a box `r` moved by `(dx, dy)`: its left, middle or right to the
/// nearest line in reach (and the same down), else its corner to the grid.
pub fn snap_move(r: Rect, dx: f64, dy: f64, targets: &Targets, how: Snapping) -> Snapped {
    let (x, y, w, h) = (
        f64::from(r.0) + dx,
        f64::from(r.1) + dy,
        f64::from(r.2),
        f64::from(r.3),
    );
    let (sx, lx) = snap_axis([x, x + w / 2.0, x + w], &targets.xs, how, x);
    let (sy, ly) = snap_axis([y, y + h / 2.0, y + h], &targets.ys, how, y);
    Snapped {
        dx: dx + sx,
        dy: dy + sy,
        lines_x: lx,
        lines_y: ly,
    }
}

/// The shift that lines one of `edges` up with a line in reach (lines
/// shown), else puts `corner` on the grid.
fn snap_axis(edges: [f64; 3], lines: &[f64], how: Snapping, corner: f64) -> (f64, Vec<f64>) {
    if how.items {
        let best = edges
            .iter()
            .flat_map(|e| lines.iter().map(move |l| l - e))
            .filter(|d| d.abs() <= how.reach)
            .min_by(|a, b| a.abs().total_cmp(&b.abs()));
        if let Some(shift) = best {
            let shown: Vec<f64> = lines
                .iter()
                .copied()
                .filter(|l| edges.iter().any(|e| (e + shift - l).abs() < 0.5))
                .collect();
            return (shift, shown);
        }
    }
    match how.grid {
        Some(g) => (to_grid(corner, g) - corner, Vec::new()),
        None => (0.0, Vec::new()),
    }
}

/// Snaps the edges a resize moves: each to a line in reach, else to the
/// grid. Returns the box and the lines it lined up with.
pub fn snap_resize(r: Rect, handle: Handle, targets: &Targets, how: Snapping) -> (Rect, Vec<f64>, Vec<f64>) {
    let (l, t, rr, b) = handle.edges();
    let (mut x0, mut y0) = (f64::from(r.0), f64::from(r.1));
    let (mut x1, mut y1) = (x0 + f64::from(r.2), y0 + f64::from(r.3));
    let (mut lx, mut ly) = (Vec::new(), Vec::new());
    let one = |v: &mut f64, lines: &[f64], shown: &mut Vec<f64>| {
        let (s, mut seen) = snap_axis([*v, *v, *v], lines, how, *v);
        *v += s;
        shown.append(&mut seen);
    };
    if l {
        one(&mut x0, &targets.xs, &mut lx);
    }
    if rr {
        one(&mut x1, &targets.xs, &mut lx);
    }
    if t {
        one(&mut y0, &targets.ys, &mut ly);
    }
    if b {
        one(&mut y1, &targets.ys, &mut ly);
    }
    let (x, y) = (x0.round() as i32, y0.round() as i32);
    let out = (
        x,
        y,
        (x1.round() as i32 - x).max(1),
        (y1.round() as i32 - y).max(1),
    );
    (out, lx, ly)
}

/// Moves an item by whole units.
pub fn move_item(item: &mut Item, dx: i32, dy: i32) {
    let shift = |p: &mut Point| {
        p.0 += dx;
        p.1 += dy;
    };
    match item {
        Item::Rect { rect, .. }
        | Item::RoundRect { rect, .. }
        | Item::Ellipse { rect, .. }
        | Item::Text { rect, .. }
        | Item::Image { rect, .. }
        | Item::Video { rect, .. }
        | Item::AddOn { rect, .. }
        | Item::Card { rect, .. }
        | Item::Button { rect, .. }
        | Item::Field { rect, .. } => {
            rect.0 += dx;
            rect.1 += dy;
        }
        Item::Arc { rect, start, end, .. }
        | Item::Pie { rect, start, end, .. }
        | Item::Chord { rect, start, end, .. } => {
            rect.0 += dx;
            rect.1 += dy;
            shift(start);
            shift(end);
        }
        Item::Line { points, .. }
        | Item::Polygon { points, .. }
        | Item::Bezier { points, .. }
        | Item::Dots { points, .. } => points.iter_mut().for_each(shift),
        Item::If { then, otherwise, .. } => {
            for i in then.iter_mut().chain(otherwise.iter_mut()) {
                move_item(i, dx, dy);
            }
        }
        Item::Include(_) | Item::Generated { .. } | Item::Sound { .. } => {}
    }
}

/// Fits an item whose box was `from` into the box `to`: a box item takes
/// it as it is, points are stretched to match.
pub fn fit_item(item: &mut Item, from: Rect, to: Rect) {
    let map = |p: &mut Point| {
        let fx = if from.2 == 0 {
            0.0
        } else {
            f64::from(p.0 - from.0) / f64::from(from.2)
        };
        let fy = if from.3 == 0 {
            0.0
        } else {
            f64::from(p.1 - from.1) / f64::from(from.3)
        };
        p.0 = to.0 + (fx * f64::from(to.2)).round() as i32;
        p.1 = to.1 + (fy * f64::from(to.3)).round() as i32;
    };
    match item {
        Item::Rect { rect, .. }
        | Item::RoundRect { rect, .. }
        | Item::Ellipse { rect, .. }
        | Item::Text { rect, .. }
        | Item::Image { rect, .. }
        | Item::Video { rect, .. }
        | Item::AddOn { rect, .. }
        | Item::Card { rect, .. }
        | Item::Button { rect, .. }
        | Item::Field { rect, .. } => *rect = scaled(*rect, from, to),
        Item::Arc { rect, start, end, .. }
        | Item::Pie { rect, start, end, .. }
        | Item::Chord { rect, start, end, .. } => {
            *rect = scaled(*rect, from, to);
            map(start);
            map(end);
        }
        Item::Line { points, .. }
        | Item::Polygon { points, .. }
        | Item::Bezier { points, .. }
        | Item::Dots { points, .. } => points.iter_mut().for_each(map),
        Item::If { then, otherwise, .. } => {
            for i in then.iter_mut().chain(otherwise.iter_mut()) {
                fit_item(i, from, to);
            }
        }
        Item::Include(_) | Item::Generated { .. } | Item::Sound { .. } => {}
    }
}

/// `r`, a part of the box `from`, in the same part of `to`: for resizing
/// several items together.
pub fn scaled(r: Rect, from: Rect, to: Rect) -> Rect {
    if from == to {
        return r;
    }
    let sx = if from.2 == 0 {
        1.0
    } else {
        f64::from(to.2) / f64::from(from.2)
    };
    let sy = if from.3 == 0 {
        1.0
    } else {
        f64::from(to.3) / f64::from(from.3)
    };
    let x = f64::from(to.0) + f64::from(r.0 - from.0) * sx;
    let y = f64::from(to.1) + f64::from(r.1 - from.1) * sy;
    let (x0, y0) = (x.round() as i32, y.round() as i32);
    let x1 = (x + f64::from(r.2) * sx).round() as i32;
    let y1 = (y + f64::from(r.3) * sy).round() as i32;
    (x0, y0, (x1 - x0).max(1), (y1 - y0).max(1))
}

/// Whether two boxes overlap (or touch), for the rubber band.
pub fn touches(a: Rect, b: Rect) -> bool {
    a.0 <= b.0 + b.2 && b.0 <= a.0 + a.2 && a.1 <= b.1 + b.3 && b.1 <= a.1 + a.3
}

/// The points an item is drawn through, for handles of their own: a
/// line's, polygon's or curve's points, or where an arc, pie or chord
/// starts and ends.
pub fn points(item: &Item) -> Option<Vec<Point>> {
    match item {
        Item::Line { points, .. } | Item::Polygon { points, .. } | Item::Bezier { points, .. } => {
            Some(points.clone())
        }
        Item::Arc { start, end, .. } | Item::Pie { start, end, .. } | Item::Chord { start, end, .. } => {
            Some(vec![*start, *end])
        }
        _ => None,
    }
}

/// Moves point `i` to `to`.
pub fn set_point(item: &mut Item, i: usize, to: Point) {
    match item {
        Item::Line { points, .. } | Item::Polygon { points, .. } | Item::Bezier { points, .. } => {
            if let Some(p) = points.get_mut(i) {
                *p = to;
            }
        }
        Item::Arc { start, end, .. } | Item::Pie { start, end, .. } | Item::Chord { start, end, .. } => {
            match i {
                0 => *start = to,
                1 => *end = to,
                _ => {}
            }
        }
        _ => {}
    }
}

/// Takes point `i` out of a line (keeping two) or a polygon (keeping
/// three). Curves and arcs keep theirs. Says whether it did.
pub fn remove_point(item: &mut Item, i: usize) -> bool {
    let (points, least) = match item {
        Item::Line { points, .. } => (points, 2),
        Item::Polygon { points, .. } => (points, 3),
        _ => return false,
    };
    if points.len() <= least || i >= points.len() {
        return false;
    }
    points.remove(i);
    true
}

/// Puts a new point at `at` on the edge of a line or polygon it is within
/// `reach` of; says which point it became.
pub fn insert_point(item: &mut Item, at: (f64, f64), reach: f64) -> Option<usize> {
    let (points, closed) = match item {
        Item::Line { points, .. } => (points, false),
        Item::Polygon { points, .. } => (points, true),
        _ => return None,
    };
    let n = points.len();
    let edges = if closed { n } else { n.saturating_sub(1) };
    let (mut best, mut near) = (None, reach);
    for e in 0..edges {
        let (a, b) = (points[e], points[(e + 1) % n]);
        let d = to_segment(
            at,
            (f64::from(a.0), f64::from(a.1)),
            (f64::from(b.0), f64::from(b.1)),
        );
        if d <= near {
            near = d;
            best = Some(e + 1);
        }
    }
    let i = best?;
    points.insert(i, (at.0.round() as i32, at.1.round() as i32));
    Some(i)
}

/// How far `p` is from the segment `a`–`b`.
fn to_segment(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 == 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
    };
    (p.0 - (a.0 + t * dx)).hypot(p.1 - (a.1 + t * dy))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    const R: Rect = (100, 100, 200, 100);

    #[test]
    fn points_move_come_and_go() {
        let mut line: Item =
            item_of(r##"Line(points: [(0, 0), (100, 0)], pen: Pen(color: "white", width: 2))"##);
        assert_eq!(points(&line).unwrap(), [(0, 0), (100, 0)]);
        set_point(&mut line, 1, (100, 50));
        // A double-click near the edge puts a point there.
        assert_eq!(insert_point(&mut line, (50.0, 26.0), 4.0), Some(1));
        assert_eq!(points(&line).unwrap(), [(0, 0), (50, 26), (100, 50)]);
        assert_eq!(
            insert_point(&mut line, (50.0, 90.0), 4.0),
            None,
            "too far from it"
        );
        assert!(remove_point(&mut line, 1));
        assert!(!remove_point(&mut line, 0), "a line keeps two points");
        let mut arc = item_of(
            r##"Arc(rect: (0, 0, 10, 10), start: (10, 5), end: (0, 5), pen: Pen(color: "white", width: 1))"##,
        );
        set_point(&mut arc, 1, (5, 0));
        assert_eq!(points(&arc).unwrap(), [(10, 5), (5, 0)]);
        assert!(!remove_point(&mut arc, 0));
    }

    fn item_of(text: &str) -> Item {
        crate::props::from_text(text).unwrap()
    }

    #[test]
    fn each_handle_moves_its_edges() {
        let none = Resize::default();
        assert_eq!(resize(R, Handle::SE, 10.0, 20.0, none), (100, 100, 210, 120));
        assert_eq!(resize(R, Handle::NW, 10.0, 20.0, none), (110, 120, 190, 80));
        assert_eq!(
            resize(R, Handle::N, 50.0, -10.0, none),
            (100, 90, 200, 110),
            "a side handle moves one edge"
        );
        assert_eq!(resize(R, Handle::W, -30.0, 99.0, none), (70, 100, 230, 100));
        // Past the opposite edge it stops, one unit wide.
        assert_eq!(resize(R, Handle::E, -500.0, 0.0, none), (100, 100, 1, 100));
        assert_eq!(resize(R, Handle::W, 500.0, 0.0, none), (299, 100, 1, 100));
    }

    #[test]
    fn shift_keeps_the_shape_and_alt_the_middle() {
        let keep = Resize {
            keep_shape: true,
            from_center: false,
        };
        // 2:1 kept; the corner opposite stays.
        assert_eq!(resize(R, Handle::SE, 100.0, 0.0, keep), (100, 100, 300, 150));
        assert_eq!(resize(R, Handle::NW, -100.0, 0.0, keep), (0, 50, 300, 150));
        // A side handle: the other side follows, round the middle.
        assert_eq!(resize(R, Handle::E, 100.0, 0.0, keep), (100, 75, 300, 150));
        let center = Resize {
            keep_shape: false,
            from_center: true,
        };
        assert_eq!(resize(R, Handle::E, 10.0, 0.0, center), (90, 100, 220, 100));
    }

    #[test]
    fn moves_snap_to_items_then_the_grid() {
        let targets = Targets::from((1920, 1080), &[(400, 300, 100, 50)], (&[], &[]));
        let how = Snapping {
            grid: Some(20),
            items: true,
            reach: 6.0,
        };
        // Left edge 4 units from the other's left: lines up with it.
        let s = snap_move(R, 296.0, 0.0, &targets, how);
        assert_eq!(s.dx, 300.0);
        // Its left meets the other's left, and its middle the other's right.
        assert_eq!(s.lines_x, [400.0, 500.0]);
        // Nothing in reach: the corner goes to the grid.
        let s = snap_move(R, 33.0, 0.0, &targets, how);
        assert_eq!((s.dx, s.lines_x.len()), (40.0, 0));
        // Middles line up too: the canvas's (960).
        let s = snap_move(R, 757.0, 0.0, &targets, how);
        assert_eq!(s.dx, 760.0);
        // Snapping off: as dragged.
        let off = Snapping {
            grid: None,
            items: false,
            reach: 6.0,
        };
        assert_eq!(snap_move(R, 33.0, 7.0, &targets, off).dx, 33.0);
    }

    #[test]
    fn resizes_snap_the_edges_they_move() {
        let targets = Targets::from((1920, 1080), &[], (&[505], &[]));
        let how = Snapping {
            grid: Some(20),
            items: true,
            reach: 6.0,
        };
        let (r, lx, _) = snap_resize((100, 100, 402, 93), Handle::SE, &targets, how);
        assert_eq!(
            r,
            (100, 100, 405, 100),
            "right to the guide at 505, bottom to the grid"
        );
        assert_eq!(lx, [505.0]);
    }

    #[test]
    fn points_and_boxes_move_and_stretch() {
        let mut line: Item = ron::from_str(r#"Line(points: [(0, 0), (100, 50)], pen: (color: "white"))"#)
            .unwrap_or_else(|e| panic!("{e}"));
        move_item(&mut line, 10, 5);
        let Item::Line { points, .. } = &line else {
            panic!()
        };
        assert_eq!(points, &[(10, 5), (110, 55)]);
        fit_item(&mut line, (10, 5, 100, 50), (10, 5, 200, 100));
        let Item::Line { points, .. } = &line else {
            panic!()
        };
        assert_eq!(points, &[(10, 5), (210, 105)]);
        // Two items resized together keep their places in the group.
        assert_eq!(
            scaled((50, 0, 50, 50), (0, 0, 100, 50), (0, 0, 200, 100)),
            (100, 0, 100, 100)
        );
        assert!(touches((0, 0, 10, 10), (10, 10, 5, 5)) && !touches((0, 0, 10, 10), (11, 0, 5, 5)));
    }
}
