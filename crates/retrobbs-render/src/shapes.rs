//! Shape outlines in canvas units (docs/screen-format.md §6.2).

use retrobbs_screen::types::{Point, Rect};
use std::f32::consts::TAU;
use tiny_skia::{Path, PathBuilder};

/// Kappa for approximating a quarter ellipse with a cubic.
const K: f32 = 0.552_284_8;

pub fn rect(r: &Rect) -> Option<Path> {
    let r = tiny_skia::Rect::from_xywh(r.0 as f32, r.1 as f32, r.2.max(0) as f32, r.3.max(0) as f32)?;
    Some(PathBuilder::from_rect(r))
}

pub fn ellipse(r: &Rect) -> Option<Path> {
    let r = tiny_skia::Rect::from_xywh(r.0 as f32, r.1 as f32, r.2.max(1) as f32, r.3.max(1) as f32)?;
    PathBuilder::from_oval(r)
}

/// A rectangle with elliptical corners; `radius` is the corner radius.
pub fn round_rect(r: &Rect, radius: (i32, i32)) -> Option<Path> {
    let (x, y, w, h) = (r.0 as f32, r.1 as f32, r.2.max(0) as f32, r.3.max(0) as f32);
    let rx = (radius.0.max(0) as f32).min(w / 2.0);
    let ry = (radius.1.max(0) as f32).min(h / 2.0);
    if rx <= 0.0 || ry <= 0.0 {
        return rect(r);
    }
    let (kx, ky) = (K * rx, K * ry);
    let mut pb = PathBuilder::new();
    pb.move_to(x + rx, y);
    pb.line_to(x + w - rx, y);
    pb.cubic_to(x + w - rx + kx, y, x + w, y + ry - ky, x + w, y + ry);
    pb.line_to(x + w, y + h - ry);
    pb.cubic_to(x + w, y + h - ry + ky, x + w - rx + kx, y + h, x + w - rx, y + h);
    pb.line_to(x + rx, y + h);
    pb.cubic_to(x + rx - kx, y + h, x, y + h - ry + ky, x, y + h - ry);
    pb.line_to(x, y + ry);
    pb.cubic_to(x, y + ry - ky, x + rx - kx, y, x + rx, y);
    pb.close();
    pb.finish()
}

/// Which closed shape an arc makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArcKind {
    Open,
    Pie,
    Chord,
}

/// An elliptical arc in the Windows convention: `start` and `end` are points
/// on rays from the center of `r`, and the arc runs anticlockwise from the
/// start ray to the end ray.
pub fn arc(r: &Rect, start: Point, end: Point, kind: ArcKind) -> Option<Path> {
    let (rx, ry) = (r.2.max(1) as f32 / 2.0, r.3.max(1) as f32 / 2.0);
    let (cx, cy) = (r.0 as f32 + rx, r.1 as f32 + ry);
    // Ray angle (anticlockwise, y up) to the ellipse's parameter angle.
    let param = |p: Point| {
        let phi = (-(p.1 as f32 - cy)).atan2(p.0 as f32 - cx);
        (phi.sin() / ry).atan2(phi.cos() / rx)
    };
    let t0 = param(start);
    let mut t1 = param(end);
    if t1 <= t0 {
        t1 += TAU;
    }
    let sweep = t1 - t0;
    let steps = ((sweep / TAU) * 128.0).ceil().max(4.0) as usize;
    let at = |t: f32| (cx + rx * t.cos(), cy - ry * t.sin());
    let mut pb = PathBuilder::new();
    let (sx, sy) = at(t0);
    if kind == ArcKind::Pie {
        pb.move_to(cx, cy);
        pb.line_to(sx, sy);
    } else {
        pb.move_to(sx, sy);
    }
    for i in 1..=steps {
        let (x, y) = at(t0 + sweep * i as f32 / steps as f32);
        pb.line_to(x, y);
    }
    if kind != ArcKind::Open {
        pb.close();
    }
    pb.finish()
}

/// An open polyline (`Line` with two or more points).
pub fn polyline(points: &[Point]) -> Option<Path> {
    let mut pb = PathBuilder::new();
    let (first, rest) = points.split_first()?;
    pb.move_to(first.0 as f32, first.1 as f32);
    for p in rest {
        pb.line_to(p.0 as f32, p.1 as f32);
    }
    pb.finish()
}

pub fn polygon(points: &[Point]) -> Option<Path> {
    let mut pb = PathBuilder::new();
    let (first, rest) = points.split_first()?;
    pb.move_to(first.0 as f32, first.1 as f32);
    for p in rest {
        pb.line_to(p.0 as f32, p.1 as f32);
    }
    pb.close();
    pb.finish()
}

/// A cubic Bézier chain: a start point, then three points per segment.
/// `closed` closes it for filling.
pub fn bezier(points: &[Point], closed: bool) -> Option<Path> {
    let mut pb = PathBuilder::new();
    let (first, rest) = points.split_first()?;
    pb.move_to(first.0 as f32, first.1 as f32);
    for [a, b, c] in rest.as_chunks::<3>().0 {
        pb.cubic_to(
            a.0 as f32, a.1 as f32, b.0 as f32, b.1 as f32, c.0 as f32, c.1 as f32,
        );
    }
    if closed {
        pb.close();
    }
    pb.finish()
}
