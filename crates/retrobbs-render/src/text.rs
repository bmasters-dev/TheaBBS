//! Text layout with cosmic-text, drawn as glyph outlines so text can be
//! rotated, stretched, shadowed and filled like any shape
//! (docs/screen-format.md §6.3, docs/terminal.md §3).

use crate::fonts::Fonts;
use cosmic_text::{Attrs, Buffer, Command, Family, Metrics, Shaping, Style, SwashCache, Weight, Wrap};
use retrobbs_screen::types::{Align, Font, FontStyle};
use tiny_skia::{Path, PathBuilder};

/// Line height as a multiple of the font size (close to Windows' fonts).
pub const LINE_HEIGHT: f32 = 1.17;
/// Average character width as a share of the height, for `size: (w, h)`
/// with a width: the text is stretched so an average character is `w` wide.
const NATURAL_WIDTH: f32 = 0.5;

/// Laid-out text in its own coordinates: origin at the top left of the text
/// box, y down, before any stretch or rotation.
#[derive(Debug, Default)]
pub struct Laid {
    pub glyphs: Option<Path>,
    /// Underline and strike-through bars, as rectangles `(x, y, w, h)`.
    pub bars: Vec<(f32, f32, f32, f32)>,
    /// Horizontal stretch to apply (1.0 = none).
    pub stretch: f32,
    pub height: f32,
}

/// Lays out `text`. `width` is the box width (for wrapping and alignment);
/// `mark` underlines one character (a caption's hot key), by char index.
#[allow(clippy::too_many_arguments)]
pub fn layout(
    fonts: &mut Fonts,
    cache: &mut SwashCache,
    text: &str,
    font: &Font,
    align: Align,
    wrap: bool,
    width: f32,
    mark: Option<usize>,
) -> Laid {
    let size = font.size.1.max(1) as f32;
    let stretch = if font.size.0 > 0 {
        font.size.0 as f32 / (size * NATURAL_WIDTH)
    } else {
        1.0
    };
    let family = fonts.family(&font.face);
    let mut attrs = Attrs::new().family(Family::Name(&family));
    if font.style.contains(&FontStyle::Bold) {
        attrs = attrs.weight(Weight::BOLD);
    }
    if font.style.contains(&FontStyle::Italic) {
        attrs = attrs.style(Style::Italic);
    }
    let fs = &mut fonts.system;
    let mut buf = Buffer::new(fs, Metrics::new(size, size * LINE_HEIGHT));
    buf.set_wrap(if wrap { Wrap::WordOrGlyph } else { Wrap::None });
    buf.set_size(Some((width / stretch).max(1.0)), None);
    let align = match align {
        Align::Left => cosmic_text::Align::Left,
        Align::Center => cosmic_text::Align::Center,
        Align::Right => cosmic_text::Align::Right,
    };
    buf.set_text(text, &attrs, Shaping::Advanced, Some(align));
    buf.shape_until_scroll(fs, false);

    let mark_byte = mark.and_then(|i| text.char_indices().nth(i).map(|(b, _)| b));
    let underline = font.style.contains(&FontStyle::Underline);
    let strike = font.style.contains(&FontStyle::Strike);
    let bar = (size * 0.06).max(0.5);

    let mut pb = PathBuilder::new();
    let mut bars = Vec::new();
    let mut height: f32 = 0.0;
    for run in buf.layout_runs() {
        height = height.max(run.line_top + run.line_height);
        let mut left = f32::MAX;
        let mut right = f32::MIN;
        for g in run.glyphs {
            left = left.min(g.x);
            right = right.max(g.x + g.w);
            let ox = g.x + g.font_size * g.x_offset;
            let oy = run.line_y - g.font_size * g.y_offset;
            if let Some(cmds) = cache.get_outline_commands(fs, g.physical((0.0, 0.0), 1.0).cache_key) {
                // Outlines are y-up around the glyph origin.
                for c in cmds {
                    match *c {
                        Command::MoveTo(a) => pb.move_to(ox + a.x, oy - a.y),
                        Command::LineTo(a) => pb.line_to(ox + a.x, oy - a.y),
                        Command::QuadTo(b, a) => pb.quad_to(ox + b.x, oy - b.y, ox + a.x, oy - a.y),
                        Command::CurveTo(b, c2, a) => {
                            pb.cubic_to(ox + b.x, oy - b.y, ox + c2.x, oy - c2.y, ox + a.x, oy - a.y);
                        }
                        Command::Close => pb.close(),
                    }
                }
            }
            if let Some(m) = mark_byte
                && g.start <= m
                && m < g.end
                && !underline
            {
                bars.push((g.x, run.line_y + size * 0.1, g.w, bar));
            }
        }
        if right > left {
            if underline {
                bars.push((left, run.line_y + size * 0.1, right - left, bar));
            }
            if strike {
                bars.push((left, run.line_y - size * 0.3, right - left, bar));
            }
        }
    }
    Laid {
        glyphs: pb.finish(),
        bars,
        stretch,
        height,
    }
}
