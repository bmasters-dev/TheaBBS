//! Where items are on the canvas: their boxes, and which one is under the
//! pointer (plan-m10.md 10.3).

use crate::tree::{ItemPath, List, item, shows};
use thea_expr::Env;
use thea_screen::types::{Item, Point, Rect, Screen};

/// The box an item takes on the canvas, `(x, y, w, h)`; none for groups,
/// includes, generated items and sounds, which have no place of their own.
pub fn bounds(item: &Item) -> Option<Rect> {
    match item {
        Item::Rect { rect, .. }
        | Item::RoundRect { rect, .. }
        | Item::Ellipse { rect, .. }
        | Item::Arc { rect, .. }
        | Item::Pie { rect, .. }
        | Item::Chord { rect, .. }
        | Item::Text { rect, .. }
        | Item::Image { rect, .. }
        | Item::Video { rect, .. }
        | Item::AddOn { rect, .. }
        | Item::Card { rect, .. }
        | Item::Button { rect, .. }
        | Item::Field { rect, .. } => Some(*rect),
        Item::Line { points, .. }
        | Item::Polygon { points, .. }
        | Item::Bezier { points, .. }
        | Item::Dots { points, .. } => around(points),
        Item::If { .. } | Item::Include(_) | Item::Generated { .. } | Item::Sound { .. } => None,
    }
}

/// The box around `points`, at least one unit wide and high.
fn around(points: &[Point]) -> Option<Rect> {
    let (x0, y0) = points
        .iter()
        .fold((i32::MAX, i32::MAX), |(x, y), p| (x.min(p.0), y.min(p.1)));
    let (x1, y1) = points
        .iter()
        .fold((i32::MIN, i32::MIN), |(x, y), p| (x.max(p.0), y.max(p.1)));
    (!points.is_empty()).then(|| (x0, y0, (x1 - x0).max(1), (y1 - y0).max(1)))
}

/// Whether `at` is inside `r`, edges included.
pub fn contains(r: Rect, at: (f64, f64)) -> bool {
    let (x, y, w, h) = (f64::from(r.0), f64::from(r.1), f64::from(r.2), f64::from(r.3));
    // A box drawn right to left has a negative width: either way round.
    let (x0, x1) = if w < 0.0 { (x + w, x) } else { (x, x + w) };
    let (y0, y1) = if h < 0.0 { (y + h, y) } else { (y, y + h) };
    at.0 >= x0 && at.0 <= x1 && at.1 >= y0 && at.1 <= y1
}

/// Every item with a box, in drawing order (first drawn first), with
/// whether it shows for `env`.
pub fn placed(screen: &Screen, env: &dyn Env) -> Vec<(ItemPath, Rect, bool)> {
    let mut out = Vec::new();
    for (i, it) in screen.items.iter().enumerate() {
        walk(screen, it, ItemPath::top(i), env, &mut out);
    }
    out
}

fn walk(screen: &Screen, it: &Item, path: ItemPath, env: &dyn Env, out: &mut Vec<(ItemPath, Rect, bool)>) {
    if let Some(r) = bounds(it) {
        out.push((path.clone(), r, shows(screen, &path, env)));
    }
    if let Item::If { then, otherwise, .. } = it {
        for (j, child) in then.iter().enumerate() {
            walk(screen, child, path.child(List::Then, j), env, out);
        }
        for (j, child) in otherwise.iter().enumerate() {
            walk(screen, child, path.child(List::Else, j), env, out);
        }
    }
}

/// The item under `at` that a click picks: the one drawn last (on top)
/// among those showing, then among the hidden ones when `hidden_too`.
/// `skip` leaves out items the builder hides or locks.
pub fn pick(
    screen: &Screen,
    env: &dyn Env,
    at: (f64, f64),
    hidden_too: bool,
    skip: &dyn Fn(&ItemPath) -> bool,
) -> Option<ItemPath> {
    let all = placed(screen, env);
    let under = |showing: bool| {
        all.iter()
            .rev()
            .find(|(p, r, s)| *s == showing && contains(*r, at) && !skip(p))
            .map(|(p, ..)| p.clone())
    };
    under(true).or_else(|| if hidden_too { under(false) } else { None })
}

/// A gap measured straight across or down: from one box's edge to the
/// next one's (or the canvas's edge), in canvas units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gap {
    pub from: Point,
    pub to: Point,
    pub length: i32,
}

/// The gaps from `r` to the nearest of `others` it faces on each side
/// (left, right, above, below), or to the canvas's edge when none does.
pub fn gaps(r: Rect, others: &[Rect], canvas: (u32, u32)) -> Vec<Gap> {
    let r = normal(r);
    let (left, top, right, bottom) = (r.0, r.1, r.0 + r.2, r.1 + r.3);
    let (cw, ch) = (canvas.0 as i32, canvas.1 as i32);
    let others: Vec<Rect> = others.iter().map(|o| normal(*o)).collect();
    // Where two spans meet, its middle; else the first span's middle.
    let middle = |a0: i32, a1: i32, b0: i32, b1: i32| {
        let (lo, hi) = (a0.max(b0), a1.min(b1));
        if lo < hi { (lo + hi) / 2 } else { (a0 + a1) / 2 }
    };
    let across = |o: &Rect| o.1 < bottom && o.1 + o.3 > top;
    let down = |o: &Rect| o.0 < right && o.0 + o.2 > left;
    let mut out = Vec::new();
    let mut push = |from: Point, to: Point| {
        let length = (to.0 - from.0).abs() + (to.1 - from.1).abs();
        if length > 0 {
            out.push(Gap { from, to, length });
        }
    };
    match others
        .iter()
        .filter(|o| across(o) && o.0 + o.2 <= left)
        .max_by_key(|o| o.0 + o.2)
    {
        Some(o) => push(
            (o.0 + o.2, middle(top, bottom, o.1, o.1 + o.3)),
            (left, middle(top, bottom, o.1, o.1 + o.3)),
        ),
        None => push((0, (top + bottom) / 2), (left, (top + bottom) / 2)),
    }
    match others
        .iter()
        .filter(|o| across(o) && o.0 >= right)
        .min_by_key(|o| o.0)
    {
        Some(o) => push(
            (right, middle(top, bottom, o.1, o.1 + o.3)),
            (o.0, middle(top, bottom, o.1, o.1 + o.3)),
        ),
        None => push((right, (top + bottom) / 2), (cw, (top + bottom) / 2)),
    }
    match others
        .iter()
        .filter(|o| down(o) && o.1 + o.3 <= top)
        .max_by_key(|o| o.1 + o.3)
    {
        Some(o) => push(
            (middle(left, right, o.0, o.0 + o.2), o.1 + o.3),
            (middle(left, right, o.0, o.0 + o.2), top),
        ),
        None => push(((left + right) / 2, 0), ((left + right) / 2, top)),
    }
    match others
        .iter()
        .filter(|o| down(o) && o.1 >= bottom)
        .min_by_key(|o| o.1)
    {
        Some(o) => push(
            (middle(left, right, o.0, o.0 + o.2), bottom),
            (middle(left, right, o.0, o.0 + o.2), o.1),
        ),
        None => push(((left + right) / 2, bottom), ((left + right) / 2, ch)),
    }
    out
}

/// The box around several boxes.
pub fn union(rects: impl IntoIterator<Item = Rect>) -> Option<Rect> {
    rects.into_iter().fold(None, |acc: Option<Rect>, r| {
        let r = normal(r);
        Some(match acc {
            None => r,
            Some(a) => {
                let (x0, y0) = (a.0.min(r.0), a.1.min(r.1));
                let (x1, y1) = ((a.0 + a.2).max(r.0 + r.2), (a.1 + a.3).max(r.1 + r.3));
                (x0, y0, x1 - x0, y1 - y0)
            }
        })
    })
}

/// A box with its width and height made positive.
pub fn normal(r: Rect) -> Rect {
    let (x, w) = if r.2 < 0 { (r.0 + r.2, -r.2) } else { (r.0, r.2) };
    let (y, h) = if r.3 < 0 { (r.1 + r.3, -r.3) } else { (r.1, r.3) };
    (x, y, w, h)
}

/// The boxes of the items at `paths`.
pub fn bounds_of(screen: &Screen, paths: &[ItemPath]) -> Vec<Rect> {
    paths
        .iter()
        .filter_map(|p| item(screen, p).and_then(bounds))
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn gaps_measure_to_the_nearest_faced_box_or_the_edge() {
        let r = (100, 100, 50, 50);
        let others = [
            (10, 120, 40, 10),
            (60, 90, 20, 30),
            (300, 0, 10, 10),
            (110, 200, 10, 10),
        ];
        let g = gaps(r, &others, (400, 300));
        let lengths: Vec<i32> = g.iter().map(|g| g.length).collect();
        // Left: the box at 60..80 (nearer than 10..50); right: nothing it
        // faces, so the edge; up: the edge; down: the box at y 200.
        assert_eq!(lengths, [20, 250, 100, 50]);
        assert_eq!(g[0].from, (80, 110), "level with the part they share");
        // Touching boxes have no gap to show.
        assert_eq!(gaps((0, 0, 400, 300), &[], (400, 300)), []);
    }
    use std::path::Path;
    use thea_screen::samples::Samples;

    fn screen() -> Screen {
        thea_screen::package::parse(
            Path::new("t"),
            r##"(format: 1, background: Solid("#000000"), items: [
                Rect(rect: (0, 0, 200, 200), fill: Solid("#ff0000")),
                If(when: "admin", then: [
                    Button(rect: (50, 50, 100, 30), style: Raised(caption: "&Console"), actions: [Goto("c")]),
                ]),
                Line(points: [(10, 150), (90, 120)], pen: (color: "white")),
                Sound(src: "snd/a.ogg"),
            ])"##,
        )
        .unwrap()
    }

    #[test]
    fn boxes_of_every_kind() {
        let s = screen();
        assert_eq!(bounds(&s.items[0]), Some((0, 0, 200, 200)));
        assert_eq!(bounds(&s.items[2]), Some((10, 120, 80, 30)));
        assert_eq!(bounds(&s.items[1]), None, "a group has no box of its own");
        assert_eq!(bounds(&s.items[3]), None);
    }

    #[test]
    fn a_click_picks_the_top_item_showing() {
        let s = screen();
        let mut env = Samples::default();
        let none = |_: &ItemPath| false;
        // The button is hidden (not admin): the rectangle under it.
        assert_eq!(pick(&s, &env, (60.0, 60.0), false, &none), Some(ItemPath::top(0)));
        // Hidden items come only after every showing one.
        assert_eq!(pick(&s, &env, (60.0, 60.0), true, &none), Some(ItemPath::top(0)));
        env.ticks.insert("admin".into(), true);
        let button = ItemPath::top(1).child(List::Then, 0);
        assert_eq!(pick(&s, &env, (60.0, 60.0), false, &none), Some(button.clone()));
        // Skipped (locked or hidden in the builder): what's under it.
        let skip = |p: &ItemPath| *p == button;
        assert_eq!(pick(&s, &env, (60.0, 60.0), false, &skip), Some(ItemPath::top(0)));
        assert_eq!(pick(&s, &env, (500.0, 500.0), true, &none), None);
    }

    #[test]
    fn unions_and_normal_boxes() {
        assert_eq!(normal((10, 10, -5, -5)), (5, 5, 5, 5));
        assert_eq!(union([(0, 0, 10, 10), (20, 5, 10, 30)]), Some((0, 0, 30, 35)));
        assert_eq!(union([]), None);
        assert!(contains((10, 10, -10, -10), (5.0, 5.0)));
    }
}
