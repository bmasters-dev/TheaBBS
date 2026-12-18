//! CPU renderer for resolved screens: tiny-skia and cosmic-text
//! (docs/terminal.md §3, D-25).
//!
//! [`Renderer::render`] draws a [`ResolvedScreen`] at any window size and
//! returns the picture plus the pixel rectangles of its controls, for hit
//! testing. The same input always gives the same pixels, on every machine:
//! drawing is done on the CPU with bundled fonts only.

pub mod fonts;
pub mod images;
pub mod paint;
pub mod rich;
pub mod shapes;
pub mod text;

use cosmic_text::SwashCache;
use fonts::Fonts;
use images::ImageCache;
use paint::{color, solid, stroke};
use shapes::ArcKind;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use thea_screen::placeholder::Caption;
use thea_screen::resolve::{RBackground, RButtonLook, RFill, RHighlight, RIcon, RItem, RPen, ResolvedScreen};
use thea_screen::types::{Align, Animate, FieldKind, Fit, Font, FontStyle, IconPlace, Rect, Relief};
use thea_screen::{AssetHash, Rgba};
use tiny_skia::{FillRule, Mask, Paint, Path, Pattern, Pixmap, SpreadMode, Stroke, StrokeDash, Transform};

/// Where asset bytes come from.
pub trait Assets {
    fn asset(&self, hash: &AssetHash) -> Option<Arc<Vec<u8>>>;
}

impl Assets for BTreeMap<AssetHash, Arc<Vec<u8>>> {
    fn asset(&self, hash: &AssetHash) -> Option<Arc<Vec<u8>>> {
        self.get(hash).cloned()
    }
}

/// The interactive state the picture depends on.
#[derive(Debug, Default, Clone)]
pub struct UiState {
    pub hover: Option<u32>,
    pub pressed: Option<u32>,
    pub focus: Option<u32>,
    /// Text typed into fields, by control number.
    pub values: BTreeMap<u32, String>,
    /// Ticked check fields and selected buttons, by control number.
    pub on: BTreeSet<u32>,
    /// A field whose whole text is selected (Ctrl+A): typing replaces it.
    pub selected_all: Option<u32>,
    /// The `Animate: Hover` picture under the pointer (its place in the
    /// screen's items), and when (on the renderer's clock) it came there.
    pub hover_picture: Option<(usize, u64)>,
}

/// The mouse pointer to show over a control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cursor {
    /// A pointing hand: buttons, hotspots, ticks and choices.
    Hand,
    /// A text cursor: fields you type into.
    Text,
}

/// A control's place on the picture, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub control: u32,
    pub rect: tiny_skia::Rect,
    pub cursor: Cursor,
}

/// A rendered picture.
#[derive(Debug)]
pub struct Frame {
    pub pixmap: Pixmap,
    /// Controls in screen order; where they overlap, the earlier one wins.
    pub hits: Vec<Hit>,
    /// The canvas inside the window, in pixels.
    pub canvas: tiny_skia::Rect,
    /// Pixels per canvas unit.
    pub scale: f32,
    pub warnings: Vec<String>,
    /// When (on the renderer's clock, ms) an animated picture on it shows
    /// its next frame: draw again then.
    pub next_change: Option<u64>,
}

impl Frame {
    /// The control under a pixel, if any.
    pub fn hit(&self, x: f32, y: f32) -> Option<u32> {
        self.hit_at(x, y).map(|h| h.control)
    }

    /// The control under a pixel with its pointer; the default arrow where there is none.
    pub fn hit_at(&self, x: f32, y: f32) -> Option<&Hit> {
        self.hits
            .iter()
            .find(|h| x >= h.rect.left() && x < h.rect.right() && y >= h.rect.top() && y < h.rect.bottom())
    }
}

const FACE: Rgba = Rgba(0xc0, 0xc0, 0xc0, 0xff);
const FACE_HOVER: Rgba = Rgba(0xd4, 0xd4, 0xd4, 0xff);
const LIGHT: Rgba = Rgba(0xff, 0xff, 0xff, 0xff);
const DARK: Rgba = Rgba(0x80, 0x80, 0x80, 0xff);
const BLACK: Rgba = Rgba(0, 0, 0, 0xff);
const WHITE: Rgba = Rgba(0xff, 0xff, 0xff, 0xff);
/// Behind a video with no poster, and around one that doesn't fill its box.
/// An add-on box before its window shows: a translucent shade.
const ADDON_BOX: Rgba = Rgba(0x10, 0x18, 0x28, 0x60);
const VIDEO_BOX: Rgba = Rgba(0x12, 0x14, 0x1a, 0xff);

/// The sign in the middle of a video's box (D-113): a play sign, or a pause
/// sign while it plays, white on a dark round, a fifth of the box's shorter
/// side. `rect` is in the units `t` maps to the pixmap.
pub fn video_sign(pm: &mut Pixmap, t: Transform, rect: (f32, f32, f32, f32), playing: bool) {
    let (x, y, w, h) = rect;
    let d = (w.min(h) * 0.2).max(8.0);
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    if let Some(round) = tiny_skia::PathBuilder::from_circle(cx, cy, d / 2.0) {
        pm.fill_path(&round, &solid(Rgba(0, 0, 0, 0x99)), FillRule::Winding, t, None);
    }
    let s = d * 0.22;
    let mut pb = tiny_skia::PathBuilder::new();
    if playing {
        for left in [cx - s, cx + s * 0.3] {
            if let Some(r) = tiny_skia::Rect::from_xywh(left, cy - s, s * 0.7, s * 2.0) {
                pb.push_rect(r);
            }
        }
    } else {
        pb.move_to(cx - s * 0.7, cy - s * 1.1);
        pb.line_to(cx + s * 1.2, cy);
        pb.line_to(cx - s * 0.7, cy + s * 1.1);
        pb.close();
    }
    if let Some(sign) = pb.finish() {
        pm.fill_path(&sign, &solid(WHITE), FillRule::Winding, t, None);
    }
}

/// A field's selected text: light blue, so black text stays readable.
const SELECTED: Rgba = Rgba(0xb4, 0xd2, 0xff, 0xff);

/// Draws resolved screens. Keeps fonts and decoded images between frames.
pub struct Renderer {
    fonts: Fonts,
    swash: SwashCache,
    images: ImageCache,
    /// The clock animated pictures play by (ms); `None` shows their first
    /// frame.
    clock: Option<u64>,
}

impl std::fmt::Debug for Renderer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Renderer")
            .field("fonts", &self.fonts)
            .finish_non_exhaustive()
    }
}

/// Everything one frame's drawing needs.
struct Ctx<'a> {
    pm: Pixmap,
    mask: Mask,
    t: Transform,
    scale: f32,
    assets: &'a dyn Assets,
    ui: &'a UiState,
    hits: Vec<Hit>,
    warnings: Vec<String>,
    next_change: Option<u64>,
    /// The place in the screen's items of the item being drawn.
    index: usize,
    /// How an animated picture plays now: on which clock (ms), how far
    /// that clock is behind the renderer's, and whether it is a Hover
    /// picture's own play. `None` shows the first frame.
    play: Option<Play>,
}

#[derive(Clone, Copy)]
struct Play {
    clock: u64,
    offset: u64,
    hover: bool,
}

/// Finds a document picture's content hash and bytes.
pub type PictureBytes<'a> = &'a mut dyn FnMut(&thea_rtext::Source) -> Option<(AssetHash, Arc<Vec<u8>>)>;

impl Renderer {
    pub fn new(fonts: Fonts) -> Renderer {
        Renderer {
            fonts,
            swash: SwashCache::new(),
            images: ImageCache::default(),
            clock: None,
        }
    }

    /// Plays animated pictures by `clock` (ms since the screen came up), or
    /// shows their first frame (`None`, the default).
    pub fn set_clock(&mut self, clock: Option<u64>) {
        self.clock = clock;
    }

    /// Lays out a rich-text document `width` page units wide. `pictures`
    /// gives a picture's content hash and bytes (`None` shows its caption);
    /// pictures that cannot be decoded are reported in `warnings`.
    pub fn lay_out_document(
        &mut self,
        doc: &thea_rtext::Doc,
        width: f32,
        theme: &rich::Theme,
        pictures: PictureBytes,
        warnings: &mut Vec<String>,
    ) -> rich::Page {
        let images = &mut self.images;
        let mut find = |s: &thea_rtext::Source| {
            let (hash, bytes) = pictures(s)?;
            images.get(hash, &bytes, warnings)
        };
        rich::layout(&mut self.fonts, &mut self.swash, doc, width, theme, &mut find)
    }

    /// Draws `screen` into a window of `size` pixels.
    pub fn render(
        &mut self,
        screen: &ResolvedScreen,
        assets: &dyn Assets,
        size: (u32, u32),
        ui: &UiState,
    ) -> Option<Frame> {
        let (ww, wh) = (size.0.max(1), size.1.max(1));
        let (cw, ch) = (screen.canvas.0.max(1) as f32, screen.canvas.1.max(1) as f32);
        let scale = (ww as f32 / cw).min(wh as f32 / ch);
        let (ox, oy) = ((ww as f32 - cw * scale) / 2.0, (wh as f32 - ch * scale) / 2.0);
        let t = Transform::from_row(scale, 0.0, 0.0, scale, ox, oy);
        let canvas_px = tiny_skia::Rect::from_xywh(ox, oy, cw * scale, ch * scale)?;

        let mut mask = Mask::new(ww, wh)?;
        mask.fill_path(&paint::rect_path(0.0, 0.0, cw, ch)?, FillRule::Winding, true, t);
        let mut c = Ctx {
            pm: Pixmap::new(ww, wh)?,
            mask,
            t,
            scale,
            assets,
            ui,
            hits: Vec::new(),
            warnings: Vec::new(),
            next_change: None,
            index: 0,
            play: self.clock.map(|clock| Play {
                clock,
                offset: 0,
                hover: false,
            }),
        };

        // Margins: the margin setting, else the background, over the whole window.
        // A picture background (not tiles) with no margin setting carries its own
        // edges on into the margins instead, once the canvas is drawn.
        let window = Transform::identity();
        let whole = (0.0, 0.0, ww as f32, wh as f32);
        let carry = screen.margin.is_none()
            && matches!(&screen.background, RBackground::Image { fit, .. } if *fit != Fit::Tile);
        match screen.margin.as_ref().unwrap_or(&screen.background) {
            RBackground::Image { color: under, .. } if carry => c.pm.fill(color(*under)),
            RBackground::Solid(col) => c.pm.fill(color(*col)),
            RBackground::Image {
                asset,
                fit,
                opacity,
                color: under,
            } => {
                c.pm.fill(color(*under));
                // Tiles run on unbroken from the canvas into the margins; any
                // other fit is drawn again with Cover over the whole window.
                let tile = match (fit, c.assets.asset(asset)) {
                    (Fit::Tile, Some(bytes)) => self
                        .images
                        .get(*asset, &bytes, &mut c.warnings)
                        .map(|img| (img.width() as f32, img.height() as f32)),
                    _ => None,
                };
                match tile {
                    Some((iw, ih)) => {
                        // Start a whole number of tiles before the canvas's top left.
                        let x0 = -((ox / scale) / iw).ceil() * iw;
                        let y0 = -((oy / scale) / ih).ceil() * ih;
                        let rect = (x0, y0, ww as f32 / scale + 2.0 * iw, wh as f32 / scale + 2.0 * ih);
                        self.image(&mut c, *asset, rect, Fit::Tile, 0, *opacity, t, false);
                    }
                    None => self.image(&mut c, *asset, whole, Fit::Cover, 0, *opacity, window, false),
                }
            }
        }
        // The canvas background, clipped to the canvas.
        let canvas = (0.0, 0.0, cw, ch);
        match &screen.background {
            RBackground::Solid(col) => {
                if let Some(p) = paint::rect_path(0.0, 0.0, cw, ch) {
                    c.pm.fill_path(&p, &solid(*col), FillRule::Winding, t, Some(&c.mask));
                }
            }
            RBackground::Image {
                asset,
                fit,
                opacity,
                color: under,
            } => {
                if let Some(p) = paint::rect_path(0.0, 0.0, cw, ch) {
                    c.pm.fill_path(&p, &solid(*under), FillRule::Winding, t, Some(&c.mask));
                }
                self.image(&mut c, *asset, canvas, *fit, 0, *opacity, t, true)
            }
        }
        if carry {
            carry_edges(&mut c.pm, canvas_px);
        }

        for (i, item) in screen.items.iter().enumerate() {
            c.index = i;
            self.item(&mut c, item);
        }
        Some(Frame {
            pixmap: c.pm,
            hits: c.hits,
            canvas: canvas_px,
            scale,
            warnings: c.warnings,
            next_change: c.next_change,
        })
    }

    fn shape(c: &mut Ctx<'_>, path: Option<Path>, pen: Option<&RPen>, fill: &RFill, winding: bool) {
        let Some(path) = path else { return };
        let rule = if winding {
            FillRule::Winding
        } else {
            FillRule::EvenOdd
        };
        if let Some(fp) = paint::fill(fill, &mut c.warnings) {
            let (pm, t, mask) = (&mut c.pm, c.t, &c.mask);
            fp.with(c.scale, |p| pm.fill_path(&path, p, rule, t, Some(mask)));
        }
        if let Some(pen) = pen
            && let Some(s) = stroke(pen, c.scale)
        {
            c.pm.stroke_path(&path, &solid(pen.color), &s, c.t, Some(&c.mask));
        }
    }

    fn item(&mut self, c: &mut Ctx<'_>, item: &RItem) {
        match item {
            RItem::Line { points, pen } => {
                Self::shape(c, shapes::polyline(points), Some(pen), &RFill::None, true)
            }
            RItem::Rect { rect, pen, fill } => Self::shape(c, shapes::rect(rect), pen.as_ref(), fill, true),
            RItem::RoundRect {
                rect,
                radius,
                pen,
                fill,
            } => Self::shape(c, shapes::round_rect(rect, *radius), pen.as_ref(), fill, true),
            RItem::Ellipse { rect, pen, fill } => {
                Self::shape(c, shapes::ellipse(rect), pen.as_ref(), fill, true)
            }
            RItem::Arc {
                rect,
                start,
                end,
                pen,
            } => Self::shape(
                c,
                shapes::arc(rect, *start, *end, ArcKind::Open),
                Some(pen),
                &RFill::None,
                true,
            ),
            RItem::Pie {
                rect,
                start,
                end,
                pen,
                fill,
            } => Self::shape(
                c,
                shapes::arc(rect, *start, *end, ArcKind::Pie),
                pen.as_ref(),
                fill,
                true,
            ),
            RItem::Chord {
                rect,
                start,
                end,
                pen,
                fill,
            } => Self::shape(
                c,
                shapes::arc(rect, *start, *end, ArcKind::Chord),
                pen.as_ref(),
                fill,
                true,
            ),
            RItem::Polygon {
                points,
                winding,
                pen,
                fill,
            } => Self::shape(c, shapes::polygon(points), pen.as_ref(), fill, *winding),
            RItem::Bezier {
                points,
                winding,
                pen,
                fill,
            } => {
                let closed = !matches!(fill, RFill::None);
                Self::shape(c, shapes::bezier(points, closed), pen.as_ref(), fill, *winding);
            }
            RItem::Dots { points, color } => {
                let d = (1.0 / c.scale).max(1.0);
                for p in points {
                    if let Some(path) = paint::rect_path(p.0 as f32, p.1 as f32, d, d) {
                        c.pm.fill_path(&path, &solid(*color), FillRule::Winding, c.t, Some(&c.mask));
                    }
                }
            }
            RItem::Text {
                rect,
                text,
                font,
                color,
                align,
                wrap,
                shadow,
                relief,
                angle,
            } => {
                let base = c.t.pre_translate(rect.0 as f32, rect.1 as f32).pre_rotate(-angle);
                let size = font.size.1 as f32;
                self.text(
                    c,
                    text,
                    font,
                    *align,
                    *wrap,
                    rect.2 as f32,
                    None,
                    *color,
                    base,
                    shadow.as_ref().map(|s| (s.depth as f32, s.color)),
                    *relief,
                    size,
                );
            }
            RItem::Image {
                rect,
                asset,
                fit,
                radius,
                opacity,
                animate,
                ..
            } => {
                let r = (rect.0 as f32, rect.1 as f32, rect.2 as f32, rect.3 as f32);
                // A Hover picture plays from its start while the pointer is
                // on it, and shows its first frame otherwise.
                let always = c.play;
                if *animate == Animate::Hover {
                    c.play = match (self.clock, c.ui.hover_picture) {
                        (Some(t), Some((i, since))) if i == c.index => Some(Play {
                            clock: t.saturating_sub(since),
                            offset: since,
                            hover: true,
                        }),
                        _ => None,
                    };
                }
                self.image(c, *asset, r, *fit, *radius, *opacity, c.t, true);
                c.play = always;
            }
            RItem::Card { rect, card } => self.card(c, rect, card),
            RItem::Sound { .. } => {}
            RItem::Video {
                control,
                rect,
                poster,
                fit,
                ..
            } => {
                // Its poster, or a dark box, with a play sign (D-113); the
                // terminal draws the video over it once it plays.
                let r = (rect.0 as f32, rect.1 as f32, rect.2 as f32, rect.3 as f32);
                Self::fill_rect(c, r.0, r.1, r.2, r.3, VIDEO_BOX);
                if let Some(p) = poster {
                    self.image(c, *p, r, *fit, 0, 1.0, c.t, true);
                }
                video_sign(&mut c.pm, c.t, r, false);
                Self::hit(c, *control, rect, Cursor::Hand);
            }
            RItem::AddOn { rect, .. } => {
                // A quiet panel: the terminal lays the add-on's window over
                // it (D-119), so it shows only while that opens, or when
                // the add-on isn't running.
                let r = (rect.0 as f32, rect.1 as f32, rect.2 as f32, rect.3 as f32);
                Self::fill_rect(c, r.0, r.1, r.2, r.3, ADDON_BOX);
            }
            RItem::Button {
                control,
                rect,
                look,
                icon,
                on_hover,
                on_press,
                ..
            } => self.button(c, *control, rect, look, icon.as_ref(), (*on_hover, *on_press)),
            RItem::Field {
                control,
                rect,
                kind,
                label,
                ..
            } => self.field(c, *control, rect, kind, label),
        }
    }

    /// Draws text with optional shadow and relief. `base` maps the text
    /// box's top left (before stretch) to pixels.
    #[allow(clippy::too_many_arguments)]
    fn text(
        &mut self,
        c: &mut Ctx<'_>,
        text: &str,
        font: &Font,
        align: Align,
        wrap: bool,
        width: f32,
        mark: Option<usize>,
        col: Rgba,
        base: Transform,
        shadow: Option<(f32, Rgba)>,
        relief: Relief,
        size: f32,
    ) -> f32 {
        let laid = text::layout(
            &mut self.fonts,
            &mut self.swash,
            text,
            font,
            align,
            wrap,
            width,
            mark,
        );
        let t = base.pre_scale(laid.stretch, 1.0);
        let draw = |c: &mut Ctx<'_>, dx: f32, dy: f32, color: Rgba| {
            // Offsets are in canvas units, down and to the right on screen.
            let shifted = Transform::from_translate(dx * c.scale, dy * c.scale).pre_concat(t);
            let p = solid(color);
            if let Some(g) = &laid.glyphs {
                c.pm.fill_path(g, &p, FillRule::Winding, shifted, Some(&c.mask));
            }
            for &(x, y, w, h) in &laid.bars {
                if let Some(r) = paint::rect_path(x, y, w, h) {
                    c.pm.fill_path(&r, &p, FillRule::Winding, shifted, Some(&c.mask));
                }
            }
        };
        if let Some((depth, sc)) = shadow {
            draw(c, depth, depth, sc);
        }
        let d = (size * 0.04).max(1.0);
        match relief {
            Relief::None => {}
            Relief::Raised => {
                draw(c, -d, -d, LIGHT);
                draw(c, d, d, DARK);
            }
            Relief::Lowered => {
                draw(c, -d, -d, DARK);
                draw(c, d, d, LIGHT);
            }
        }
        draw(c, 0.0, 0.0, col);
        laid.height
    }

    #[allow(clippy::too_many_arguments)]
    fn image(
        &mut self,
        c: &mut Ctx<'_>,
        asset: AssetHash,
        rect: (f32, f32, f32, f32),
        fit: Fit,
        radius: u32,
        opacity: f32,
        t: Transform,
        clip_to_canvas: bool,
    ) {
        let Some(bytes) = c.assets.asset(&asset) else {
            c.warnings.push(format!("asset {asset} not available"));
            return;
        };
        let (img, animated) = match c.play {
            Some(play) => match self
                .images
                .at(asset, &bytes, play.clock, play.hover, &mut c.warnings)
            {
                Some((img, next)) => {
                    if let Some(n) = next {
                        let n = n + play.offset;
                        c.next_change = Some(c.next_change.map_or(n, |m| m.min(n)));
                    }
                    (img, next.is_some())
                }
                None => return,
            },
            None => match self.images.get(asset, &bytes, &mut c.warnings) {
                Some(img) => (img, false),
                None => return,
            },
        };
        let it = images::fit(&img, rect, fit);
        // The area to paint: the rectangle, or the image's own bounds inside
        // it when the image does not fill it (Contain, Center).
        let (mut x, mut y, mut w, mut h) = rect;
        if matches!(fit, Fit::Contain | Fit::Center) {
            let (ix, iy) = (it.tx, it.ty);
            let (iw, ih) = (img.width() as f32 * it.sx, img.height() as f32 * it.sy);
            let (x2, y2) = ((x + w).min(ix + iw), (y + h).min(iy + ih));
            x = x.max(ix);
            y = y.max(iy);
            w = x2 - x;
            h = y2 - y;
        }
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let r = (
            x.round() as i32,
            y.round() as i32,
            w.round() as i32,
            h.round() as i32,
        );
        let path = if radius > 0 {
            shapes::round_rect(&r, (radius as i32, radius as i32))
        } else {
            paint::rect_path(x, y, w, h)
        };
        let Some(path) = path else { return };
        let spread = if fit == Fit::Tile {
            SpreadMode::Repeat
        } else {
            SpreadMode::Pad
        };
        // A still picture drawn at its size in pixels, scaled once and kept
        // (the best filter is slow, and a screen with an animated picture is
        // drawn again for each frame); an animated one's frames, which
        // change all the time, with a quicker filter.
        let device = t.pre_concat(it);
        let kept = if fit != Fit::Tile && !animated && device.kx == 0.0 && device.ky == 0.0 {
            self.images.scaled(asset, &img, device)
        } else {
            None
        };
        let paint = match &kept {
            Some((small, bx, by)) => Paint {
                // Window pixels one for one: through the path's own
                // transform back to window pixels at (bx, by).
                shader: Pattern::new(
                    small.as_ref().as_ref(),
                    spread,
                    tiny_skia::FilterQuality::Nearest,
                    opacity.clamp(0.0, 1.0),
                    t.invert()
                        .unwrap_or_default()
                        .pre_translate(*bx as f32, *by as f32),
                ),
                anti_alias: true,
                ..Paint::default()
            },
            None => Paint {
                shader: Pattern::new(
                    img.as_ref().as_ref(),
                    spread,
                    if animated {
                        tiny_skia::FilterQuality::Bilinear
                    } else {
                        tiny_skia::FilterQuality::Bicubic
                    },
                    opacity.clamp(0.0, 1.0),
                    it,
                ),
                anti_alias: true,
                ..Paint::default()
            },
        };
        let mask = if clip_to_canvas { Some(&c.mask) } else { None };
        c.pm.fill_path(&path, &paint, FillRule::Winding, t, mask);
    }

    fn hit(c: &mut Ctx<'_>, control: u32, r: &Rect, cursor: Cursor) {
        let mut p0 = tiny_skia::Point::from_xy(r.0 as f32, r.1 as f32);
        let mut p1 = tiny_skia::Point::from_xy((r.0 + r.2) as f32, (r.1 + r.3) as f32);
        c.t.map_point(&mut p0);
        c.t.map_point(&mut p1);
        if let Some(rect) = tiny_skia::Rect::from_ltrb(p0.x, p0.y, p1.x, p1.y) {
            c.hits.push(Hit {
                control,
                rect,
                cursor,
            });
        }
    }

    fn fill_rect(c: &mut Ctx<'_>, x: f32, y: f32, w: f32, h: f32, col: Rgba) {
        if let Some(p) = paint::rect_path(x, y, w, h) {
            c.pm.fill_path(&p, &solid(col), FillRule::Winding, c.t, Some(&c.mask));
        }
    }

    /// A Windows 3.1 bevel: `light` on the top and left, `dark` on the bottom and right.
    fn bevel(c: &mut Ctx<'_>, r: &Rect, b: f32, light: Rgba, dark: Rgba) {
        let (x, y, w, h) = (r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32);
        Self::fill_rect(c, x, y, w, b, light);
        Self::fill_rect(c, x, y, b, h, light);
        Self::fill_rect(c, x, y + h - b, w, b, dark);
        Self::fill_rect(c, x + w - b, y, b, h, dark);
    }

    fn focus_ring(c: &mut Ctx<'_>, r: &Rect, inset: f32) {
        let (x, y, w, h) = (
            r.0 as f32 + inset,
            r.1 as f32 + inset,
            r.2 as f32 - 2.0 * inset,
            r.3 as f32 - 2.0 * inset,
        );
        if let Some(p) = paint::rect_path(x, y, w, h) {
            // White under the black dashes: seen on a dark picture too (a
            // hotspot over one has nothing else to show the focus).
            let under = Stroke {
                width: 1.0 / c.scale,
                ..Stroke::default()
            };
            c.pm.stroke_path(&p, &solid(WHITE), &under, c.t, Some(&c.mask));
            let s = Stroke {
                width: 1.0 / c.scale,
                dash: StrokeDash::new(vec![2.0 / c.scale, 2.0 / c.scale], 0.0),
                ..Stroke::default()
            };
            c.pm.stroke_path(&p, &solid(BLACK), &s, c.t, Some(&c.mask));
        }
    }

    fn caption(&mut self, c: &mut Ctx<'_>, r: &Rect, cap: &Caption, col: Rgba, offset: f32) {
        let size = (r.3 as f32 * 0.42).clamp(8.0, 64.0);
        let font = Font {
            face: "sans".into(),
            size: (0, size.round() as u32),
            style: vec![FontStyle::Bold],
        };
        let laid_h = size * text::LINE_HEIGHT;
        let y = r.1 as f32 + (r.3 as f32 - laid_h) / 2.0 + offset;
        let base = c.t.pre_translate(r.0 as f32 + offset, y);
        self.text(
            c,
            &cap.text,
            &font,
            Align::Center,
            false,
            r.2 as f32,
            cap.underline,
            col,
            base,
            None,
            Relief::None,
            size,
        );
    }

    /// Draws a hover or press effect over a button.
    fn highlight(c: &mut Ctx<'_>, r: &Rect, h: RHighlight) {
        let radius = (r.2.min(r.3) / 8).clamp(0, 12);
        let Some(path) = shapes::round_rect(r, (radius, radius)) else {
            return;
        };
        let wash = match h {
            RHighlight::Glow => Rgba(0xff, 0xff, 0xff, 0x50),
            RHighlight::Darken => Rgba(0, 0, 0, 0x60),
            RHighlight::Tint(col) => col,
            RHighlight::Outline(col) => {
                let s = Stroke {
                    width: 2.0_f32.max(1.0 / c.scale),
                    ..Stroke::default()
                };
                c.pm.stroke_path(&path, &solid(col), &s, c.t, Some(&c.mask));
                return;
            }
        };
        c.pm.fill_path(&path, &solid(wash), FillRule::Winding, c.t, Some(&c.mask));
    }

    fn button(
        &mut self,
        c: &mut Ctx<'_>,
        control: u32,
        r: &Rect,
        look: &RButtonLook,
        icon: Option<&RIcon>,
        (on_hover, on_press): (Option<RHighlight>, Option<RHighlight>),
    ) {
        let hover = c.ui.hover == Some(control);
        let pressed = c.ui.pressed == Some(control) || c.ui.on.contains(&control);
        let b = (r.3 as f32 * 0.04).clamp(1.0, 4.0);
        // The icon takes its place; the caption is centered in what is left.
        let captioned = match look {
            RButtonLook::Raised(cap) | RButtonLook::Flat(cap) => !cap.text.is_empty(),
            _ => false,
        };
        let (cap_rect, icon_at) = match icon {
            Some(i) if !matches!(look, RButtonLook::Image { .. }) => {
                let (cr, ir) = icon_layout(r, i.size, i.place, captioned);
                (cr, Some((i.asset, ir)))
            }
            _ => (*r, None),
        };
        let draw_icon = |this: &mut Self, c: &mut Ctx<'_>, offset: f32| {
            if let Some((asset, ir)) = icon_at {
                let rr = (
                    ir.0 as f32 + offset,
                    ir.1 as f32 + offset,
                    ir.2 as f32,
                    ir.3 as f32,
                );
                this.image(c, asset, rr, Fit::Contain, 0, 1.0, c.t, true);
            }
        };
        match look {
            RButtonLook::Hotspot => draw_icon(self, c, 0.0),
            RButtonLook::Raised(cap) => {
                let (x, y, w, h) = (r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32);
                Self::fill_rect(c, x, y, w, h, BLACK);
                let inner = (r.0 + 1, r.1 + 1, r.2 - 2, r.3 - 2);
                Self::fill_rect(
                    c,
                    x + 1.0,
                    y + 1.0,
                    w - 2.0,
                    h - 2.0,
                    if hover { FACE_HOVER } else { FACE },
                );
                if pressed {
                    Self::bevel(c, &inner, b, DARK, LIGHT);
                } else {
                    Self::bevel(c, &inner, b, LIGHT, DARK);
                }
                let offset = if pressed { b } else { 0.0 };
                draw_icon(self, c, offset);
                self.caption(c, &cap_rect, cap, BLACK, offset);
            }
            RButtonLook::Flat(cap) => {
                let (x, y, w, h) = (r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32);
                let face = match (pressed, hover) {
                    (true, _) => Rgba(0, 0, 0, 0xa0),
                    (false, true) => Rgba(0xff, 0xff, 0xff, 0x40),
                    _ => Rgba(0, 0, 0, 0x60),
                };
                Self::fill_rect(c, x, y, w, h, face);
                if let Some(p) = shapes::rect(r) {
                    let s = Stroke {
                        width: (1.0 / c.scale).max(1.0),
                        ..Stroke::default()
                    };
                    c.pm.stroke_path(&p, &solid(Rgba(0xff, 0xff, 0xff, 0x80)), &s, c.t, Some(&c.mask));
                }
                draw_icon(self, c, 0.0);
                self.caption(c, &cap_rect, cap, WHITE, 0.0);
            }
            RButtonLook::Image {
                normal,
                hover: h,
                pressed: p,
            } => {
                let asset = match (pressed, hover) {
                    (true, _) => p.or(*h).unwrap_or(*normal),
                    (false, true) => h.unwrap_or(*normal),
                    _ => *normal,
                };
                let rr = (r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32);
                self.image(c, asset, rr, Fit::Stretch, 0, 1.0, c.t, true);
            }
        }
        let effect = if pressed {
            on_press.or(on_hover)
        } else if hover {
            on_hover
        } else {
            None
        };
        if let Some(h) = effect {
            Self::highlight(c, r, h);
        }
        if c.ui.focus == Some(control) {
            Self::focus_ring(c, r, b + 2.0);
        }
        Self::hit(c, control, r, Cursor::Hand);
    }

    fn field(&mut self, c: &mut Ctx<'_>, control: u32, r: &Rect, kind: &FieldKind, label: &str) {
        let (x, y, w, h) = (r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32);
        let value = c.ui.values.get(&control).cloned().unwrap_or_default();
        let size = match kind {
            FieldKind::MultiLine { .. } => 20.0_f32.min(h * 0.8),
            _ => (h * 0.5).clamp(8.0, 48.0),
        };
        let font = Font {
            face: "sans".into(),
            size: (0, size.round() as u32),
            style: Vec::new(),
        };
        let pad = (h * 0.15).clamp(2.0, 12.0);
        match kind {
            FieldKind::Check => {
                // A silver panel with a box and the label, as on a 1990s dialog.
                Self::fill_rect(c, x, y, w, h, FACE);
                let bx = h * 0.7;
                let br = (
                    r.0 + pad as i32,
                    r.1 + ((h - bx) / 2.0) as i32,
                    bx as i32,
                    bx as i32,
                );
                Self::fill_rect(c, br.0 as f32, br.1 as f32, bx, bx, WHITE);
                Self::bevel(c, &br, 1.5, DARK, LIGHT);
                if c.ui.on.contains(&control) {
                    let pen = RPen {
                        color: BLACK,
                        width: (bx * 0.12).max(1.0) as u32,
                        style: thea_screen::types::PenStyle::Solid,
                    };
                    let (cx, cy) = (br.0 as f32, br.1 as f32);
                    let tick = [
                        ((cx + bx * 0.2) as i32, (cy + bx * 0.5) as i32),
                        ((cx + bx * 0.42) as i32, (cy + bx * 0.75) as i32),
                        ((cx + bx * 0.8) as i32, (cy + bx * 0.25) as i32),
                    ];
                    Self::shape(c, shapes::polyline(&tick), Some(&pen), &RFill::None, true);
                }
                let lx = x + pad * 2.0 + bx;
                let base = c.t.pre_translate(lx, y + (h - size * text::LINE_HEIGHT) / 2.0);
                self.text(
                    c,
                    label,
                    &font,
                    Align::Left,
                    false,
                    w - (lx - x),
                    None,
                    BLACK,
                    base,
                    None,
                    Relief::None,
                    size,
                );
            }
            _ => {
                Self::fill_rect(c, x, y, w, h, WHITE);
                Self::bevel(c, r, 2.0_f32.min(h / 8.0).max(1.0), DARK, LIGHT);
                let shown = match kind {
                    FieldKind::Password => "\u{2022}".repeat(value.chars().count()),
                    _ => value.clone(),
                };
                let (txt, col) = if shown.is_empty() {
                    (label.to_string(), DARK)
                } else {
                    (shown, BLACK)
                };
                let multi = matches!(kind, FieldKind::MultiLine { .. });
                let ty = if multi {
                    y + pad
                } else {
                    y + (h - size * text::LINE_HEIGHT) / 2.0
                };
                let mut tw = w - 2.0 * pad;
                if let FieldKind::Choice(_) = kind {
                    tw -= h;
                    let ar = (r.0 + r.2 - r.3, r.1, r.3, r.3);
                    Self::fill_rect(c, ar.0 as f32, y, h, h, FACE);
                    Self::bevel(c, &ar, 2.0_f32.min(h / 8.0).max(1.0), LIGHT, DARK);
                    let (ax, ay, s) = (ar.0 as f32 + h / 2.0, y + h / 2.0, h * 0.18);
                    let tri = [
                        ((ax - s) as i32, (ay - s / 2.0) as i32),
                        ((ax + s) as i32, (ay - s / 2.0) as i32),
                        (ax as i32, (ay + s / 2.0) as i32),
                    ];
                    let fill = RFill::Solid(BLACK);
                    Self::shape(c, shapes::polygon(&tri), None, &fill, true);
                }
                if c.ui.selected_all == Some(control) && c.ui.focus == Some(control) && !value.is_empty() {
                    let lines = if multi {
                        (h - 2.0 * pad) / (size * text::LINE_HEIGHT)
                    } else {
                        1.0
                    };
                    Self::fill_rect(
                        c,
                        x + pad * 0.5,
                        ty,
                        tw + pad,
                        size * text::LINE_HEIGHT * lines.max(1.0).floor(),
                        SELECTED,
                    );
                }
                // One line stays inside its box (#138 T5).
                let txt = if multi {
                    txt
                } else {
                    let typing = c.ui.focus == Some(control);
                    text::fit_line(&mut self.fonts, &mut self.swash, &txt, &font, tw, typing)
                };
                let base = c.t.pre_translate(x + pad, ty);
                self.text(
                    c,
                    &txt,
                    &font,
                    Align::Left,
                    multi,
                    tw,
                    None,
                    col,
                    base,
                    None,
                    Relief::None,
                    size,
                );
            }
        }
        if c.ui.focus == Some(control) {
            Self::focus_ring(c, r, 3.0);
        }
        let cursor = match kind {
            FieldKind::Check | FieldKind::Choice(_) => Cursor::Hand,
            _ => Cursor::Text,
        };
        Self::hit(c, control, r, cursor);
    }

    fn card(&mut self, c: &mut Ctx<'_>, r: &Rect, card: &str) {
        let radius = (r.2.min(r.3) / 10).max(2);
        let path = shapes::round_rect(r, (radius, radius));
        let pen = RPen {
            color: BLACK,
            width: 1,
            style: thea_screen::types::PenStyle::Solid,
        };
        if card.starts_with("BACK") {
            let fill = RFill::Hatch(
                thea_screen::types::HatchKind::DiagonalCross,
                Rgba(0x40, 0x60, 0xc0, 0xff),
                Some(Rgba(0x10, 0x20, 0x70, 0xff)),
            );
            Self::shape(c, path, Some(&pen), &fill, true);
            return;
        }
        Self::shape(c, path, Some(&pen), &RFill::Solid(WHITE), true);
        let (label, col) = if card.starts_with("JOKER") {
            ("JOKER".to_string(), BLACK)
        } else {
            let (rank, suit) = card.split_at(card.len() - 1);
            let (sym, col) = match suit {
                "S" => ('\u{2660}', BLACK),
                "H" => ('\u{2665}', Rgba(0xc0, 0, 0, 0xff)),
                "D" => ('\u{2666}', Rgba(0xc0, 0, 0, 0xff)),
                _ => ('\u{2663}', BLACK),
            };
            (format!("{rank}{sym}"), col)
        };
        let size = (r.2.min(r.3) as f32 * 0.3).max(6.0);
        let font = Font {
            face: "serif".into(),
            size: (0, size.round() as u32),
            style: vec![FontStyle::Bold],
        };
        let base = c.t.pre_translate(
            r.0 as f32,
            r.1 as f32 + (r.3 as f32 - size * text::LINE_HEIGHT) / 2.0,
        );
        self.text(
            c,
            &label,
            &font,
            Align::Center,
            false,
            r.2 as f32,
            None,
            col,
            base,
            None,
            Relief::None,
            size,
        );
    }
}

/// Where a button's icon and caption go: (the caption's rectangle, the
/// icon's). The icon keeps a margin from the edge and shrinks to fit; with
/// no caption it sits in the middle.
pub fn icon_layout(r: &Rect, size: u32, place: IconPlace, captioned: bool) -> (Rect, Rect) {
    let (x, y, w, h) = *r;
    let pad = (h / 8).clamp(2, 12);
    let room_h = if captioned && place == IconPlace::Above {
        // Leave the caption at least a third of the height.
        h - 2 * pad - h / 3
    } else {
        h - 2 * pad
    };
    let s = i32::try_from(size)
        .unwrap_or(i32::MAX)
        .min(room_h)
        .min(w - 2 * pad)
        .max(1);
    if !captioned {
        return (*r, (x + (w - s) / 2, y + (h - s) / 2, s, s));
    }
    match place {
        IconPlace::Left => ((x + pad + s, y, w - pad - s, h), (x + pad, y + (h - s) / 2, s, s)),
        IconPlace::Right => ((x, y, w - pad - s, h), (x + w - pad - s, y + (h - s) / 2, s, s)),
        IconPlace::Above => ((x, y + pad + s, w, h - pad - s), (x + (w - s) / 2, y + pad, s, s)),
    }
}

/// Fills the margins around the canvas with the canvas's own edges, carried
/// outward: each row (or column) takes the color along the canvas edge beside
/// it, softened along the edge, and darkens a little toward the window's
/// side. A sky stays a sky out to the window's edge, and every screen's
/// margins match its own picture.
fn carry_edges(pm: &mut Pixmap, canvas: tiny_skia::Rect) {
    let (w, h) = (pm.width() as usize, pm.height() as usize);
    let x0 = (canvas.left().round().max(0.0) as usize).min(w);
    let x1 = (canvas.right().round().max(0.0) as usize).min(w);
    let y0 = (canvas.top().round().max(0.0) as usize).min(h);
    let y1 = (canvas.bottom().round().max(0.0) as usize).min(h);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let px = pm.pixels_mut();
    // The average of a band of pixels, as straight RGB.
    let band =
        |px: &[tiny_skia::PremultipliedColorU8], xs: std::ops::Range<usize>, ys: std::ops::Range<usize>| {
            let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
            for y in ys {
                for x in xs.clone() {
                    let p = px[y * w + x].demultiply();
                    r += u32::from(p.red());
                    g += u32::from(p.green());
                    b += u32::from(p.blue());
                    n += 1;
                }
            }
            let n = n.max(1) as f32;
            [r as f32 / n, g as f32 / n, b as f32 / n]
        };
    // Softens a line of colors with a running average (radius in pixels).
    let soften = |line: Vec<[f32; 3]>, radius: usize| -> Vec<[f32; 3]> {
        (0..line.len())
            .map(|i| {
                let (a, b) = (i.saturating_sub(radius), (i + radius + 1).min(line.len()));
                let mut s = [0.0f32; 3];
                for c in &line[a..b] {
                    for k in 0..3 {
                        s[k] += c[k];
                    }
                }
                s.map(|v| v / (b - a) as f32)
            })
            .collect()
    };
    let put = |px: &mut [tiny_skia::PremultipliedColorU8], x: usize, y: usize, c: [f32; 3], dark: f32| {
        let f = 1.0 - 0.3 * dark;
        let [r, g, b] = c.map(|v| (v * f).round().clamp(0.0, 255.0) as u8);
        if let Some(p) = tiny_skia::PremultipliedColorU8::from_rgba(r, g, b, 255) {
            px[y * w + x] = p;
        }
    };
    let depth = 6;
    let radius = ((y1 - y0).max(x1 - x0) / 40).max(4);
    if x0 > 0 || x1 < w {
        // Margins at the sides.
        let left = soften(
            (y0..y1)
                .map(|y| band(px, x0..(x0 + depth).min(x1), y..y + 1))
                .collect(),
            radius,
        );
        let right = soften(
            (y0..y1)
                .map(|y| band(px, x1.saturating_sub(depth).max(x0)..x1, y..y + 1))
                .collect(),
            radius,
        );
        for y in 0..h {
            let i = y.clamp(y0, y1 - 1) - y0;
            for x in 0..x0 {
                put(px, x, y, left[i], (x0 - x) as f32 / x0 as f32);
            }
            for x in x1..w {
                put(px, x, y, right[i], (x + 1 - x1) as f32 / (w - x1) as f32);
            }
        }
    }
    if y0 > 0 || y1 < h {
        // Margins above and below.
        let top = soften(
            (x0..x1)
                .map(|x| band(px, x..x + 1, y0..(y0 + depth).min(y1)))
                .collect(),
            radius,
        );
        let bottom = soften(
            (x0..x1)
                .map(|x| band(px, x..x + 1, y1.saturating_sub(depth).max(y0)..y1))
                .collect(),
            radius,
        );
        for x in 0..w {
            let i = x.clamp(x0, x1 - 1) - x0;
            for y in 0..y0 {
                put(px, x, y, top[i], (y0 - y) as f32 / y0 as f32);
            }
            for y in y1..h {
                put(px, x, y, bottom[i], (y + 1 - y1) as f32 / (h - y1) as f32);
            }
        }
    }
}
