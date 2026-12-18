//! Where an item is in a screen: items form a tree, since a condition group
//! (`If`) holds items of its own in `then` and `else` (plan-m10.md).

use serde::{Deserialize, Serialize};
use thea_expr::Env;
use thea_screen::resolve::decide;
use thea_screen::types::{ButtonStyle, FieldKind, Item, Screen};

/// Which list of items a step goes into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum List {
    /// The screen's own `items`.
    Top,
    /// The `then` items of the condition group the step before named.
    Then,
    /// Its `else` items.
    Else,
}

/// One step down the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Step {
    pub list: List,
    pub index: usize,
}

/// An item's place: the first step is in [`List::Top`], each further step
/// in the `then` or `else` of the group before it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
pub struct ItemPath(pub Vec<Step>);

impl ItemPath {
    /// An item of the screen's own list.
    pub fn top(index: usize) -> ItemPath {
        ItemPath(vec![Step {
            list: List::Top,
            index,
        }])
    }

    /// The item `index` in this group's `list`.
    pub fn child(&self, list: List, index: usize) -> ItemPath {
        let mut p = self.clone();
        p.0.push(Step { list, index });
        p
    }

    /// The group it is in, or none for the screen's own items.
    pub fn parent(&self) -> Option<ItemPath> {
        (self.0.len() > 1).then(|| ItemPath(self.0[..self.0.len() - 1].to_vec()))
    }

    pub fn last(&self) -> Option<Step> {
        self.0.last().copied()
    }

    /// How many groups it is inside.
    pub fn depth(&self) -> usize {
        self.0.len().saturating_sub(1)
    }

    /// Whether `self` is `other` or inside it.
    pub fn within(&self, other: &ItemPath) -> bool {
        self.0.starts_with(&other.0)
    }
}

/// The list a path's last step is in.
pub fn list_of<'a>(screen: &'a Screen, path: &ItemPath) -> Option<&'a Vec<Item>> {
    let steps = &path.0;
    if steps.first()?.list != List::Top {
        return None;
    }
    let mut list = &screen.items;
    for i in 0..steps.len() - 1 {
        let Item::If { then, otherwise, .. } = list.get(steps[i].index)? else {
            return None;
        };
        list = match steps[i + 1].list {
            List::Then => then,
            List::Else => otherwise,
            List::Top => return None,
        };
    }
    Some(list)
}

/// The same, to change it.
pub fn list_of_mut<'a>(screen: &'a mut Screen, path: &ItemPath) -> Option<&'a mut Vec<Item>> {
    let steps = &path.0;
    if steps.first()?.list != List::Top {
        return None;
    }
    let mut list = &mut screen.items;
    for i in 0..steps.len() - 1 {
        let Item::If { then, otherwise, .. } = list.get_mut(steps[i].index)? else {
            return None;
        };
        list = match steps[i + 1].list {
            List::Then => then,
            List::Else => otherwise,
            List::Top => return None,
        };
    }
    Some(list)
}

pub fn item<'a>(screen: &'a Screen, path: &ItemPath) -> Option<&'a Item> {
    list_of(screen, path)?.get(path.last()?.index)
}

pub fn item_mut<'a>(screen: &'a mut Screen, path: &ItemPath) -> Option<&'a mut Item> {
    let index = path.last()?.index;
    list_of_mut(screen, path)?.get_mut(index)
}

/// One line of the item panel.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub path: ItemPath,
    /// What it is and a hint of what it holds: `Button "Files"`.
    pub title: String,
    /// For a condition group's two lists: a heading row, not an item.
    pub heading: bool,
}

/// Every item, in drawing order (first drawn first), with the headings of
/// each group's `then` and `else`.
pub fn rows(screen: &Screen) -> Vec<Row> {
    rows_in(screen, false)
}

/// The same, each list the other way round when `newest_first`: what is
/// drawn on top comes first.
pub fn rows_in(screen: &Screen, newest_first: bool) -> Vec<Row> {
    let mut out = Vec::new();
    let mut each: Vec<(usize, &Item)> = screen.items.iter().enumerate().collect();
    if newest_first {
        each.reverse();
    }
    for (i, item) in each {
        add_rows(item, ItemPath::top(i), newest_first, &mut out);
    }
    out
}

fn add_rows(item: &Item, path: ItemPath, newest_first: bool, out: &mut Vec<Row>) {
    out.push(Row {
        path: path.clone(),
        title: title(item),
        heading: false,
    });
    if let Item::If { then, otherwise, .. } = item {
        for (list, items, name) in [(List::Then, then, "then"), (List::Else, otherwise, "else")] {
            // An empty list keeps its row, to drop items onto.
            out.push(Row {
                path: path.child(list, usize::MAX),
                title: if items.is_empty() {
                    format!("{name} (empty: drag items here)")
                } else {
                    name.to_string()
                },
                heading: true,
            });
            let mut each: Vec<(usize, &Item)> = items.iter().enumerate().collect();
            if newest_first {
                each.reverse();
            }
            for (j, child) in each {
                add_rows(child, path.child(list, j), newest_first, out);
            }
        }
    }
}

/// What the item panel calls an item.
pub fn title(item: &Item) -> String {
    let hint = match item {
        Item::Text { text, .. } => Some(text.clone()),
        Item::Image { src, .. } => Some(src.clone()),
        Item::Video { file, .. } => Some(file.clone()),
        Item::Button {
            style, label, tip, ..
        } => Some(match style {
            ButtonStyle::Raised { caption } | ButtonStyle::Flat { caption } if !caption.is_empty() => {
                caption.replace('&', "")
            }
            _ if !label.is_empty() => label.clone(),
            // Its tip, then its picture: three on one picture differ so.
            _ if !tip.trim().is_empty() => tip.trim().to_string(),
            ButtonStyle::ImageButton { normal, .. } => normal.clone(),
            _ => item.id().unwrap_or_default().to_string(),
        }),
        Item::Field { id, label, .. } => Some(if label.trim().is_empty() {
            id.clone()
        } else {
            label.trim().to_string()
        }),
        Item::If { when, .. } => Some(when.clone()),
        Item::Include(name) => Some(name.clone()),
        Item::Generated { plugin, .. } => Some(plugin.clone()),
        Item::AddOn { name, .. } => Some(name.clone()),
        Item::Sound { src, .. } => Some(src.clone()),
        Item::Card { card, .. } => Some(card.clone()),
        _ => item.id().map(str::to_string),
    };
    let kind = match item {
        Item::If { .. } => "Condition",
        Item::RoundRect { .. } => "Rounded rectangle",
        Item::Rect { .. } => "Rectangle",
        Item::Image { .. } => "Picture",
        Item::AddOn { .. } => "Add-on box",
        // As the toolbox calls them (#117 C8).
        Item::Bezier { .. } => "Curve",
        Item::Button {
            style: ButtonStyle::Hotspot,
            ..
        } => "Hotspot",
        Item::Button {
            style: ButtonStyle::ImageButton { .. },
            ..
        } => "Picture button",
        Item::Field { kind, .. } => match kind {
            FieldKind::Text { .. } => "Text field",
            FieldKind::MultiLine { .. } => "Field of lines",
            FieldKind::Password => "Password field",
            FieldKind::Number { .. } => "Number field",
            FieldKind::Check => "Check box",
            FieldKind::Choice(_) => "Choice field",
        },
        other => other.kind(),
    };
    match hint.filter(|h| !h.is_empty()) {
        Some(h) => {
            let short: String = h.chars().take(40).collect();
            let more = if h.chars().count() > 40 { "…" } else { "" };
            format!("{kind} \"{short}{more}\"")
        }
        None => kind.to_string(),
    }
}

/// Whether the item at `path` shows for `env`: every condition group it is
/// in decides its way.
pub fn shows(screen: &Screen, path: &ItemPath, env: &dyn Env) -> bool {
    let mut list = &screen.items;
    for (i, step) in path.0.iter().enumerate() {
        let Some(item) = list.get(step.index) else {
            return false;
        };
        let Some(next) = path.0.get(i + 1) else {
            return true;
        };
        let Item::If {
            when,
            then,
            otherwise,
        } = item
        else {
            return false;
        };
        let holds = decide(when, env).0;
        list = match (next.list, holds) {
            (List::Then, true) => then,
            (List::Else, false) => otherwise,
            _ => return false,
        };
    }
    true
}

/// The items that don't show for `env` (leaving out what `skip` says), on
/// their own over a clear background, in drawing order: the builder draws
/// them faded over the screen, so they can still be found (See it as,
/// plan-m10.md 10.8). None when every item shows.
pub fn not_showing(screen: &Screen, env: &dyn Env, skip: &dyn Fn(&ItemPath) -> bool) -> Option<Screen> {
    let items: Vec<Item> = paths(screen)
        .into_iter()
        .filter(|p| !shows(screen, p, env) && !skip(p))
        .filter_map(|p| item(screen, &p).cloned())
        .filter(|it| !matches!(it, Item::If { .. }))
        .collect();
    if items.is_empty() {
        return None;
    }
    let mut out = screen.clone();
    out.background = thea_screen::types::Background::Solid("#00000000".into());
    out.margin = None;
    out.menus.clear();
    out.timers.clear();
    out.items = items;
    Some(out)
}

/// Every item's path, in drawing order.
pub fn paths(screen: &Screen) -> Vec<ItemPath> {
    fn walk(it: &Item, path: ItemPath, out: &mut Vec<ItemPath>) {
        out.push(path.clone());
        if let Item::If { then, otherwise, .. } = it {
            for (j, c) in then.iter().enumerate() {
                walk(c, path.child(List::Then, j), out);
            }
            for (j, c) in otherwise.iter().enumerate() {
                walk(c, path.child(List::Else, j), out);
            }
        }
    }
    let mut out = Vec::new();
    for (i, it) in screen.items.iter().enumerate() {
        walk(it, ItemPath::top(i), &mut out);
    }
    out
}

/// `paths` without those inside another of them, sorted, once each.
pub fn outermost(paths: &[ItemPath]) -> Vec<ItemPath> {
    let mut out: Vec<ItemPath> = paths
        .iter()
        .filter(|p| !paths.iter().any(|q| q != *p && p.within(q)))
        .cloned()
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Where `q` is once the item at `removed` is taken out of its list (`q`
/// not inside it).
fn after_removal(q: &ItemPath, removed: &ItemPath) -> ItemPath {
    let n = removed.0.len();
    let mut q = q.clone();
    if q.0.len() >= n
        && q.0[..n - 1] == removed.0[..n - 1]
        && q.0[n - 1].list == removed.0[n - 1].list
        && q.0[n - 1].index > removed.0[n - 1].index
    {
        q.0[n - 1].index -= 1;
    }
    q
}

/// Moves the items at `paths` (in their order) to `slot`: a path whose last
/// index is the place in that list they go before, or the list's length
/// for its end. Says where they are now, or none if they can't go there (a
/// group into itself, a place that isn't there).
pub fn move_to(screen: &mut Screen, paths: &[ItemPath], slot: &ItemPath) -> Option<Vec<ItemPath>> {
    let moving = outermost(paths);
    if moving.is_empty()
        || moving
            .iter()
            .any(|m| item(screen, m).is_none() || (slot.0.len() > m.0.len() && slot.within(m)))
        || slot.last()?.index > list_of(screen, slot)?.len()
    {
        return None;
    }
    let mut slot = slot.clone();
    let mut taken = Vec::new();
    // Last first, so the paths still to take stay right.
    for p in moving.iter().rev() {
        let i = p.last()?.index;
        taken.push(list_of_mut(screen, p)?.remove(i));
        slot = after_removal(&slot, p);
    }
    taken.reverse();
    let at = slot.last()?.index;
    let list = list_of_mut(screen, &slot)?;
    let at = at.min(list.len());
    let n = taken.len();
    for (k, it) in taken.into_iter().enumerate() {
        list.insert(at + k, it);
    }
    Some(
        (0..n)
            .map(|k| {
                let mut p = slot.clone();
                if let Some(last) = p.0.last_mut() {
                    last.index = at + k;
                }
                p
            })
            .collect(),
    )
}

/// The screen without the items at `paths` (and what they hold).
pub fn without(screen: &Screen, paths: &[ItemPath]) -> Screen {
    let mut s = screen.clone();
    for p in outermost(paths).iter().rev() {
        if let (Some(list), Some(step)) = (list_of_mut(&mut s, p), p.last())
            && step.index < list.len()
        {
            list.remove(step.index);
        }
    }
    s
}

/// What the builder alone notes about an item: hidden from its canvas,
/// locked against the mouse, a group folded in the item list. Kept in
/// `builder.ron`; members' screens never have it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mark {
    pub path: ItemPath,
    pub hidden: bool,
    pub locked: bool,
    pub folded: bool,
}

impl Mark {
    pub fn is_blank(&self) -> bool {
        !(self.hidden || self.locked || self.folded)
    }
}

/// Whether `path` is hidden, by its own mark or a group's it is in.
pub fn hidden(marks: &[Mark], path: &ItemPath) -> bool {
    marks.iter().any(|m| m.hidden && path.within(&m.path))
}

/// Whether `path` is locked, by its own mark or a group's it is in.
pub fn locked(marks: &[Mark], path: &ItemPath) -> bool {
    marks.iter().any(|m| m.locked && path.within(&m.path))
}

/// The marks of `old`'s items, moved to where those items are in `new`:
/// the same place if the same item is still there, else where an equal
/// item went (moved, reordered, put in a group), else the same place if
/// an item of the same kind is there (it was changed). Others are dropped.
pub fn follow(old: &Screen, new: &Screen, marks: &[Mark]) -> Vec<Mark> {
    let mut out: Vec<Mark> = Vec::new();
    let mut all: Option<Vec<ItemPath>> = None;
    for m in marks {
        let Some(was) = item(old, &m.path) else { continue };
        let here = item(new, &m.path);
        let to = if here == Some(was) {
            Some(m.path.clone())
        } else if let Some(p) = all
            .get_or_insert_with(|| paths(new))
            .iter()
            .find(|p| item(new, p) == Some(was) && !out.iter().any(|o| o.path == **p))
        {
            Some(p.clone())
        } else if here.is_some_and(|h| std::mem::discriminant(h) == std::mem::discriminant(was)) {
            Some(m.path.clone())
        } else {
            None
        };
        if let Some(to) = to
            && !out.iter().any(|o| o.path == to)
        {
            out.push(Mark {
                path: to,
                ..m.clone()
            });
        }
    }
    out
}

/// The selection `sel` of `old`, moved to where its items are in `new`
/// (after an undo, say): by item, not by place in the list.
pub fn follow_selection(old: &Screen, new: &Screen, sel: &[ItemPath]) -> Vec<ItemPath> {
    let marks: Vec<Mark> = sel
        .iter()
        .map(|p| Mark {
            path: p.clone(),
            ..Mark::default()
        })
        .collect();
    follow(old, new, &marks).into_iter().map(|m| m.path).collect()
}

/// The outermost items of `new` that `old` doesn't have anywhere: what
/// undoing a delete brought back.
pub fn came_back(old: &Screen, new: &Screen) -> Vec<ItemPath> {
    // Only when items came: an item changed in place is no new one.
    if paths(new).len() <= paths(old).len() {
        return Vec::new();
    }
    let had: Vec<&Item> = paths(old).iter().filter_map(|p| item(old, p)).collect();
    let back: Vec<ItemPath> = paths(new)
        .into_iter()
        .filter(|p| item(new, p).is_some_and(|i| !had.contains(&i)))
        .collect();
    outermost(&back)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use std::path::Path;
    use thea_screen::samples::Samples;

    pub fn screen() -> Screen {
        thea_screen::package::parse(
            Path::new("t"),
            r##"(format: 1, background: Solid("#000000"), items: [
                Text(rect: (0, 0, 100, 20), text: "Hello", font: Font(face: "sans", size: (0, 12)), color: "white"),
                If(when: "admin", then: [
                    Button(rect: (0, 30, 100, 30), style: Raised(caption: "&Console"), actions: [Goto("c")]),
                ], else: [
                    Button(rect: (0, 30, 100, 30), style: Hotspot, label: "Ask", actions: [Goto("a")]),
                ]),
                Image(rect: (10, 10, 50, 50), src: "img/a.png"),
            ])"##,
        )
        .unwrap()
    }

    fn names(s: &Screen) -> Vec<String> {
        paths(s).iter().map(|p| title(item(s, p).unwrap())).collect()
    }

    #[test]
    fn items_move_within_a_list_into_groups_and_out() {
        let mut s = screen();
        // The picture to the front of the list.
        let at = move_to(&mut s, &[ItemPath::top(2)], &ItemPath::top(0)).unwrap();
        assert_eq!(at, [ItemPath::top(0)]);
        assert_eq!(names(&s)[0], "Picture \"img/a.png\"");
        // The text (now 1) to the end: the slot after the group.
        let at = move_to(&mut s, &[ItemPath::top(1)], &ItemPath::top(3)).unwrap();
        assert_eq!(at, [ItemPath::top(2)]);
        // The picture into the group's else, before "Ask"; the group moved up.
        let into = ItemPath::top(1).child(List::Else, 0);
        let at = move_to(&mut s, &[ItemPath::top(0)], &into).unwrap();
        assert_eq!(at, [ItemPath::top(0).child(List::Else, 0)]);
        assert_eq!(
            names(&s),
            [
                "Condition \"admin\"",
                "Button \"Console\"",
                "Picture \"img/a.png\"",
                "Hotspot \"Ask\"",
                "Text \"Hello\"",
            ]
        );
        // And both out of it again, kept in their order, to the top's end.
        let two = [
            ItemPath::top(0).child(List::Else, 1),
            ItemPath::top(0).child(List::Then, 0),
        ];
        let at = move_to(&mut s, &two, &ItemPath::top(2)).unwrap();
        assert_eq!(at, [ItemPath::top(2), ItemPath::top(3)]);
        assert_eq!(names(&s)[3..], ["Button \"Console\"", "Hotspot \"Ask\""]);
        // Not into itself, not past a list's end.
        assert!(
            move_to(
                &mut s,
                &[ItemPath::top(0)],
                &ItemPath::top(0).child(List::Else, 0)
            )
            .is_none()
        );
        assert!(move_to(&mut s, &[ItemPath::top(1)], &ItemPath::top(9)).is_none());
    }

    #[test]
    fn hidden_items_leave_the_drawing_and_marks_follow_their_items() {
        let s = screen();
        let shown = without(&s, &[ItemPath::top(1), ItemPath::top(1).child(List::Then, 0)]);
        assert_eq!(shown.items.len(), 2);
        let marks = vec![
            Mark {
                path: ItemPath::top(2),
                locked: true,
                ..Mark::default()
            },
            Mark {
                path: ItemPath::top(1),
                hidden: true,
                ..Mark::default()
            },
        ];
        assert!(locked(&marks, &ItemPath::top(2)) && !locked(&marks, &ItemPath::top(0)));
        assert!(
            hidden(&marks, &ItemPath::top(1).child(List::Else, 0)),
            "a hidden group hides what it holds"
        );
        // The picture moves to the front: its lock goes with it, and the
        // group's mark follows the group down one.
        let mut moved = s.clone();
        move_to(&mut moved, &[ItemPath::top(2)], &ItemPath::top(0)).unwrap();
        let now = follow(&s, &moved, &marks);
        assert!(now.iter().any(|m| m.locked && m.path == ItemPath::top(0)));
        assert!(now.iter().any(|m| m.hidden && m.path == ItemPath::top(2)));
        // A locked picture changed in place keeps its lock.
        let mut changed = s.clone();
        if let Some(Item::Image { src, .. }) = item_mut(&mut changed, &ItemPath::top(2)) {
            *src = "img/b.png".into();
        }
        assert!(
            follow(&s, &changed, &marks)
                .iter()
                .any(|m| m.locked && m.path == ItemPath::top(2))
        );
        // Deleted, its mark goes.
        let mut gone = s.clone();
        gone.items.remove(2);
        assert!(!follow(&s, &gone, &marks).iter().any(|m| m.locked));
    }

    #[test]
    fn rows_list_groups_with_their_two_lists() {
        let s = screen();
        let titles: Vec<String> = rows(&s).into_iter().map(|r| r.title).collect();
        assert_eq!(
            titles,
            [
                "Text \"Hello\"",
                "Condition \"admin\"",
                "then",
                "Button \"Console\"",
                "else",
                "Hotspot \"Ask\"",
                "Picture \"img/a.png\"",
            ]
        );
    }

    #[test]
    fn rows_can_list_what_is_on_top_first() {
        let titles: Vec<String> = rows_in(&screen(), true).into_iter().map(|r| r.title).collect();
        assert_eq!(
            titles,
            [
                "Picture \"img/a.png\"",
                "Condition \"admin\"",
                "then",
                "Button \"Console\"",
                "else",
                "Hotspot \"Ask\"",
                "Text \"Hello\"",
            ]
        );
    }

    #[test]
    fn paths_reach_into_groups() {
        let mut s = screen();
        let inside = ItemPath::top(1).child(List::Else, 0);
        assert_eq!(title(item(&s, &inside).unwrap()), "Hotspot \"Ask\"");
        assert_eq!(inside.parent(), Some(ItemPath::top(1)));
        assert!(inside.within(&ItemPath::top(1)));
        assert!(item(&s, &ItemPath::top(1).child(List::Then, 5)).is_none());
        assert!(
            item(&s, &ItemPath::top(0).child(List::Then, 0)).is_none(),
            "Text is no group"
        );
        if let Some(Item::Button { label, .. }) = item_mut(&mut s, &inside) {
            *label = "Changed".into();
        }
        assert_eq!(title(item(&s, &inside).unwrap()), "Hotspot \"Changed\"");
    }

    #[test]
    fn what_shows_follows_the_conditions() {
        let s = screen();
        let mut samples = Samples::default();
        let then = ItemPath::top(1).child(List::Then, 0);
        let otherwise = ItemPath::top(1).child(List::Else, 0);
        assert!(!shows(&s, &then, &samples) && shows(&s, &otherwise, &samples));
        samples.ticks.insert("admin".into(), true);
        assert!(shows(&s, &then, &samples) && !shows(&s, &otherwise, &samples));
        assert!(shows(&s, &ItemPath::top(2), &samples));
    }

    #[test]
    fn the_selection_follows_its_item_through_undo() {
        let old = screen();
        let mut new = old.clone();
        // The picture sent to the back.
        let pic = new.items.remove(2);
        new.items.insert(0, pic);
        assert_eq!(
            follow_selection(&old, &new, &[ItemPath::top(2)]),
            [ItemPath::top(0)],
            "the picture, not what took its place"
        );
        let mut fewer = old.clone();
        fewer.items.remove(1);
        assert_eq!(
            came_back(&fewer, &old),
            [ItemPath::top(1)],
            "the group, not its buttons"
        );
        assert!(came_back(&old, &fewer).is_empty());
    }
}
