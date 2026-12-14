//! Rich-text documents (content.md §1) laid out with cosmic-text and drawn
//! as glyph outlines, like screen text (D-25). A document is laid out once
//! for a width; [`Page::draw`] then draws any part of it, so a long
//! document scrolls without drawing all of it. The page also says where
//! every character and block is, for the editor's caret and selection.

use crate::fonts::Fonts;
use crate::paint::{rect_path, solid};
use crate::text::LINE_HEIGHT;
use cosmic_text::{Attrs, Buffer, Command, Family, Metrics, Shaping, Style, SwashCache, Weight, Wrap};
use retrobbs_rtext::{Align, Block, Doc, List, Run, Source};
use retrobbs_screen::Rgba;
use retrobbs_screen::color::parse_color;
use std::sync::Arc;
use tiny_skia::{FillRule, Path, PathBuilder, Pixmap, PixmapPaint, Transform};

/// The reader's colors and normal text size.
#[derive(Debug, Clone)]
pub struct Theme {
    pub paper: Rgba,
    pub ink: Rgba,
    pub faint: Rgba,
    pub link: Rgba,
    pub code_paper: Rgba,
    pub table_head: Rgba,
    /// Normal text size in pixels at scale 1.
    pub size: f32,
    /// The face for text with no font of its own.
    pub face: String,
}

impl Default for Theme {
    fn default() -> Theme {
        Theme {
            paper: Rgba(0xfb, 0xf8, 0xee, 0xff),
            ink: Rgba(0x10, 0x10, 0x18, 0xff),
            faint: Rgba(0x90, 0x88, 0x78, 0xff),
            link: Rgba(0x10, 0x30, 0xb0, 0xff),
            code_paper: Rgba(0xec, 0xe6, 0xd6, 0xff),
            table_head: Rgba(0xe2, 0xd8, 0xbc, 0xff),
            size: 18.0,
            face: "sans".into(),
        }
    }
}

/// Finds a picture for an image block: decoded, or `None` to show its
/// caption instead.
pub type Pictures<'a> = &'a mut dyn FnMut(&Source) -> Option<Arc<Pixmap>>;

/// A rectangle on the page, at least one unit each way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Area {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Area {
        Area {
            x,
            y,
            w: w.max(1.0),
            h: h.max(1.0),
        }
    }

    pub fn left(&self) -> f32 {
        self.x
    }

    pub fn top(&self) -> f32 {
        self.y
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn width(&self) -> f32 {
        self.w
    }

    pub fn height(&self) -> f32 {
        self.h
    }

    /// How far a point is from the area (0 inside), counting height more.
    fn distance(&self, x: f32, y: f32) -> f32 {
        let dx = (self.left() - x).max(x - self.right()).max(0.0);
        let dy = (self.top() - y).max(y - self.bottom()).max(0.0);
        dx + dy * 4.0
    }
}

/// A link's place on the page.
#[derive(Debug, Clone)]
pub struct Link {
    pub rect: tiny_skia::Rect,
    pub url: String,
}

/// One line of a text box: where it is, and the x of each character
/// boundary by byte offset into the box's text.
#[derive(Debug, Clone)]
pub struct LineBox {
    pub top: f32,
    pub height: f32,
    /// `(offset, x)`, offsets rising.
    pub stops: Vec<(usize, f32)>,
}

impl LineBox {
    fn first(&self) -> usize {
        self.stops.first().map_or(0, |s| s.0)
    }

    fn last(&self) -> usize {
        self.stops.last().map_or(0, |s| s.0)
    }
}

/// A piece of text the editor can put the caret in: a paragraph, heading,
/// list item, code block or table cell, in document order.
#[derive(Debug, Clone)]
pub struct TextBox {
    pub rect: Area,
    pub lines: Vec<LineBox>,
}

/// Where a block is, in document order with quotes flattened (the
/// editor's order). `whole` marks rules and pictures.
#[derive(Debug, Clone)]
pub struct BlockBox {
    pub rect: Area,
    pub whole: bool,
}

/// What a point on the page is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// Text box `n`, at a byte offset.
    Text(usize, usize),
    /// A rule or picture: block `n`.
    Block(usize),
}

#[derive(Debug)]
enum Op {
    Fill {
        path: Path,
        color: Rgba,
    },
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: Rgba,
    },
    Image {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        pixmap: Arc<Pixmap>,
    },
}

impl Op {
    fn span(&self) -> (f32, f32) {
        match self {
            Op::Fill { path, .. } => (path.bounds().top(), path.bounds().bottom()),
            Op::Rect { y, h, .. } | Op::Image { y, h, .. } => (*y, y + h),
        }
    }
}

/// A laid-out document.
#[derive(Debug)]
pub struct Page {
    pub width: f32,
    pub height: f32,
    pub links: Vec<Link>,
    pub texts: Vec<TextBox>,
    pub blocks: Vec<BlockBox>,
    paper: Rgba,
    ops: Vec<Op>,
}

fn contains(r: &tiny_skia::Rect, x: f32, y: f32) -> bool {
    x >= r.left() && x < r.right() && y >= r.top() && y < r.bottom()
}

impl Page {
    /// The link under a point in page coordinates.
    pub fn link_at(&self, x: f32, y: f32) -> Option<&str> {
        self.links
            .iter()
            .find(|l| contains(&l.rect, x, y))
            .map(|l| l.url.as_str())
    }

    /// The text position or whole block nearest a point.
    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        let mut best: Option<(f32, Hit)> = None;
        for (i, b) in self.blocks.iter().enumerate().filter(|(_, b)| b.whole) {
            let d = b.rect.distance(x, y);
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, Hit::Block(i)));
            }
        }
        for (i, t) in self.texts.iter().enumerate() {
            let d = t.rect.distance(x, y);
            if best.is_none_or(|(bd, _)| d <= bd) {
                best = Some((d, Hit::Text(i, self.offset_in(i, x, y))));
            }
        }
        best.map(|(_, h)| h)
    }

    /// The offset in text box `i` nearest a point.
    pub fn offset_in(&self, i: usize, x: f32, y: f32) -> usize {
        let Some(t) = self.texts.get(i) else { return 0 };
        let line = t
            .lines
            .iter()
            .min_by(|a, b| {
                let da = (a.top - y).max(y - a.top - a.height).max(0.0);
                let db = (b.top - y).max(y - b.top - b.height).max(0.0);
                da.total_cmp(&db)
            })
            .or(t.lines.first());
        let Some(line) = line else { return 0 };
        line.stops
            .iter()
            .min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs()))
            .map_or(0, |s| s.0)
    }

    /// The line holding an offset: a wrapped line's end belongs to it, not
    /// to the next line, only if nothing follows.
    fn line_of(&self, i: usize, offset: usize) -> Option<&LineBox> {
        let t = self.texts.get(i)?;
        t.lines
            .iter()
            .find(|l| offset >= l.first() && offset < l.last())
            .or_else(|| {
                t.lines
                    .iter()
                    .rev()
                    .find(|l| offset >= l.first() && offset <= l.last())
            })
            .or(t.lines.last())
    }

    /// The caret at an offset of text box `i`: x, top and height.
    pub fn caret(&self, i: usize, offset: usize) -> Option<(f32, f32, f32)> {
        let line = self.line_of(i, offset)?;
        let x = line
            .stops
            .iter()
            .rev()
            .find(|s| s.0 <= offset)
            .or(line.stops.first())
            .map_or(0.0, |s| s.1);
        Some((x, line.top, line.height))
    }

    /// Rectangles covering a range of text box `i`, a line each (for the
    /// selection and spelling underlines).
    pub fn ranges(&self, i: usize, start: usize, end: usize) -> Vec<Area> {
        let Some(t) = self.texts.get(i) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for l in &t.lines {
            let (a, b) = (start.max(l.first()), end.min(l.last()));
            if a > b || (a == b && start != end) {
                continue;
            }
            let x_at = |o: usize| l.stops.iter().rev().find(|s| s.0 <= o).map_or(0.0, |s| s.1);
            let (x0, x1) = (x_at(a), x_at(b));
            out.push(Area::new(x0.min(x1), l.top, (x1 - x0).abs(), l.height));
        }
        out
    }

    /// Draws the part of the page from `top` (page units) into `w`×`h`
    /// pixels, at `scale` pixels a page unit.
    pub fn draw(&self, top: f32, w: u32, h: u32, scale: f32) -> Option<Pixmap> {
        let mut pm = Pixmap::new(w.max(1), h.max(1))?;
        pm.fill(crate::paint::color(self.paper));
        let t = Transform::from_scale(scale, scale).pre_translate(0.0, -top);
        let bottom = top + h as f32 / scale;
        for op in &self.ops {
            let (a, b) = op.span();
            if b < top || a > bottom {
                continue;
            }
            match op {
                Op::Fill { path, color } => pm.fill_path(path, &solid(*color), FillRule::Winding, t, None),
                Op::Rect { x, y, w, h, color } => {
                    if let Some(p) = rect_path(*x, *y, *w, *h) {
                        pm.fill_path(&p, &solid(*color), FillRule::Winding, t, None);
                    }
                }
                Op::Image { x, y, w, h, pixmap } => {
                    let sx = w / pixmap.width() as f32;
                    let sy = h / pixmap.height() as f32;
                    let paint = PixmapPaint {
                        quality: tiny_skia::FilterQuality::Bilinear,
                        ..PixmapPaint::default()
                    };
                    let it = t.pre_translate(*x, *y).pre_scale(sx, sy);
                    pm.draw_pixmap(0, 0, pixmap.as_ref().as_ref(), &paint, it, None);
                }
            }
        }
        Some(pm)
    }
}

/// Lays `doc` out `width` page units wide.
pub fn layout(
    fonts: &mut Fonts,
    cache: &mut SwashCache,
    doc: &Doc,
    width: f32,
    theme: &Theme,
    pictures: Pictures,
) -> Page {
    let mut l = Layout {
        fonts,
        cache,
        theme,
        pictures,
        ops: Vec::new(),
        links: Vec::new(),
        texts: Vec::new(),
        boxes: Vec::new(),
    };
    let margin = theme.size * 1.2;
    let width = width.max(theme.size * 8.0);
    let y = l.blocks(&doc.blocks, margin, margin, width - 2.0 * margin, 0);
    Page {
        width,
        height: y + margin,
        links: l.links,
        texts: l.texts,
        blocks: l.boxes,
        paper: theme.paper,
        ops: l.ops,
    }
}

struct Layout<'a, 'p> {
    fonts: &'a mut Fonts,
    cache: &'a mut SwashCache,
    theme: &'a Theme,
    pictures: Pictures<'p>,
    ops: Vec<Op>,
    links: Vec<Link>,
    texts: Vec<TextBox>,
    boxes: Vec<BlockBox>,
}

/// How a text block looks before its runs' own styles.
struct Base<'s> {
    size: f32,
    bold: bool,
    face: &'s str,
    align: Align,
    /// Recorded as a text box the caret can go in (not list marks or
    /// picture captions).
    content: bool,
}

impl Layout<'_, '_> {
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Rgba) {
        if w > 0.0 && h > 0.0 {
            self.ops.push(Op::Rect { x, y, w, h, color });
        }
    }

    fn block_box(&mut self, x: f32, top: f32, w: f32, bottom: f32, whole: bool) {
        let rect = Area::new(x, top, w, bottom - top);
        self.boxes.push(BlockBox { rect, whole });
    }

    /// Lays out `blocks` from `y`; returns the y after them.
    fn blocks(&mut self, blocks: &[Block], x: f32, mut y: f32, w: f32, quote: usize) -> f32 {
        let s = self.theme.size;
        let gap = s * 0.6;
        let face = self.theme.face.clone();
        let mut numbers: Vec<u32> = Vec::new();
        for (i, b) in blocks.iter().enumerate() {
            match b {
                Block::Item {
                    list: List::Number,
                    depth,
                    ..
                } => {
                    let d = *depth as usize;
                    numbers.resize(d + 1, 0);
                    numbers[d] += 1;
                }
                Block::Item { depth, .. } => numbers.truncate(*depth as usize),
                _ => numbers.clear(),
            }
            let next_is_item = matches!(blocks.get(i + 1), Some(Block::Item { .. }));
            let base = |size: f32, bold: bool, align: Align| Base {
                size,
                bold,
                face: "",
                align,
                content: true,
            };
            let top = y;
            match b {
                Block::Para { align, runs } => {
                    let h = self.text(
                        runs,
                        x,
                        y,
                        w,
                        &Base {
                            face: &face,
                            ..base(s, false, *align)
                        },
                    );
                    self.block_box(x, top, w, y + h, false);
                    y += h + gap;
                }
                Block::Heading { level, align, runs } => {
                    let size = match level {
                        1 => s * 1.8,
                        2 => s * 1.4,
                        _ => s * 1.15,
                    };
                    if i > 0 {
                        y += s * 0.4;
                    }
                    let h = self.text(
                        runs,
                        x,
                        y,
                        w,
                        &Base {
                            face: &face,
                            ..base(size, true, *align)
                        },
                    );
                    self.block_box(x, top, w, y + h, false);
                    y += h + gap;
                }
                Block::Item {
                    list,
                    depth,
                    align,
                    runs,
                } => {
                    let indent = s * 1.6 * (*depth as f32 + 1.0);
                    let mark = match list {
                        List::Bullet => ["•", "◦", "▪"][*depth as usize % 3].to_string(),
                        List::Number => format!("{}.", numbers.last().copied().unwrap_or(1)),
                    };
                    let mark_w = s * 1.4;
                    let mark_base = Base {
                        face: &face,
                        content: false,
                        ..base(s, false, Align::Right)
                    };
                    self.text(
                        &[Run::plain(mark)],
                        x + indent - mark_w - s * 0.3,
                        y,
                        mark_w,
                        &mark_base,
                    );
                    let h = self.text(
                        runs,
                        x + indent,
                        y,
                        w - indent,
                        &Base {
                            face: &face,
                            ..base(s, false, *align)
                        },
                    );
                    self.block_box(x, top, w, y + h, false);
                    y += h + if next_is_item { s * 0.25 } else { gap };
                }
                Block::Quote(inner) => {
                    let indent = s * 1.2;
                    y = self.blocks(inner, x + indent, y, w - indent, quote + 1);
                    let bar = (s * 0.18).max(2.0);
                    self.rect(x + s * 0.2, top, bar, (y - gap - top).max(s), self.theme.faint);
                    if quote == 0 {
                        y += s * 0.2;
                    }
                }
                Block::Code(code) => {
                    let pad = s * 0.5;
                    let at = self.ops.len();
                    let code_base = Base {
                        face: "mono",
                        ..base(s * 0.9, false, Align::Left)
                    };
                    let h = self.text(
                        &[Run::plain(code.clone())],
                        x + pad,
                        y + pad,
                        w - 2.0 * pad,
                        &code_base,
                    );
                    // The background goes under the text already laid out.
                    self.ops.insert(
                        at,
                        Op::Rect {
                            x,
                            y,
                            w,
                            h: h + 2.0 * pad,
                            color: self.theme.code_paper,
                        },
                    );
                    self.block_box(x, top, w, y + h + 2.0 * pad, false);
                    y += h + 2.0 * pad + gap;
                }
                Block::Rule => {
                    self.rect(x, y + s * 0.4, w, (s * 0.08).max(1.0), self.theme.faint);
                    self.block_box(x, top, w, y + s * 0.8, true);
                    y += s + gap * 0.5;
                }
                Block::Image { source, alt, align } => {
                    if let Some(pm) = (self.pictures)(source) {
                        // Natural size, made smaller to fit the width.
                        let (pw, ph) = (pm.width() as f32, pm.height() as f32);
                        let k = (w / pw).min(1.0);
                        let (iw, ih) = (pw * k, ph * k);
                        let ix = match align {
                            Align::Center => x + (w - iw) / 2.0,
                            Align::Right => x + w - iw,
                            _ => x,
                        };
                        self.ops.push(Op::Image {
                            x: ix,
                            y,
                            w: iw,
                            h: ih,
                            pixmap: pm,
                        });
                        self.block_box(ix, top, iw, y + ih, true);
                        y += ih + gap;
                    } else {
                        let label = match (source, alt.is_empty()) {
                            (_, false) => format!("[picture: {alt}]"),
                            (Source::Asset(n), true) => format!("[picture: {n}]"),
                            (Source::Attachment(n), true) => format!("[attached picture {}]", n + 1),
                        };
                        let st = retrobbs_rtext::Style {
                            italic: true,
                            color: Some("gray".into()),
                            ..Default::default()
                        };
                        let caption = Base {
                            face: &face,
                            content: false,
                            ..base(s, false, *align)
                        };
                        let h = self.text(&[Run::styled(label, st)], x, y, w, &caption);
                        self.block_box(x, top, w, y + h, true);
                        y += h + gap;
                    }
                }
                Block::Table { header, rows } => {
                    let end = self.table(rows, *header, x, y, w);
                    self.block_box(x, top, w, end, false);
                    y = end + gap;
                }
            }
        }
        y
    }

    fn table(&mut self, rows: &[Vec<Vec<Run>>], header: bool, x: f32, mut y: f32, w: f32) -> f32 {
        let s = self.theme.size;
        let cols = rows.iter().map(Vec::len).max().unwrap_or(0).max(1);
        let col_w = w / cols as f32;
        let pad = s * 0.35;
        let line = (s * 0.06).max(1.0);
        let face = self.theme.face.clone();
        let top = y;
        for (r, row) in rows.iter().enumerate() {
            let head = header && r == 0;
            let at = self.ops.len();
            let mut h: f32 = s * LINE_HEIGHT;
            for (c, cell) in row.iter().enumerate() {
                let base = Base {
                    size: s,
                    bold: head,
                    face: &face,
                    align: Align::Left,
                    content: true,
                };
                let cx = x + c as f32 * col_w;
                h = h.max(self.text(cell, cx + pad, y + pad, col_w - 2.0 * pad, &base));
            }
            let row_h = h + 2.0 * pad;
            if head {
                self.ops.insert(
                    at,
                    Op::Rect {
                        x,
                        y,
                        w,
                        h: row_h,
                        color: self.theme.table_head,
                    },
                );
            }
            y += row_h;
            self.rect(x, y - line / 2.0, w, line, self.theme.faint);
        }
        // The frame and the lines between columns.
        let faint = self.theme.faint;
        self.rect(x, top - line / 2.0, w, line, faint);
        for c in 0..=cols {
            let cx = (x + c as f32 * col_w - line / 2.0).min(x + w - line);
            self.rect(cx.max(x), top, line, y - top, faint);
        }
        y
    }

    /// Lays out runs in a box `w` wide at (`x`, `y`); returns its height.
    fn text(&mut self, runs: &[Run], x: f32, y: f32, w: f32, base: &Base) -> f32 {
        let theme = self.theme;
        let line_of = |size: f32| Metrics::new(size, size * LINE_HEIGHT);
        let empty_h = base.size * LINE_HEIGHT;
        let align_x = match base.align {
            Align::Center => x + w / 2.0,
            Align::Right => x + w,
            _ => x,
        };
        if runs.iter().all(|r| r.text.is_empty()) {
            if base.content {
                self.texts.push(TextBox {
                    rect: Area::new(x, y, w, empty_h),
                    lines: vec![LineBox {
                        top: y,
                        height: empty_h,
                        stops: vec![(0, align_x)],
                    }],
                });
            }
            return empty_h;
        }
        // Byte offsets where each line (between `\n`) starts.
        let joined: String = runs.iter().map(|r| r.text.as_str()).collect();
        let mut line_starts = vec![0];
        line_starts.extend(joined.match_indices('\n').map(|(i, _)| i + 1));
        // Families first: the spans borrow them.
        let families: Vec<String> = runs
            .iter()
            .map(|r| self.fonts.family(r.style.font.as_deref().unwrap_or(base.face)))
            .collect();
        let spans = runs
            .iter()
            .enumerate()
            .filter(|(_, r)| !r.text.is_empty())
            .map(|(i, r)| {
                let st = &r.style;
                let mut a = Attrs::new()
                    .family(Family::Name(&families[i]))
                    .metadata(i)
                    .metrics(line_of(base.size * st.size.scale()));
                if st.bold || base.bold {
                    a = a.weight(Weight::BOLD);
                }
                if st.italic {
                    a = a.style(Style::Italic);
                }
                (r.text.as_str(), a)
            });
        let fs = &mut self.fonts.system;
        let mut buf = Buffer::new(fs, line_of(base.size));
        buf.set_wrap(Wrap::WordOrGlyph);
        buf.set_tab_width(4);
        buf.set_size(Some(w.max(1.0)), None);
        let align = match base.align {
            Align::Left => cosmic_text::Align::Left,
            Align::Center => cosmic_text::Align::Center,
            Align::Right => cosmic_text::Align::Right,
            Align::Justify => cosmic_text::Align::Justified,
        };
        let default = Attrs::new().family(Family::Name(&families[0]));
        buf.set_rich_text(spans, &default, Shaping::Advanced, Some(align));
        buf.shape_until_scroll(fs, false);

        let mut height: f32 = 0.0;
        let mut back = Vec::new();
        let mut front = Vec::new();
        let mut lines = Vec::new();
        for line in buf.layout_runs() {
            height = height.max(line.line_top + line.line_height);
            let start = line_starts.get(line.line_i).copied().unwrap_or(0);
            // Character boundaries for the caret.
            let mut stops: Vec<(usize, f32)> = Vec::new();
            for g in line.glyphs {
                stops.push((start + g.start, x + g.x));
            }
            match line.glyphs.last() {
                Some(g) => stops.push((start + g.end, x + g.x + g.w)),
                None => stops.push((start, align_x)),
            }
            // The end of a line that a `\n` ends is the `\n` itself.
            stops.sort_by_key(|s| s.0);
            stops.dedup_by_key(|s| s.0);
            lines.push(LineBox {
                top: y + line.line_top,
                height: line.line_height,
                stops,
            });
            // Glyphs grouped into pieces of one run each.
            let mut i = 0;
            while i < line.glyphs.len() {
                let meta = line.glyphs[i].metadata;
                let mut j = i;
                while j < line.glyphs.len() && line.glyphs[j].metadata == meta {
                    j += 1;
                }
                let piece = &line.glyphs[i..j];
                i = j;
                let Some(run) = runs.get(meta) else { continue };
                let st = &run.style;
                let left = piece.iter().map(|g| g.x).fold(f32::MAX, f32::min);
                let right = piece.iter().map(|g| g.x + g.w).fold(f32::MIN, f32::max);
                let size = base.size * st.size.scale();
                let color = if st.link.is_some() {
                    theme.link
                } else {
                    st.color.as_deref().and_then(parse_color).unwrap_or(theme.ink)
                };
                if let Some(hl) = st.highlight.as_deref().and_then(parse_color) {
                    back.push(Op::Rect {
                        x: x + left,
                        y: y + line.line_top,
                        w: right - left,
                        h: line.line_height,
                        color: hl,
                    });
                }
                let mut pb = PathBuilder::new();
                for g in piece {
                    let ox = x + g.x + g.font_size * g.x_offset;
                    let oy = y + line.line_y - g.font_size * g.y_offset;
                    if let Some(cmds) = self
                        .cache
                        .get_outline_commands(fs, g.physical((0.0, 0.0), 1.0).cache_key)
                    {
                        for c in cmds {
                            match *c {
                                Command::MoveTo(a) => pb.move_to(ox + a.x, oy - a.y),
                                Command::LineTo(a) => pb.line_to(ox + a.x, oy - a.y),
                                Command::QuadTo(b, a) => pb.quad_to(ox + b.x, oy - b.y, ox + a.x, oy - a.y),
                                Command::CurveTo(b, c2, a) => {
                                    pb.cubic_to(ox + b.x, oy - b.y, ox + c2.x, oy - c2.y, ox + a.x, oy - a.y)
                                }
                                Command::Close => pb.close(),
                            }
                        }
                    }
                }
                if let Some(path) = pb.finish() {
                    front.push(Op::Fill { path, color });
                }
                let bar = (size * 0.06).max(1.0);
                if (st.underline || st.link.is_some()) && right > left {
                    front.push(Op::Rect {
                        x: x + left,
                        y: y + line.line_y + size * 0.12,
                        w: right - left,
                        h: bar,
                        color,
                    });
                }
                if st.strike && right > left {
                    front.push(Op::Rect {
                        x: x + left,
                        y: y + line.line_y - size * 0.3,
                        w: right - left,
                        h: bar,
                        color,
                    });
                }
                if let (Some(url), Some(rect)) = (
                    &st.link,
                    tiny_skia::Rect::from_xywh(x + left, y + line.line_top, right - left, line.line_height),
                ) {
                    self.links.push(Link {
                        rect,
                        url: url.clone(),
                    });
                }
            }
        }
        // A trailing `\n` leaves an empty last line, which has no run.
        if joined.ends_with('\n') {
            let top = lines.last().map_or(y, |l: &LineBox| l.top + l.height);
            lines.push(LineBox {
                top,
                height: empty_h,
                stops: vec![(joined.len(), align_x)],
            });
            height = height.max(top - y + empty_h);
        }
        self.ops.extend(back);
        self.ops.extend(front);
        let height = height.max(empty_h);
        if base.content {
            self.texts.push(TextBox {
                rect: Area::new(x, y, w, height),
                lines,
            });
        }
        height
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use retrobbs_rtext::from_markdown;

    fn ink_rows(pm: &Pixmap, ink: Rgba) -> usize {
        (0..pm.height())
            .filter(|&y| {
                (0..pm.width()).any(|x| {
                    let p = pm.pixel(x, y).unwrap();
                    p.red() < ink.0 + 0x40 && p.green() < ink.1 + 0x40 && p.blue() < ink.2 + 0x40
                })
            })
            .count()
    }

    fn lay(doc: &Doc, width: f32) -> Page {
        let mut fonts = Fonts::bundled().unwrap();
        let mut cache = SwashCache::new();
        layout(&mut fonts, &mut cache, doc, width, &Theme::default(), &mut |_| {
            None
        })
    }

    #[test]
    fn lays_out_and_draws_every_block() {
        let md = "# Title\n\nSome **bold** and [a link](https://example.org) text that goes on long \
                  enough to wrap onto a second line at this width, surely.\n\n- one\n- two\n\n> quoted\n\n\
                  ```\ncode\n```\n\n---\n\n| a | b |\n|---|---|\n| 1 | 2 |\n";
        let doc = from_markdown(md);
        let theme = Theme::default();
        let page = lay(&doc, 500.0);
        assert!(page.height > 300.0, "{}", page.height);
        assert_eq!(page.links.len(), 1);
        let l = &page.links[0];
        assert_eq!(
            page.link_at(l.rect.left() + 1.0, l.rect.top() + 1.0),
            Some("https://example.org")
        );
        assert_eq!(page.link_at(1.0, 1.0), None);

        // The whole page at once, and the bottom half on its own.
        let all = page.draw(0.0, 500, page.height as u32, 1.0).unwrap();
        assert!(ink_rows(&all, theme.ink) > 100);
        let half = (page.height / 2.0).floor();
        let part = page.draw(half, 500, half as u32, 1.0).unwrap();
        let same = (0..part.height()).all(|y| part.pixel(250, y) == all.pixel(250, y + half as u32));
        assert!(same, "drawing part of the page matches the whole");
        let big = page.draw(0.0, 1000, 200, 2.0).unwrap();
        assert!(ink_rows(&big, theme.ink) > 0);

        // Text boxes in order: title, paragraph, two items, quote, code,
        // four cells; blocks: those plus the rule, quotes flattened.
        assert_eq!(page.texts.len(), 10);
        assert_eq!(page.blocks.len(), 8);
        assert!(page.blocks[6].whole, "the rule");
        assert!(page.texts[1].lines.len() >= 2, "the paragraph wraps");
    }

    #[test]
    fn narrower_pages_are_taller() {
        let doc = from_markdown(&"words in a paragraph ".repeat(80));
        let wide = lay(&doc, 900.0);
        let narrow = lay(&doc, 300.0);
        assert!(
            narrow.height > wide.height * 2.0,
            "{} vs {}",
            narrow.height,
            wide.height
        );
    }

    #[test]
    fn carets_hits_and_ranges() {
        let text = "Hello wide world, this line wraps somewhere along the way for sure.";
        let doc = Doc::new(vec![
            Block::Para {
                align: Align::Left,
                runs: vec![Run::plain(text)],
            },
            Block::Rule,
            Block::Para {
                align: Align::Left,
                runs: vec![],
            },
        ]);
        let page = lay(&doc, 300.0);
        assert_eq!(page.texts.len(), 2, "the empty paragraph has a box too");
        // Caret positions rise along the line.
        let (x0, top, h) = page.caret(0, 0).unwrap();
        let (x5, _, _) = page.caret(0, 5).unwrap();
        assert!(x5 > x0 && h > 10.0);
        // A click finds the same offset back.
        assert_eq!(page.hit(x5 + 0.5, top + h / 2.0), Some(Hit::Text(0, 5)));
        // The end of the text is on a lower line.
        let (_, end_top, _) = page.caret(0, text.len()).unwrap();
        assert!(end_top > top);
        // A range across the wrap is two rectangles.
        assert_eq!(page.ranges(0, 0, text.len()).len(), page.texts[0].lines.len());
        // The rule is a whole block; the empty paragraph a box with one stop.
        let rule = page.blocks[1].rect;
        assert_eq!(page.hit(rule.left() + 5.0, rule.top() + 2.0), Some(Hit::Block(1)));
        let (_, empty_top, _) = page.caret(1, 0).unwrap();
        assert!(empty_top > rule.bottom() - 1.0);
    }

    #[test]
    fn line_breaks_and_code_tabs() {
        let doc = Doc::new(vec![
            Block::Para {
                align: Align::Left,
                runs: vec![Run::plain("one\ntwo\n")],
            },
            Block::Code("a\tb".into()),
        ]);
        let page = lay(&doc, 400.0);
        assert_eq!(page.texts[0].lines.len(), 3);
        let (_, t0, _) = page.caret(0, 2).unwrap();
        let (_, t1, _) = page.caret(0, 4).unwrap();
        let (_, t2, _) = page.caret(0, 8).unwrap();
        assert!(t0 < t1 && t1 < t2, "{t0} {t1} {t2}");
        // A tab is wider than a space: offsets 1 and 2 are far apart.
        let (a, _, _) = page.caret(1, 1).unwrap();
        let (b, _, _) = page.caret(1, 2).unwrap();
        assert!(b - a > 20.0, "{a} {b}");
    }

    #[test]
    fn pictures_are_drawn_at_their_size_or_smaller() {
        let doc = Doc::new(vec![Block::Image {
            source: Source::Asset("red.png".into()),
            alt: String::new(),
            align: Align::Center,
        }]);
        let mut red = Pixmap::new(800, 100).unwrap();
        red.fill(tiny_skia::Color::from_rgba8(255, 0, 0, 255));
        let red = Arc::new(red);
        let mut fonts = Fonts::bundled().unwrap();
        let mut cache = SwashCache::new();
        let page = layout(
            &mut fonts,
            &mut cache,
            &doc,
            400.0,
            &Theme::default(),
            &mut |s| match s {
                Source::Asset(n) if n == "red.png" => Some(red.clone()),
                _ => None,
            },
        );
        let b = page.blocks[0].rect;
        assert!(
            b.width() < 400.0 && (b.width() / b.height() - 8.0).abs() < 0.1,
            "{b:?}"
        );
        let pm = page.draw(0.0, 400, page.height as u32, 1.0).unwrap();
        let p = pm.pixel(200, (b.top() + b.height() / 2.0) as u32).unwrap();
        assert_eq!((p.red(), p.green(), p.blue()), (255, 0, 0));
    }
}
