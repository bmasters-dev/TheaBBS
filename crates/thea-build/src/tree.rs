//! Where an item is in a screen: items form a tree, since a condition group
//! (`If`) holds items of its own in `then` and `else` (plan-m10.md).

use thea_expr::Env;
use thea_screen::resolve::decide;
use thea_screen::types::{ButtonStyle, Item, Screen};

/// Which list of items a step goes into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum List {
    /// The screen's own `items`.
    Top,
    /// The `then` items of the condition group the step before named.
    Then,
    /// Its `else` items.
    Else,
}

/// One step down the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Step {
    pub list: List,
    pub index: usize,
}

/// An item's place: the first step is in [`List::Top`], each further step
/// in the `then` or `else` of the group before it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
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
    let mut out = Vec::new();
    for (i, item) in screen.items.iter().enumerate() {
        add_rows(item, ItemPath::top(i), &mut out);
    }
    out
}

fn add_rows(item: &Item, path: ItemPath, out: &mut Vec<Row>) {
    out.push(Row {
        path: path.clone(),
        title: title(item),
        heading: false,
    });
    if let Item::If { then, otherwise, .. } = item {
        for (list, items, name) in [(List::Then, then, "then"), (List::Else, otherwise, "else")] {
            if list == List::Else && items.is_empty() {
                continue;
            }
            out.push(Row {
                path: path.child(list, usize::MAX),
                title: name.to_string(),
                heading: true,
            });
            for (j, child) in items.iter().enumerate() {
                add_rows(child, path.child(list, j), out);
            }
        }
    }
}

/// What the item panel calls an item.
pub fn title(item: &Item) -> String {
    let hint = match item {
        Item::Text { text, .. } => Some(text.clone()),
        Item::Image { src, .. } => Some(src.clone()),
        Item::Button { style, label, .. } => Some(match style {
            ButtonStyle::Raised { caption } | ButtonStyle::Flat { caption } if !caption.is_empty() => {
                caption.replace('&', "")
            }
            _ if !label.is_empty() => label.clone(),
            ButtonStyle::Hotspot => "hotspot".into(),
            ButtonStyle::ImageButton { normal, .. } => normal.clone(),
            _ => String::new(),
        }),
        Item::Field { id, .. } => Some(id.clone()),
        Item::If { when, .. } => Some(when.clone()),
        Item::Include(name) => Some(name.clone()),
        Item::Generated { plugin, .. } => Some(plugin.clone()),
        Item::Sound { src, .. } => Some(src.clone()),
        Item::Card { card, .. } => Some(card.clone()),
        _ => item.id().map(str::to_string),
    };
    let kind = match item {
        Item::If { .. } => "Condition",
        Item::RoundRect { .. } => "Rounded rectangle",
        Item::Rect { .. } => "Rectangle",
        Item::Image { .. } => "Picture",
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
                "Button \"Ask\"",
                "Picture \"img/a.png\"",
            ]
        );
    }

    #[test]
    fn paths_reach_into_groups() {
        let mut s = screen();
        let inside = ItemPath::top(1).child(List::Else, 0);
        assert_eq!(title(item(&s, &inside).unwrap()), "Button \"Ask\"");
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
        assert_eq!(title(item(&s, &inside).unwrap()), "Button \"Changed\"");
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
}
