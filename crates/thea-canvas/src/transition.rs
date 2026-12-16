//! The 41 classic wipes between two pictures of the same size
//! (docs/screen-format.md §4.2), as pure functions of the time.
//!
//! Directions: `Cover(E)` slides the new screen in moving east, over the old
//! one; `Uncover(E)` slides the old screen away eastwards, uncovering the new
//! one; `Scroll(Up)` moves both up together. `Venetian(Horizontal)` has
//! horizontal slats; `ShutterOut(Horizontal)` opens from the horizontal
//! center line.

use thea_screen::types::{Dir2, Dir4, Dir8, Transition};
use tiny_skia::Pixmap;

/// Duration when the screen does not give one.
pub const DEFAULT_MS: u32 = 400;

const SLATS: f32 = 12.0;

enum Src {
    Old(i64, i64),
    New(i64, i64),
    /// Old and new blended: 0 = old, 1 = new.
    Mix(f32),
    /// A flat gray level faded with old (`t` < 0.5) or new.
    Through {
        level: u8,
        old: bool,
        amount: f32,
    },
}

fn hash(x: u32, y: u32) -> f32 {
    let mut h = x.wrapping_mul(0x9e37_79b1) ^ y.wrapping_mul(0x85eb_ca77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    (h & 0xffff) as f32 / 65536.0
}

fn dir8(d: Dir8) -> (f32, f32) {
    match d {
        Dir8::N => (0.0, -1.0),
        Dir8::NE => (1.0, -1.0),
        Dir8::E => (1.0, 0.0),
        Dir8::SE => (1.0, 1.0),
        Dir8::S => (0.0, 1.0),
        Dir8::SW => (-1.0, 1.0),
        Dir8::W => (-1.0, 0.0),
        Dir8::NW => (-1.0, -1.0),
    }
}

fn dir4(d: Dir4) -> (f32, f32) {
    match d {
        Dir4::Up => (0.0, -1.0),
        Dir4::Down => (0.0, 1.0),
        Dir4::Left => (-1.0, 0.0),
        Dir4::Right => (1.0, 0.0),
    }
}

/// `old` stretched to `w`×`h`, so a transition carries on when the window
/// changes size while it plays (#7). `None` for an empty size.
pub fn scaled(old: &Pixmap, w: u32, h: u32) -> Option<Pixmap> {
    let mut out = Pixmap::new(w, h)?;
    let sx = w as f32 / old.width().max(1) as f32;
    let sy = h as f32 / old.height().max(1) as f32;
    out.draw_pixmap(
        0,
        0,
        old.as_ref(),
        &tiny_skia::PixmapPaint {
            quality: tiny_skia::FilterQuality::Bilinear,
            ..Default::default()
        },
        tiny_skia::Transform::from_scale(sx, sy),
        None,
    );
    Some(out)
}

/// Draws the transition at time `t` (0 = all old, 1 = all new) into `out`.
/// The three pictures must be the same size (see [`scaled`]); if not, `out`
/// gets `new`.
pub fn frame(kind: Transition, old: &Pixmap, new: &Pixmap, t: f32, out: &mut Pixmap) {
    let (w, h) = (new.width(), new.height());
    let same = |p: &Pixmap| p.width() == w && p.height() == h;
    if !same(old) || !same(out) || t >= 1.0 || kind == Transition::None {
        if same(out) {
            out.data_mut().copy_from_slice(new.data());
        }
        return;
    }
    let t = t.clamp(0.0, 1.0);
    let (wf, hf) = (w as f32, h as f32);
    let (cx, cy) = (wf / 2.0, hf / 2.0);
    let reveal = |yes: bool, x: i64, y: i64| if yes { Src::New(x, y) } else { Src::Old(x, y) };

    let pick = |x: u32, y: u32| -> Src {
        let (xi, yi) = (i64::from(x), i64::from(y));
        let (xf, yf) = (x as f32 + 0.5, y as f32 + 0.5);
        match kind {
            Transition::None => Src::New(xi, yi),
            Transition::Fade => Src::Mix(t),
            Transition::ToBlack | Transition::ToWhite => Src::Through {
                level: if kind == Transition::ToBlack { 0 } else { 255 },
                old: t < 0.5,
                amount: (1.0 - 2.0 * t).abs(),
            },
            Transition::SweepVertical => reveal(yf < t * hf, xi, yi),
            Transition::SweepHorizontal => reveal(xf < t * wf, xi, yi),
            Transition::Random => reveal(hash(x / 2, y / 2) < t, xi, yi),
            Transition::SmallBlock => reveal(hash(x / 16 + 7, y / 16 + 3) < t, xi, yi),
            Transition::BigBlock => reveal(hash(x / 64 + 11, y / 64 + 5) < t, xi, yi),
            Transition::Venetian(d) => {
                let (pos, len) = if d == Dir2::Horizontal { (yf, hf) } else { (xf, wf) };
                let slat = len / SLATS;
                reveal(pos % slat < t * slat, xi, yi)
            }
            Transition::ShutterOut(d) | Transition::ShutterIn(d) => {
                let off = if d == Dir2::Horizontal {
                    (yf - cy).abs() / cy
                } else {
                    (xf - cx).abs() / cx
                };
                let out = matches!(kind, Transition::ShutterOut(_));
                reveal(if out { off < t } else { off > 1.0 - t }, xi, yi)
            }
            Transition::RectangleOut | Transition::RectangleIn => {
                let off = ((xf - cx).abs() / cx).max((yf - cy).abs() / cy);
                let out = kind == Transition::RectangleOut;
                reveal(if out { off < t } else { off > 1.0 - t }, xi, yi)
            }
            Transition::QuartersOut | Transition::QuartersIn => {
                // The same rectangle wipe inside each quarter.
                let (qx, qy) = (wf / 4.0, hf / 4.0);
                let lx = (xf % (wf / 2.0) - qx).abs() / qx;
                let ly = (yf % (hf / 2.0) - qy).abs() / qy;
                let off = lx.max(ly);
                let out = kind == Transition::QuartersOut;
                reveal(if out { off < t } else { off > 1.0 - t }, xi, yi)
            }
            Transition::Clockwise | Transition::CounterClockwise => {
                // Angle from twelve o'clock, 0..1 going clockwise.
                let mut a = (xf - cx).atan2(cy - yf) / std::f32::consts::TAU;
                if a < 0.0 {
                    a += 1.0;
                }
                if kind == Transition::CounterClockwise {
                    a = 1.0 - a;
                }
                reveal(a < t, xi, yi)
            }
            Transition::Cover(d) => {
                let (dx, dy) = dir8(d);
                let (ox, oy) = ((t - 1.0) * dx * wf, (t - 1.0) * dy * hf);
                let (sx, sy) = ((xf - ox).floor() as i64, (yf - oy).floor() as i64);
                if inside(sx, sy, w, h) {
                    Src::New(sx, sy)
                } else {
                    Src::Old(xi, yi)
                }
            }
            Transition::Uncover(d) => {
                let (dx, dy) = dir8(d);
                let (ox, oy) = (t * dx * wf, t * dy * hf);
                let (sx, sy) = ((xf - ox).floor() as i64, (yf - oy).floor() as i64);
                if inside(sx, sy, w, h) {
                    Src::Old(sx, sy)
                } else {
                    Src::New(xi, yi)
                }
            }
            Transition::Scroll(d) => {
                let (dx, dy) = dir4(d);
                let (ox, oy) = (t * dx * wf, t * dy * hf);
                let (sx, sy) = ((xf - ox).floor() as i64, (yf - oy).floor() as i64);
                if inside(sx, sy, w, h) {
                    Src::Old(sx, sy)
                } else {
                    let (nx, ny) = (
                        (xf - ox + dx * wf).floor() as i64,
                        (yf - oy + dy * hf).floor() as i64,
                    );
                    Src::New(nx.clamp(0, i64::from(w) - 1), ny.clamp(0, i64::from(h) - 1))
                }
            }
        }
    };

    let (od, nd) = (old.data(), new.data());
    let at = |x: i64, y: i64| ((y as usize) * w as usize + x as usize) * 4;
    let data = out.data_mut();
    for y in 0..h {
        for x in 0..w {
            let i = at(i64::from(x), i64::from(y));
            let px: [u8; 4] = match pick(x, y) {
                Src::Old(sx, sy) => px(od, at(sx, sy)),
                Src::New(sx, sy) => px(nd, at(sx, sy)),
                Src::Mix(f) => mix(px(od, i), px(nd, i), f),
                Src::Through { level, old, amount } => {
                    let from = if old { px(od, i) } else { px(nd, i) };
                    mix([level, level, level, 255], from, amount)
                }
            };
            data[i..i + 4].copy_from_slice(&px);
        }
    }
}

fn inside(x: i64, y: i64, w: u32, h: u32) -> bool {
    x >= 0 && y >= 0 && x < i64::from(w) && y < i64::from(h)
}

fn px(d: &[u8], i: usize) -> [u8; 4] {
    [d[i], d[i + 1], d[i + 2], d[i + 3]]
}

/// Blends premultiplied pixels: 0 gives `a`, 1 gives `b`.
fn mix(a: [u8; 4], b: [u8; 4], f: f32) -> [u8; 4] {
    let l = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * f).round() as u8;
    [l(a[0], b[0]), l(a[1], b[1]), l(a[2], b[2]), l(a[3], b[3])]
}

/// Every transition, for tests and the side panel's preview list.
pub fn all() -> Vec<Transition> {
    use Transition::*;
    let mut v = vec![
        None,
        Random,
        SweepVertical,
        SweepHorizontal,
        BigBlock,
        SmallBlock,
        Clockwise,
        CounterClockwise,
        Fade,
        ToBlack,
        ToWhite,
        RectangleOut,
        RectangleIn,
        QuartersOut,
        QuartersIn,
    ];
    for d in [Dir2::Horizontal, Dir2::Vertical] {
        v.extend([Venetian(d), ShutterOut(d), ShutterIn(d)]);
    }
    for d in [Dir4::Up, Dir4::Down, Dir4::Left, Dir4::Right] {
        v.push(Scroll(d));
    }
    for d in [
        Dir8::N,
        Dir8::NE,
        Dir8::E,
        Dir8::SE,
        Dir8::S,
        Dir8::SW,
        Dir8::W,
        Dir8::NW,
    ] {
        v.extend([Cover(d), Uncover(d)]);
    }
    v
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn filled(r: u8) -> Pixmap {
        let mut p = Pixmap::new(64, 48).unwrap();
        p.fill(tiny_skia::Color::from_rgba8(r, 0, 0, 255));
        p
    }

    #[test]
    fn there_are_41_and_each_starts_old_and_ends_new() {
        let all = all();
        assert_eq!(all.len(), 41);
        let (old, new) = (filled(10), filled(200));
        let mut out = Pixmap::new(64, 48).unwrap();
        for k in all {
            frame(k, &old, &new, 1.0, &mut out);
            assert_eq!(out.data(), new.data(), "{k:?} at the end");
            if k == Transition::None {
                continue;
            }
            frame(k, &old, &new, 0.0, &mut out);
            // ToWhite and ToBlack start from the old screen too.
            assert_eq!(out.data(), old.data(), "{k:?} at the start");
            frame(k, &old, &new, 0.5, &mut out);
            let reds: Vec<u8> = out.data().chunks(4).map(|p| p[0]).collect();
            if k == Transition::ToWhite {
                assert!(reds.iter().all(|r| *r == 255), "white halfway");
            } else {
                assert!(
                    reds.iter().all(|r| (10..=200).contains(r) || *r == 0),
                    "{k:?} halfway"
                );
            }
        }
    }

    #[test]
    fn sweep_halfway_is_half() {
        let (old, new) = (filled(0), filled(255));
        let mut out = Pixmap::new(64, 48).unwrap();
        frame(Transition::SweepVertical, &old, &new, 0.5, &mut out);
        let row = |y: usize| out.data()[y * 64 * 4];
        assert_eq!((row(0), row(23), row(24), row(47)), (255, 255, 0, 0));
    }

    #[test]
    fn a_resized_old_picture_still_fades() {
        let old = scaled(&Pixmap::new(10, 10).unwrap(), 64, 48).unwrap();
        assert_eq!((old.width(), old.height()), (64, 48));
        let new = filled(200);
        let mut out = Pixmap::new(64, 48).unwrap();
        frame(Transition::Fade, &old, &new, 0.5, &mut out);
        assert!(out.data()[0] > 0 && out.data()[0] < 200);
    }

    #[test]
    fn other_sizes_skip_to_the_new_screen() {
        let old = Pixmap::new(10, 10).unwrap();
        let new = filled(99);
        let mut out = Pixmap::new(64, 48).unwrap();
        frame(Transition::Fade, &old, &new, 0.3, &mut out);
        assert_eq!(out.data(), new.data());
    }
}
