//! Arranging the selection (plan-m10.md 10.6): lining items up, spreading
//! them evenly, making them the same size, centering them on the canvas,
//! moving them up and down the drawing order, and copying and pasting them,
//! with their pictures and sounds, within a screen or to another one.

use std::collections::BTreeMap;

use thea_screen::types::{Item, Rect, Screen};

use crate::edit::{fit_item, move_item};
use crate::geom::{bounds, union};
use crate::tree::{self, ItemPath, Step};

/// The selection without repeats and without items inside a group that is
/// itself selected (the group carries them), in tree order.
pub fn top_level(sel: &[ItemPath]) -> Vec<ItemPath> {
    let mut all = sel.to_vec();
    all.sort();
    all.dedup();
    all.iter()
        .filter(|p| !all.iter().any(|q| q != *p && p.within(q)))
        .cloned()
        .collect()
}

/// Which edge or middle to line up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
}

impl Edge {
    pub const ALL: [Edge; 6] = [
        Edge::Left,
        Edge::Center,
        Edge::Right,
        Edge::Top,
        Edge::Middle,
        Edge::Bottom,
    ];

    /// For menus and buttons: "Line up left edges".
    pub fn words(self) -> &'static str {
        match self {
            Edge::Left => "Left edges",
            Edge::Center => "Centers across",
            Edge::Right => "Right edges",
            Edge::Top => "Top edges",
            Edge::Middle => "Middles down",
            Edge::Bottom => "Bottom edges",
        }
    }
}

/// What items line up with: the canvas for one item, else the box round all.
pub fn reference(screen: &Screen, paths: &[ItemPath]) -> Option<Rect> {
    let rects: Vec<Rect> = paths
        .iter()
        .filter_map(|p| tree::item(screen, p).and_then(bounds))
        .collect();
    if rects.len() == 1 {
        let (w, h) = screen.canvas();
        return Some((0, 0, w as i32, h as i32));
    }
    union(rects)
}

fn shift(screen: &mut Screen, path: &ItemPath, f: impl FnOnce(Rect) -> (i32, i32)) {
    if let Some(item) = tree::item_mut(screen, path)
        && let Some(b) = bounds(item)
    {
        let (dx, dy) = f(b);
        if dx != 0 || dy != 0 {
            move_item(item, dx, dy);
        }
    }
}

/// Lines `paths` up on `edge` of `to`.
pub fn align(screen: &mut Screen, paths: &[ItemPath], edge: Edge, to: Rect) {
    let (tx, ty, tw, th) = to;
    for p in top_level(paths) {
        shift(screen, &p, |(x, y, w, h)| match edge {
            Edge::Left => (tx - x, 0),
            Edge::Center => (tx + tw / 2 - (x + w / 2), 0),
            Edge::Right => (tx + tw - (x + w), 0),
            Edge::Top => (0, ty - y),
            Edge::Middle => (0, ty + th / 2 - (y + h / 2)),
            Edge::Bottom => (0, ty + th - (y + h)),
        });
    }
}

/// Spreads three or more items so the gaps between them are the same,
/// the first and last staying where they are. Says whether it could.
pub fn spread(screen: &mut Screen, paths: &[ItemPath], across: bool) -> bool {
    let mut placed: Vec<(ItemPath, Rect)> = top_level(paths)
        .into_iter()
        .filter_map(|p| {
            let b = tree::item(screen, &p).and_then(bounds)?;
            Some((p, b))
        })
        .collect();
    if placed.len() < 3 {
        return false;
    }
    let start = |r: &Rect| if across { r.0 } else { r.1 };
    let size = |r: &Rect| if across { r.2 } else { r.3 };
    placed.sort_by_key(|(_, r)| start(r));
    let first = start(&placed[0].1);
    let last = placed
        .iter()
        .map(|(_, r)| start(r) + size(r))
        .max()
        .unwrap_or(first);
    let total: i32 = placed.iter().map(|(_, r)| size(r)).sum();
    let gaps = (placed.len() - 1) as f64;
    let gap = f64::from(last - first - total) / gaps;
    let mut at = f64::from(first);
    for (p, r) in &placed {
        let want = at.round() as i32;
        let d = want - start(r);
        shift(screen, p, |_| if across { (d, 0) } else { (0, d) });
        at += f64::from(size(r)) + gap;
    }
    true
}

/// Makes every item the width and/or height of the first one, keeping each
/// one's top-left corner.
pub fn same_size(screen: &mut Screen, paths: &[ItemPath], width: bool, height: bool) {
    let Some(key) = paths.first().and_then(|p| tree::item(screen, p)).and_then(bounds) else {
        return;
    };
    for p in top_level(&paths[1..]) {
        if let Some(item) = tree::item_mut(screen, &p)
            && let Some(b) = bounds(item)
        {
            let to = (
                b.0,
                b.1,
                if width { key.2 } else { b.2 },
                if height { key.3 } else { b.3 },
            );
            if to != b {
                fit_item(item, b, to);
            }
        }
    }
}

/// Moves the items together so they sit in the middle of the canvas.
pub fn center(screen: &mut Screen, paths: &[ItemPath], across: bool, down: bool) {
    let paths = top_level(paths);
    let Some((x, y, w, h)) = union(
        paths
            .iter()
            .filter_map(|p| tree::item(screen, p).and_then(bounds)),
    ) else {
        return;
    };
    let (cw, ch) = screen.canvas();
    let dx = if across { (cw as i32 - w) / 2 - x } else { 0 };
    let dy = if down { (ch as i32 - h) / 2 - y } else { 0 };
    for p in paths {
        shift(screen, &p, |_| (dx, dy));
    }
}

/// Up or down the drawing order (later items are drawn over earlier ones).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stack {
    /// One place later: over the item it was under.
    Forward,
    Backward,
    /// Drawn last, over everything in its list.
    Front,
    Back,
}

impl Stack {
    pub fn words(self) -> &'static str {
        match self {
            Stack::Forward => "Bring forward",
            Stack::Backward => "Send backward",
            Stack::Front => "Bring to front",
            Stack::Back => "Send to back",
        }
    }
}

/// Moves the items in their own lists; gives where they are now.
pub fn restack(screen: &mut Screen, paths: &[ItemPath], how: Stack) -> Vec<ItemPath> {
    let paths = top_level(paths);
    // Lists by their parent and which list: the moves stay inside each.
    let mut lists: BTreeMap<(Option<ItemPath>, tree::List), Vec<usize>> = BTreeMap::new();
    for p in &paths {
        if let Some(last) = p.last() {
            lists.entry((p.parent(), last.list)).or_default().push(last.index);
        }
    }
    let mut out = Vec::new();
    for ((parent, list), mut at) in lists {
        at.sort_unstable();
        let probe = match &parent {
            Some(g) => g.child(list, 0),
            None => ItemPath::top(0),
        };
        let Some(items) = tree::list_of_mut(screen, &probe) else {
            continue;
        };
        let n = items.len();
        let moved: Vec<usize> = match how {
            Stack::Forward => {
                let mut now = at.clone();
                for k in (0..now.len()).rev() {
                    let i = now[k];
                    if i + 1 < n && !now.contains(&(i + 1)) {
                        items.swap(i, i + 1);
                        now[k] = i + 1;
                    }
                }
                now
            }
            Stack::Backward => {
                let mut now = at.clone();
                for k in 0..now.len() {
                    let i = now[k];
                    if i > 0 && !now.contains(&(i - 1)) {
                        items.swap(i, i - 1);
                        now[k] = i - 1;
                    }
                }
                now
            }
            Stack::Front | Stack::Back => {
                // Taken from the end so the other places stay right.
                let mut taken: Vec<Item> = at.iter().rev().map(|i| items.remove(*i)).collect();
                taken.reverse();
                let k = taken.len();
                if how == Stack::Front {
                    items.extend(taken);
                    (n - k..n).collect()
                } else {
                    for (j, item) in taken.into_iter().enumerate() {
                        items.insert(j, item);
                    }
                    (0..k).collect()
                }
            }
        };
        for index in moved {
            let step = Step { list, index };
            out.push(match &parent {
                Some(g) => g.child(step.list, step.index),
                None => ItemPath::top(step.index),
            });
        }
    }
    out.sort();
    out
}

/// Items copied, with the screen's files they name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Clip {
    pub items: Vec<Item>,
    pub files: BTreeMap<String, Vec<u8>>,
    /// The screen they came from, so pasting there again steps aside.
    pub from: String,
}

impl Clip {
    /// The items as screen-format text, for the system clipboard.
    pub fn text(&self) -> String {
        let pretty = ron::ser::PrettyConfig::default();
        self.items
            .iter()
            .filter_map(|i| ron::ser::to_string_pretty(i, pretty.clone()).ok())
            .collect::<Vec<_>>()
            .join(",\n")
    }
}

/// Whether the items name the file `name` (as `uses_of` counts).
fn names(items: &[Item], name: &str) -> bool {
    ron::to_string(items).is_ok_and(|t| t.contains(&format!("\"{name}\"")))
}

/// Copies the items (groups with what is in them).
pub fn copy(screen: &Screen, assets: &BTreeMap<String, Vec<u8>>, paths: &[ItemPath], from: &str) -> Clip {
    let items: Vec<Item> = top_level(paths)
        .iter()
        .filter_map(|p| tree::item(screen, p).cloned())
        .collect();
    let files = assets
        .iter()
        .filter(|(name, _)| names(&items, name))
        .map(|(n, b)| (n.clone(), b.clone()))
        .collect();
    Clip {
        items,
        files,
        from: from.to_string(),
    }
}

/// Every id in the items, groups included.
fn ids(items: &[Item], out: &mut Vec<String>) {
    for item in items {
        if let Some(id) = item.id() {
            out.push(id.to_string());
        }
        if let Item::If { then, otherwise, .. } = item {
            ids(then, out);
            ids(otherwise, out);
        }
    }
}

/// Gives clashing ids new ones, so `Select` and `Submit` still find one each.
fn fresh_ids(items: &mut [Item], taken: &mut Vec<String>) {
    for item in items {
        if let Item::If { then, otherwise, .. } = item {
            fresh_ids(then, taken);
            fresh_ids(otherwise, taken);
            continue;
        }
        let Some(old) = item.id().map(str::to_string) else {
            continue;
        };
        if !taken.contains(&old) {
            taken.push(old);
            continue;
        }
        let stem = old.trim_end_matches(|c: char| c.is_ascii_digit());
        let stem = if stem.is_empty() { "item" } else { stem };
        let new = (1..)
            .map(|n| format!("{stem}{n}"))
            .find(|c| !taken.contains(c))
            .unwrap_or_else(|| stem.to_string());
        taken.push(new.clone());
        crate::make::set_id(item, new);
    }
}

/// Pastes a copy on top of the screen's own items, moved by `offset`, and
/// its files into `assets` (the same file twice stays one; a different file
/// under a name already used gets a new name). Gives where the items went.
pub fn paste(
    screen: &mut Screen,
    assets: &mut BTreeMap<String, Vec<u8>>,
    clip: &Clip,
    offset: (i32, i32),
) -> Vec<ItemPath> {
    let mut renames: Vec<(String, String)> = Vec::new();
    for (name, bytes) in &clip.files {
        if assets.get(name) == Some(bytes) {
            continue;
        }
        if let Some((same, _)) = assets.iter().find(|(_, b)| *b == bytes) {
            renames.push((name.clone(), same.clone()));
            continue;
        }
        let mut new = name.clone();
        if assets.contains_key(name) {
            let (stem, ext) = match name.rsplit_once('.') {
                Some((s, e)) => (s.to_string(), format!(".{e}")),
                None => (name.clone(), String::new()),
            };
            new = (2..)
                .map(|n| format!("{stem}-{n}{ext}"))
                .find(|c| !assets.contains_key(c))
                .unwrap_or_else(|| name.clone());
            renames.push((name.clone(), new.clone()));
        }
        assets.insert(new, bytes.clone());
    }
    let mut items = clip.items.clone();
    if !renames.is_empty()
        && let Ok(mut text) = ron::to_string(&items)
    {
        for (old, new) in &renames {
            text = text.replace(&format!("\"{old}\""), &format!("\"{new}\""));
        }
        if let Ok(back) = ron::from_str::<Vec<Item>>(&text) {
            items = back;
        }
    }
    let mut taken = Vec::new();
    ids(&screen.items, &mut taken);
    fresh_ids(&mut items, &mut taken);
    let start = screen.items.len();
    for mut item in items {
        if offset != (0, 0) {
            move_item(&mut item, offset.0, offset.1);
        }
        screen.items.push(item);
    }
    (start..screen.items.len()).map(ItemPath::top).collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use std::path::Path;

    fn screen(items: &str) -> Screen {
        thea_screen::package::parse(
            Path::new("t"),
            &format!(r##"(format: 1, background: Solid("#000000"), items: [{items}])"##),
        )
        .unwrap()
    }

    fn rect(s: &Screen, i: usize) -> Rect {
        bounds(&s.items[i]).unwrap()
    }

    fn all(n: usize) -> Vec<ItemPath> {
        (0..n).map(ItemPath::top).collect()
    }

    #[test]
    fn lining_up_uses_the_box_round_them_or_the_canvas_for_one() {
        let mut s = screen("Rect(rect: (10,10,50,20)), Rect(rect: (100,40,30,30))");
        let to = reference(&s, &all(2)).unwrap();
        assert_eq!(to, (10, 10, 120, 60));
        align(&mut s, &all(2), Edge::Right, to);
        assert_eq!((rect(&s, 0).0, rect(&s, 1).0), (80, 100));
        align(&mut s, &all(2), Edge::Top, to);
        assert_eq!((rect(&s, 0).1, rect(&s, 1).1), (10, 10));
        let one = [ItemPath::top(0)];
        let canvas = reference(&s, &one).unwrap();
        assert_eq!(canvas, (0, 0, 1920, 1080));
        align(&mut s, &one, Edge::Center, canvas);
        assert_eq!(rect(&s, 0).0, 960 - 25);
    }

    #[test]
    fn spreading_makes_the_gaps_equal_and_keeps_the_ends() {
        let mut s = screen("Rect(rect: (0,0,10,10)), Rect(rect: (15,0,10,10)), Rect(rect: (90,0,10,10))");
        assert!(spread(&mut s, &all(3), true));
        assert_eq!([rect(&s, 0).0, rect(&s, 1).0, rect(&s, 2).0], [0, 45, 90]);
        assert!(!spread(&mut s, &all(2), true));
    }

    #[test]
    fn same_size_follows_the_first_selected() {
        let mut s = screen("Rect(rect: (0,0,40,30)), Ellipse(rect: (100,100,10,10))");
        same_size(&mut s, &all(2), true, false);
        assert_eq!(rect(&s, 1), (100, 100, 40, 10));
        same_size(&mut s, &[ItemPath::top(0), ItemPath::top(1)], true, true);
        assert_eq!(rect(&s, 1), (100, 100, 40, 30));
    }

    #[test]
    fn centering_moves_them_together() {
        let mut s = screen("Rect(rect: (0,0,100,100)), Rect(rect: (200,0,100,100))");
        center(&mut s, &all(2), true, true);
        assert_eq!(rect(&s, 0), (810, 490, 100, 100));
        assert_eq!(rect(&s, 1), (1010, 490, 100, 100));
    }

    #[test]
    fn restacking_stays_in_each_list() {
        let mut s = screen(
            r#"Rect(rect: (0,0,1,1)), Rect(rect: (1,0,1,1)), Rect(rect: (2,0,1,1)),
               If(when: "a", then: [Rect(rect: (3,0,1,1)), Rect(rect: (4,0,1,1))])"#,
        );
        let now = restack(&mut s, &[ItemPath::top(0)], Stack::Forward);
        assert_eq!(now, vec![ItemPath::top(1)]);
        assert_eq!(rect(&s, 1).0, 0);
        let now = restack(&mut s, &[ItemPath::top(1)], Stack::Front);
        assert_eq!(now, vec![ItemPath::top(3)]);
        assert_eq!(rect(&s, 3).0, 0);
        // Already at the back: stays.
        let now = restack(&mut s, &[ItemPath::top(0)], Stack::Backward);
        assert_eq!(now, vec![ItemPath::top(0)]);
        // Several at once keep their own order.
        let now = restack(&mut s, &[ItemPath::top(0), ItemPath::top(1)], Stack::Front);
        assert_eq!(now, vec![ItemPath::top(2), ItemPath::top(3)]);
        assert_eq!((rect(&s, 2).0, rect(&s, 3).0), (1, 2));
        let now = restack(&mut s, &[ItemPath::top(2), ItemPath::top(3)], Stack::Back);
        assert_eq!(now, vec![ItemPath::top(0), ItemPath::top(1)]);
        assert_eq!((rect(&s, 0).0, rect(&s, 1).0), (1, 2));
        let inner = ItemPath::top(2).child(tree::List::Then, 1);
        let now = restack(&mut s, std::slice::from_ref(&inner), Stack::Back);
        assert_eq!(now, vec![ItemPath::top(2).child(tree::List::Then, 0)]);
        let Item::If { then, .. } = &s.items[2] else {
            panic!()
        };
        assert_eq!(bounds(&then[0]).unwrap().0, 4);
    }

    #[test]
    fn copy_and_paste_carry_files_and_fresh_ids() {
        let from = screen(
            r#"Image(rect: (0,0,10,10), src: "img/a.png"), Field(id: "name", rect: (0,20,10,10), kind: Password)"#,
        );
        let mut assets_from = BTreeMap::new();
        assets_from.insert("img/a.png".to_string(), vec![1, 2, 3]);
        assets_from.insert("img/unused.png".to_string(), vec![9]);
        let clip = copy(&from, &assets_from, &all(2), "one");
        assert_eq!(clip.files.keys().collect::<Vec<_>>(), ["img/a.png"]);
        assert!(clip.text().contains("img/a.png"));

        // Into a screen with a different a.png and a field called name.
        let mut to = screen(r#"Field(id: "name", rect: (0,0,1,1), kind: Check)"#);
        let mut assets = BTreeMap::new();
        assets.insert("img/a.png".to_string(), vec![7]);
        let at = paste(&mut to, &mut assets, &clip, (20, 20));
        assert_eq!(at, vec![ItemPath::top(1), ItemPath::top(2)]);
        assert_eq!(assets.get("img/a-2.png"), Some(&vec![1, 2, 3]));
        let Item::Image { src, rect, .. } = &to.items[1] else {
            panic!()
        };
        assert_eq!((src.as_str(), *rect), ("img/a-2.png", (20, 20, 10, 10)));
        assert_eq!(to.items[2].id(), Some("name1"));

        // The same file already there under another name: that one is used.
        let mut to = screen("");
        let mut assets = BTreeMap::new();
        assets.insert("img/b.png".to_string(), vec![1, 2, 3]);
        paste(&mut to, &mut assets, &clip, (0, 0));
        assert_eq!(assets.len(), 1);
        let Item::Image { src, .. } = &to.items[0] else {
            panic!()
        };
        assert_eq!(src, "img/b.png");
    }
}
