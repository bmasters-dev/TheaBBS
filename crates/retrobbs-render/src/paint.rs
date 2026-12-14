//! Pens, fills and colors in tiny-skia terms (docs/screen-format.md §6.1).

use retrobbs_screen::Rgba;
use retrobbs_screen::resolve::{RFill, RPen};
use retrobbs_screen::types::{HatchKind, PenStyle};
use tiny_skia::{
    Color, FilterQuality, GradientStop, LinearGradient, Paint, PathBuilder, Pattern, Pixmap, Point,
    RadialGradient, SpreadMode, Stroke, StrokeDash, Transform,
};

pub fn color(c: Rgba) -> Color {
    Color::from_rgba8(c.0, c.1, c.2, c.3)
}

pub fn solid(c: Rgba) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(color(c));
    p.anti_alias = true;
    p
}

/// A stroke for a pen, in canvas units. `scale` is pixels per canvas unit:
/// width 1 always shows at least one pixel; wider lines scale with the window.
pub fn stroke(pen: &RPen, scale: f32) -> Option<Stroke> {
    if pen.width == 0 {
        return None;
    }
    let width = (pen.width as f32).max(1.0 / scale);
    let unit = width.max(1.0);
    let dashes: &[f32] = match pen.style {
        PenStyle::Solid => &[],
        PenStyle::Dash => &[6.0, 2.0],
        PenStyle::Dot => &[1.0, 1.0],
        PenStyle::DashDot => &[3.0, 2.0, 1.0, 2.0],
        PenStyle::DashDotDot => &[3.0, 1.0, 1.0, 1.0, 1.0, 1.0],
    };
    let dash = if dashes.is_empty() {
        None
    } else {
        StrokeDash::new(dashes.iter().map(|d| d * unit * 3.0).collect(), 0.0)
    };
    Some(Stroke {
        width,
        dash,
        ..Stroke::default()
    })
}

/// Hatch and pattern tiles are this many canvas units square.
const TILE: u32 = 8;

/// A ready fill. Tile fills own their tile, and the paint borrows it, so a
/// paint is made on demand with [`FillPaint::with`].
#[derive(Debug)]
pub enum FillPaint {
    Paint(Paint<'static>),
    Tile(Pixmap),
}

impl FillPaint {
    pub fn with<R>(&self, f: impl FnOnce(&Paint<'_>) -> R) -> R {
        match self {
            FillPaint::Paint(p) => f(p),
            FillPaint::Tile(tile) => f(&Paint {
                shader: Pattern::new(
                    tile.as_ref(),
                    SpreadMode::Repeat,
                    FilterQuality::Nearest,
                    1.0,
                    Transform::identity(),
                ),
                anti_alias: true,
                ..Paint::default()
            }),
        }
    }
}

/// The paint for a fill, or `None` for no fill. Shaders work in canvas
/// units; the caller's transform maps them to pixels.
pub fn fill(f: &RFill, warnings: &mut Vec<String>) -> Option<FillPaint> {
    let shader = match f {
        RFill::None => return None,
        RFill::Solid(c) => return Some(FillPaint::Paint(solid(*c))),
        RFill::Hatch(kind, c, bg) => return hatch_tile(*kind, *c, *bg).map(FillPaint::Tile),
        RFill::Pattern(name, fg, bg) => {
            let bits = pattern_bits(name).unwrap_or_else(|| {
                warnings.push(format!("unknown pattern {name:?}, drawn as 50% gray"));
                [0xaa, 0x55, 0xaa, 0x55, 0xaa, 0x55, 0xaa, 0x55]
            });
            return bits_tile(&bits, *fg, *bg).map(FillPaint::Tile);
        }
        RFill::Linear { from, to, stops } => LinearGradient::new(
            Point::from_xy(from.0 as f32, from.1 as f32),
            Point::from_xy(to.0 as f32, to.1 as f32),
            gradient_stops(stops),
            SpreadMode::Pad,
            Transform::identity(),
        )?,
        RFill::Radial {
            center,
            radius,
            stops,
        } => {
            let c = Point::from_xy(center.0 as f32, center.1 as f32);
            RadialGradient::new(
                c,
                0.0,
                c,
                *radius as f32,
                gradient_stops(stops),
                SpreadMode::Pad,
                Transform::identity(),
            )?
        }
    };
    Some(FillPaint::Paint(Paint {
        shader,
        anti_alias: true,
        ..Paint::default()
    }))
}

fn gradient_stops(stops: &[(f32, Rgba)]) -> Vec<GradientStop> {
    stops
        .iter()
        .map(|(p, c)| GradientStop::new(*p, color(*c)))
        .collect()
}

fn hatch_tile(kind: HatchKind, c: Rgba, bg: Option<Rgba>) -> Option<Pixmap> {
    let mut bits = [0u8; 8];
    for (y, row) in bits.iter_mut().enumerate() {
        for x in 0..8usize {
            let on = match kind {
                HatchKind::Horizontal => y == 7,
                HatchKind::Vertical => x == 7,
                HatchKind::ForwardDiagonal => x == 7 - y,
                HatchKind::BackwardDiagonal => x == y,
                HatchKind::Cross => x == 7 || y == 7,
                HatchKind::DiagonalCross => x == y || x == 7 - y,
            };
            if on {
                *row |= 0x80 >> x;
            }
        }
    }
    bits_tile(&bits, c, bg.unwrap_or(Rgba(0, 0, 0, 0)))
}

/// An 8×8 two-color tile from eight rows of bits (most significant bit left).
fn bits_tile(bits: &[u8; 8], fg: Rgba, bg: Rgba) -> Option<Pixmap> {
    let mut tile = Pixmap::new(TILE, TILE)?;
    let (fg, bg) = (
        color(fg).premultiply().to_color_u8(),
        color(bg).premultiply().to_color_u8(),
    );
    for (i, px) in tile.pixels_mut().iter_mut().enumerate() {
        let (x, y) = (i % 8, i / 8);
        *px = if bits[y] & (0x80 >> x) != 0 { fg } else { bg };
    }
    Some(tile)
}

/// The named two-color patterns. The numbered classic sets (`classic2-01`…)
/// are not defined yet; until then a few common ones are.
fn pattern_bits(name: &str) -> Option<[u8; 8]> {
    Some(match name {
        "dots-sparse" => [0x80, 0, 0, 0, 0x08, 0, 0, 0],
        "dots-50" => [0xaa, 0x55, 0xaa, 0x55, 0xaa, 0x55, 0xaa, 0x55],
        "dots-25" => [0x88, 0x22, 0x88, 0x22, 0x88, 0x22, 0x88, 0x22],
        "bricks" => [0xff, 0x80, 0x80, 0x80, 0xff, 0x08, 0x08, 0x08],
        "weave" => [0x88, 0x54, 0x22, 0x45, 0x88, 0x15, 0x22, 0x51],
        _ => return None,
    })
}

/// A rectangle path, for clipping and frames.
pub fn rect_path(x: f32, y: f32, w: f32, h: f32) -> Option<tiny_skia::Path> {
    let r = tiny_skia::Rect::from_xywh(x, y, w.max(0.01), h.max(0.01))?;
    Some(PathBuilder::from_rect(r))
}
