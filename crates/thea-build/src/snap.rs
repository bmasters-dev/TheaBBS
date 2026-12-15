//! Snap boxes (plan-m10.md 10.5, the admin's idea in D-92): boxes the
//! admin draws, split into cells, that whatever is dropped in snaps to.
//! They live in `builder.ron`; members never see them.
//!
//! An item belongs to a box when its middle is inside it: no ids to keep
//! in step, and it stays true however the items are reordered.

use crate::geom;
use crate::tree::ItemPath;
use serde::{Deserialize, Serialize};
use thea_screen::types::{ButtonStyle, Item, Rect, Screen};

/// What a box takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Holds {
    #[default]
    Anything,
    Buttons,
    Pictures,
    Text,
}

impl Holds {
    pub const ALL: [Holds; 4] = [Holds::Anything, Holds::Buttons, Holds::Pictures, Holds::Text];

    pub fn word(self) -> &'static str {
        match self {
            Holds::Anything => "Anything",
            Holds::Buttons => "Buttons",
            Holds::Pictures => "Pictures",
            Holds::Text => "Text",
        }
    }
}

/// Where a picture sits in its cell when it keeps its shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Anchor {
    TopLeft,
    Top,
    TopRight,
    Left,
    #[default]
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl Anchor {
    pub const ALL: [Anchor; 9] = [
        Anchor::TopLeft,
        Anchor::Top,
        Anchor::TopRight,
        Anchor::Left,
        Anchor::Center,
        Anchor::Right,
        Anchor::BottomLeft,
        Anchor::Bottom,
        Anchor::BottomRight,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Anchor::TopLeft => "Top left",
            Anchor::Top => "Top",
            Anchor::TopRight => "Top right",
            Anchor::Left => "Left",
            Anchor::Center => "Middle",
            Anchor::Right => "Right",
            Anchor::BottomLeft => "Bottom left",
            Anchor::Bottom => "Bottom",
            Anchor::BottomRight => "Bottom right",
        }
    }

    /// Fractions across and down where it sits: 0, ½ or 1.
    fn at(self) -> (f64, f64) {
        let i = Anchor::ALL.iter().position(|a| *a == self).unwrap_or(4);
        ((i % 3) as f64 / 2.0, (i / 3) as f64 / 2.0)
    }
}

/// A snap box.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SnapBox {
    /// What it's for, shown on its tab ("Menu buttons").
    pub name: String,
    pub rect: Rect,
    pub rows: u32,
    pub columns: u32,
    /// Between cells, in canvas units.
    pub gap: i32,
    /// Inside each cell, around what snaps there.
    pub padding: i32,
    pub holds: Holds,
    /// Pictures fill their cell (true) or keep their shape inside it.
    pub fill_pictures: bool,
    pub anchor: Anchor,
}

impl Default for SnapBox {
    fn default() -> SnapBox {
        SnapBox {
            name: "Snap box".into(),
            rect: (0, 0, 400, 300),
            rows: 1,
            columns: 1,
            gap: 20,
            padding: 0,
            holds: Holds::Anything,
            fill_pictures: false,
            anchor: Anchor::Center,
        }
    }
}

/// The kinds a box can be choosy about.
fn kind(item: &Item) -> Option<Holds> {
    match item {
        Item::Image { .. }
        | Item::Button {
            style: ButtonStyle::ImageButton { .. },
            ..
        } => Some(Holds::Pictures),
        Item::Button { .. } => Some(Holds::Buttons),
        Item::Text { .. } => Some(Holds::Text),
        _ => None,
    }
}

fn is_picture(item: &Item) -> bool {
    kind(item) == Some(Holds::Pictures)
}

fn is_hotspot(item: &Item) -> bool {
    matches!(
        item,
        Item::Button {
            style: ButtonStyle::Hotspot,
            ..
        }
    )
}

fn middle(r: Rect) -> (f64, f64) {
    let r = geom::normal(r);
    (
        f64::from(r.0) + f64::from(r.2) / 2.0,
        f64::from(r.1) + f64::from(r.3) / 2.0,
    )
}

impl SnapBox {
    /// Whether it takes `item`.
    pub fn takes(&self, item: &Item) -> bool {
        geom::bounds(item).is_some() && (self.holds == Holds::Anything || kind(item) == Some(self.holds))
    }

    /// Its cells, row by row.
    pub fn cells(&self) -> Vec<Rect> {
        let (x, y, w, h) = geom::normal(self.rect);
        let (rows, cols) = (self.rows.max(1) as i32, self.columns.max(1) as i32);
        let gap = self.gap.max(0);
        let cw = ((w - gap * (cols - 1)) / cols).max(1);
        let ch = ((h - gap * (rows - 1)) / rows).max(1);
        (0..rows)
            .flat_map(|r| (0..cols).map(move |c| (x + c * (cw + gap), y + r * (ch + gap), cw, ch)))
            .collect()
    }

    /// Where `item` goes in `cell`: filling it less the padding, or, for a
    /// picture keeping its shape, as large as fits at the box's anchor.
    pub fn place(&self, cell: Rect, item: &Item) -> Rect {
        let p = self.padding.max(0);
        let inner = (
            cell.0 + p,
            cell.1 + p,
            (cell.2 - 2 * p).max(1),
            (cell.3 - 2 * p).max(1),
        );
        if !is_picture(item) || self.fill_pictures {
            return inner;
        }
        let Some(now) = geom::bounds(item).map(geom::normal) else {
            return inner;
        };
        let (w, h) = (f64::from(now.2.max(1)), f64::from(now.3.max(1)));
        let k = (f64::from(inner.2) / w).min(f64::from(inner.3) / h);
        let (fw, fh) = ((w * k).round() as i32, (h * k).round() as i32);
        let (ax, ay) = self.anchor.at();
        (
            inner.0 + (f64::from(inner.2 - fw) * ax).round() as i32,
            inner.1 + (f64::from(inner.3 - fh) * ay).round() as i32,
            fw,
            fh,
        )
    }
}

/// The items whose middle is inside `rect`, but those in `skip`.
pub fn inside(
    screen: &Screen,
    env: &dyn thea_expr::Env,
    rect: Rect,
    skip: &[ItemPath],
) -> Vec<(ItemPath, Rect)> {
    let r = geom::normal(rect);
    geom::placed(screen, env)
        .into_iter()
        .filter(|(p, ..)| !skip.iter().any(|s| p.within(s)))
        .filter(|(_, b, _)| geom::contains(r, middle(*b)))
        .map(|(p, b, _)| (p, b))
        .collect()
}

/// Where an item now at `at` would snap: the topmost box under its middle
/// that takes it, and in it the cell under its middle if that is free, else
/// the first free cell, else the one under it. Items in `skip` (those
/// being moved) don't make a cell full.
pub fn target(
    boxes: &[SnapBox],
    screen: &Screen,
    env: &dyn thea_expr::Env,
    item: &Item,
    at: Rect,
    skip: &[ItemPath],
) -> Option<Rect> {
    let mid = middle(at);
    let b = boxes
        .iter()
        .rev()
        .find(|b| geom::contains(geom::normal(b.rect), mid) && b.takes(item))?;
    let cells = b.cells();
    let full = |c: &Rect| !inside(screen, env, *c, skip).is_empty();
    let under = cells.iter().find(|c| geom::contains(**c, mid));
    // A hotspot is made to lie over something: dropped on a full cell it
    // stays put when it is all inside what is there (a part of a map),
    // else covers it (the topmost), instead of moving on.
    if is_hotspot(item)
        && let Some(c) = under
        && let Some((_, r)) = inside(screen, env, *c, skip).last()
    {
        let (r, a) = (geom::normal(*r), geom::normal(at));
        let within = a.0 >= r.0 && a.1 >= r.1 && a.0 + a.2 <= r.0 + r.2 && a.1 + a.3 <= r.1 + r.3;
        return Some(if within { a } else { r });
    }
    let cell = under
        .filter(|c| !full(c))
        .or_else(|| cells.iter().find(|c| !full(c)))
        .or(under)
        .or(cells.first())?;
    Some(b.place(*cell, item))
}

/// The items in `b`, in reading order (by row, then across), each placed
/// in the next cell: after the box is resized or split differently. Items
/// beyond the last cell stay where they are. Gives the paths and the boxes
/// they now go to.
pub fn reflow(b: &SnapBox, screen: &Screen, members: &[(ItemPath, Rect)]) -> Vec<(ItemPath, Rect)> {
    let mut ordered: Vec<&(ItemPath, Rect)> = members.iter().collect();
    let cells = b.cells();
    // Reading order by cell row first, so a row stays a row.
    let row_h = f64::from(cells.first().map_or(1, |c| c.3.max(1) + b.gap.max(0)));
    ordered.sort_by(|a, c| {
        let (ax, ay) = middle(a.1);
        let (cx, cy) = middle(c.1);
        let top = f64::from(geom::normal(b.rect).1);
        let (ra, rc) = (((ay - top) / row_h).floor(), ((cy - top) / row_h).floor());
        ra.total_cmp(&rc).then(ax.total_cmp(&cx)).then(ay.total_cmp(&cy))
    });
    ordered
        .into_iter()
        .zip(cells)
        .filter_map(|((path, _), cell)| {
            crate::tree::item(screen, path).map(|item| (path.clone(), b.place(cell, item)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use std::path::Path;
    use thea_screen::samples::Samples;

    fn screen(items: &str) -> Screen {
        thea_screen::package::parse(
            Path::new("t"),
            &format!(r##"(format: 1, background: Solid("#000000"), items: [{items}])"##),
        )
        .unwrap()
    }

    fn column() -> SnapBox {
        SnapBox {
            rect: (100, 100, 300, 460),
            rows: 4,
            columns: 1,
            gap: 20,
            padding: 5,
            holds: Holds::Buttons,
            ..SnapBox::default()
        }
    }

    #[test]
    fn cells_split_the_box_with_gaps() {
        let c = column().cells();
        assert_eq!(c.len(), 4);
        assert_eq!(c[0], (100, 100, 300, 100));
        assert_eq!(c[1], (100, 220, 300, 100));
        assert_eq!(c[3], (100, 460, 300, 100));
    }

    #[test]
    fn buttons_fill_their_cell_and_pictures_keep_their_shape() {
        let s = screen(
            r#"Button(rect: (0,0,10,10), style: Raised(caption: "A"), actions: []),
               Image(rect: (0,0,200,100), src: "img/a.png")"#,
        );
        let b = column();
        assert_eq!(b.place((100, 100, 300, 100), &s.items[0]), (105, 105, 290, 90));
        let pic = SnapBox {
            rect: (0, 0, 400, 400),
            anchor: Anchor::Top,
            ..SnapBox::default()
        };
        // 200 × 100 in a 400 square: 400 × 200, at the top.
        assert_eq!(pic.place((0, 0, 400, 400), &s.items[1]), (0, 0, 400, 200));
        let bottom = SnapBox {
            anchor: Anchor::BottomRight,
            ..pic.clone()
        };
        assert_eq!(bottom.place((0, 0, 400, 400), &s.items[1]), (0, 200, 400, 200));
        let fill = SnapBox {
            fill_pictures: true,
            ..pic
        };
        assert_eq!(fill.place((0, 0, 400, 400), &s.items[1]), (0, 0, 400, 400));
    }

    #[test]
    fn a_choosy_box_turns_the_wrong_kind_away() {
        let s = screen(
            r#"Text(rect: (0,0,10,10), text: "x", font: (face: "sans", size: (0, 12)), color: "white")"#,
        );
        assert!(!column().takes(&s.items[0]));
        let at = (150, 120, 10, 10);
        assert_eq!(
            target(&[column()], &s, &Samples::default(), &s.items[0], at, &[]),
            None
        );
    }

    #[test]
    fn a_dropped_button_takes_the_cell_under_it_or_the_next_free_one() {
        // One button already in the first cell.
        let s = screen(
            r#"Button(rect: (105,105,290,90), style: Raised(caption: "A"), actions: []),
               Button(rect: (0,0,50,30), style: Raised(caption: "B"), actions: [])"#,
        );
        let env = Samples::default();
        let b = [column()];
        // Dropped on the third cell: there.
        let r = target(&b, &s, &env, &s.items[1], (200, 330, 50, 30), &[]);
        assert_eq!(r, Some((105, 345, 290, 90)));
        // Dropped on the full first cell: the next free one.
        let r = target(&b, &s, &env, &s.items[1], (200, 120, 50, 30), &[]);
        assert_eq!(r, Some((105, 225, 290, 90)));
        // Outside the box: nothing.
        assert_eq!(target(&b, &s, &env, &s.items[1], (600, 120, 50, 30), &[]), None);
    }

    #[test]
    fn a_hotspot_dropped_on_a_picture_covers_it() {
        // A picture in the first cell of a box that takes anything.
        let s = screen(
            r#"Image(rect: (150,110,200,80), src: "img/a.png"),
               Button(rect: (0,0,50,30), style: Hotspot, actions: [])"#,
        );
        let env = Samples::default();
        let b = [SnapBox {
            holds: Holds::Anything,
            ..column()
        }];
        // Dropped on the picture, sticking out: over it, exactly.
        let r = target(&b, &s, &env, &s.items[1], (300, 120, 100, 30), &[]);
        assert_eq!(r, Some((150, 110, 200, 80)));
        // Drawn over a part of it: kept as drawn.
        let r = target(&b, &s, &env, &s.items[1], (160, 120, 40, 20), &[]);
        assert_eq!(r, Some((160, 120, 40, 20)));
        // Dropped on an empty cell: fills it, as any button does.
        let r = target(&b, &s, &env, &s.items[1], (200, 330, 50, 30), &[]);
        assert_eq!(r, Some((105, 345, 290, 90)));
    }

    #[test]
    fn reflow_fills_cells_in_reading_order() {
        let s = screen(
            r#"Button(rect: (110,470,50,30), style: Raised(caption: "B"), actions: []),
               Button(rect: (110,110,50,30), style: Raised(caption: "A"), actions: [])"#,
        );
        let env = Samples::default();
        let b = column();
        let members = inside(&s, &env, b.rect, &[]);
        let moved = reflow(&b, &s, &members);
        assert_eq!(moved[0], (ItemPath::top(1), (105, 105, 290, 90)));
        assert_eq!(moved[1], (ItemPath::top(0), (105, 225, 290, 90)));
    }
}
