//! Screens' videos (D-113): the picture a player sends, laid over the
//! video's box, with the bar that plays, pauses, seeks and mutes. The
//! renderer draws the box's poster and play sign; once the member plays the
//! video, the terminal hands the view a [`VideoLook`] for it, and the view
//! draws the video's newest picture over the poster at every frame.

use std::sync::{Arc, Mutex};
use thea_render::video_sign;
use tiny_skia::{Color, FillRule, IntSize, Paint, Pixmap, PixmapPaint, Rect, Transform};

/// The newest picture a player made, as RGBA rows; taken when drawn.
pub type VideoFrame = Arc<Mutex<Option<([usize; 2], Vec<u8>)>>>;

/// How a playing (or paused) video looks now.
#[derive(Debug, Clone)]
pub struct VideoLook {
    pub frame: VideoFrame,
    pub playing: bool,
    /// How far along it is, 0 to 1, once its length is known.
    pub progress: Option<f32>,
    pub muted: bool,
    /// The bar is shown (the item's `no_controls` not set).
    pub controls: bool,
}

/// A click on a video's box, as the member meant it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VideoClick {
    /// Play, or pause.
    Toggle,
    /// To this far along, 0 to 1 (on the bar's line).
    Seek(f32),
    /// Sound on or off (the bar's speaker).
    Mute,
}

/// What the view keeps of a video: its look, and the last picture shown.
#[derive(Debug)]
pub(crate) struct Shown {
    pub look: VideoLook,
    pub last: Option<Pixmap>,
}

/// The bar's height for a box of height `h` (device pixels).
fn bar_height(h: f32) -> f32 {
    (h * 0.09).clamp(16.0, 44.0).min(h / 3.0)
}

/// What a click at `(x, y)` inside `rect` means. Without the bar, or
/// before the video started, any click plays or pauses.
pub(crate) fn click(rect: Rect, at: (f32, f32), shown: Option<&Shown>) -> VideoClick {
    if !shown.is_some_and(|s| s.look.controls) {
        return VideoClick::Toggle;
    }
    let bar = bar_height(rect.height());
    if at.1 < rect.bottom() - bar {
        return VideoClick::Toggle;
    }
    let (left, right) = line(rect, bar);
    if at.0 < left {
        VideoClick::Toggle
    } else if at.0 > right {
        VideoClick::Mute
    } else {
        VideoClick::Seek(((at.0 - left) / (right - left)).clamp(0.0, 1.0))
    }
}

/// Where the bar's seek line runs, from its left end to its right.
fn line(rect: Rect, bar: f32) -> (f32, f32) {
    (rect.left() + bar * 1.6, rect.right() - bar * 1.6)
}

fn fill(pm: &mut Pixmap, r: Option<Rect>, color: Color) {
    if let Some(r) = r {
        let mut paint = Paint::default();
        paint.set_color(color);
        pm.fill_rect(r, &paint, Transform::identity(), None);
    }
}

/// Draws a started video over its box `rect` (device pixels) in `pm`,
/// taking a new picture from its player if one came.
pub(crate) fn draw(pm: &mut Pixmap, rect: Rect, s: &mut Shown) {
    if let Ok(mut f) = s.look.frame.lock()
        && let Some(([w, h], rgba)) = f.take()
        && let Some(size) = IntSize::from_wh(w as u32, h as u32)
        && let Some(p) = Pixmap::from_vec(rgba, size)
    {
        s.last = Some(p);
    }
    let dark = Color::from_rgba8(0x12, 0x14, 0x1a, 0xff);
    if let Some(p) = &s.last {
        // All of the picture, inside the box, the rest dark.
        fill(pm, Some(rect), dark);
        let k = (rect.width() / p.width() as f32).min(rect.height() / p.height() as f32);
        let (w, h) = (p.width() as f32 * k, p.height() as f32 * k);
        let (x, y) = (
            rect.left() + (rect.width() - w) / 2.0,
            rect.top() + (rect.height() - h) / 2.0,
        );
        pm.draw_pixmap(
            0,
            0,
            p.as_ref(),
            &PixmapPaint {
                quality: tiny_skia::FilterQuality::Bilinear,
                ..PixmapPaint::default()
            },
            Transform::from_row(k, 0.0, 0.0, k, x, y),
            None,
        );
    }
    let r = (rect.left(), rect.top(), rect.width(), rect.height());
    if !s.look.playing {
        video_sign(pm, Transform::identity(), r, false);
    }
    if s.look.controls {
        bar(pm, rect, &s.look);
    }
}

/// The bar along the bottom: play or pause, the seek line, the speaker.
fn bar(pm: &mut Pixmap, rect: Rect, look: &VideoLook) {
    let bh = bar_height(rect.height());
    let top = rect.bottom() - bh;
    fill(
        pm,
        Rect::from_xywh(rect.left(), top, rect.width(), bh),
        Color::from_rgba8(0, 0, 0, 0x99),
    );
    let white = Color::from_rgba8(0xff, 0xff, 0xff, 0xff);
    let mid = top + bh / 2.0;
    let s = bh * 0.28;
    // Play or pause, at the left.
    let cx = rect.left() + bh * 0.8;
    let mut pb = tiny_skia::PathBuilder::new();
    if look.playing {
        for left in [cx - s * 0.8, cx + s * 0.2] {
            if let Some(r) = Rect::from_xywh(left, mid - s, s * 0.6, s * 2.0) {
                pb.push_rect(r);
            }
        }
    } else {
        pb.move_to(cx - s * 0.7, mid - s);
        pb.line_to(cx + s * 0.9, mid);
        pb.line_to(cx - s * 0.7, mid + s);
        pb.close();
    }
    let mut paint = Paint::default();
    paint.set_color(white);
    paint.anti_alias = true;
    if let Some(p) = pb.finish() {
        pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
    }
    // The seek line, filled as far as it has played.
    let (left, right) = line(rect, bh);
    let th = (bh * 0.12).max(2.0);
    fill(
        pm,
        Rect::from_xywh(left, mid - th / 2.0, right - left, th),
        Color::from_rgba8(0xff, 0xff, 0xff, 0x55),
    );
    if let Some(p) = look.progress {
        let done = (right - left) * p.clamp(0.0, 1.0);
        fill(pm, Rect::from_xywh(left, mid - th / 2.0, done, th), white);
        if let Some(knob) = tiny_skia::PathBuilder::from_circle(left + done, mid, th * 1.8) {
            pm.fill_path(&knob, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }
    // The speaker at the right, crossed out when muted.
    let sx = rect.right() - bh * 0.8;
    let mut pb = tiny_skia::PathBuilder::new();
    pb.move_to(sx - s, mid - s * 0.45);
    pb.line_to(sx - s * 0.4, mid - s * 0.45);
    pb.line_to(sx + s * 0.3, mid - s);
    pb.line_to(sx + s * 0.3, mid + s);
    pb.line_to(sx - s * 0.4, mid + s * 0.45);
    pb.line_to(sx - s, mid + s * 0.45);
    pb.close();
    if let Some(p) = pb.finish() {
        pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
    }
    if look.muted {
        let mut pb = tiny_skia::PathBuilder::new();
        pb.move_to(sx - s * 1.2, mid - s * 1.1);
        pb.line_to(sx + s * 1.0, mid + s * 1.1);
        if let Some(p) = pb.finish() {
            let stroke = tiny_skia::Stroke {
                width: (bh * 0.09).max(1.5),
                ..tiny_skia::Stroke::default()
            };
            let mut red = Paint::default();
            red.set_color(Color::from_rgba8(0xff, 0x6b, 0x6b, 0xff));
            red.anti_alias = true;
            pm.stroke_path(&p, &red, &stroke, Transform::identity(), None);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn shown(controls: bool) -> Shown {
        Shown {
            look: VideoLook {
                frame: VideoFrame::default(),
                playing: true,
                progress: Some(0.5),
                muted: false,
                controls,
            },
            last: None,
        }
    }

    #[test]
    fn clicks_on_the_bar_seek_and_mute() {
        let r = Rect::from_xywh(0.0, 0.0, 640.0, 360.0).unwrap();
        let s = shown(true);
        assert_eq!(click(r, (320.0, 100.0), Some(&s)), VideoClick::Toggle);
        assert_eq!(click(r, (5.0, 355.0), Some(&s)), VideoClick::Toggle);
        assert_eq!(click(r, (635.0, 355.0), Some(&s)), VideoClick::Mute);
        assert!(matches!(click(r, (320.0, 355.0), Some(&s)), VideoClick::Seek(p) if (p - 0.5).abs() < 0.01));
        // No bar: anywhere plays or pauses; not started: the same.
        assert_eq!(click(r, (320.0, 355.0), Some(&shown(false))), VideoClick::Toggle);
        assert_eq!(click(r, (320.0, 355.0), None), VideoClick::Toggle);
    }
}
