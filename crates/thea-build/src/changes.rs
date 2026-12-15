//! What changed between two versions of a screen, in a few words, for the
//! list of published versions (plan-m10.md 10.7).

use std::collections::BTreeMap;

use thea_screen::package::Package;
use thea_screen::types::{Item, Screen};

use crate::{settings, tree};

/// Each item as text, without what is inside it (a group's own fields).
fn items(screen: &Screen) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for path in tree::paths(screen) {
        let Some(item) = tree::item(screen, &path) else {
            continue;
        };
        let mut own = item.clone();
        if let Item::If { then, otherwise, .. } = &mut own {
            then.clear();
            otherwise.clear();
        }
        *out.entry(ron::to_string(&own).unwrap_or_default()).or_insert(0) += 1;
    }
    out
}

/// How many of `a` are not in `b`.
fn missing(a: &BTreeMap<String, usize>, b: &BTreeMap<String, usize>) -> usize {
    a.iter()
        .map(|(k, n)| n.saturating_sub(b.get(k).copied().unwrap_or(0)))
        .sum()
}

fn count(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// What `new` changed from `old`: "2 items added, 1 changed; Title,
/// Background changed; 1 picture added", or "no changes".
pub fn summary(old: &Package, new: &Package) -> String {
    let mut parts = Vec::new();
    let (was, now) = (items(&old.screen), items(&new.screen));
    let (gone, came) = (missing(&was, &now), missing(&now, &was));
    // An item gone and one come in its place is most likely one changed.
    let changed = gone.min(came);
    // "1 item added, 2 changed": only the first says what they are.
    let said: Vec<String> = [
        (came - changed, "added"),
        (gone - changed, "taken out"),
        (changed, "changed"),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .enumerate()
    .map(|(i, (n, what))| match i {
        0 => format!("{} {what}", count(n, "item", "items")),
        _ => format!("{n} {what}"),
    })
    .collect();
    if !said.is_empty() {
        parts.push(said.join(", "));
    }
    let fields: Vec<&str> = settings::ALL
        .iter()
        .filter(|p| settings::get(&old.screen, p.key) != settings::get(&new.screen, p.key))
        .map(|p| p.label)
        .collect();
    if !fields.is_empty() {
        parts.push(format!("{} changed", fields.join(", ")));
    }
    let pics = |a: &Package, b: &Package| a.assets.keys().filter(|k| !b.assets.contains_key(*k)).count();
    let (added, removed) = (pics(new, old), pics(old, new));
    let redone = new
        .assets
        .iter()
        .filter(|(k, v)| old.assets.get(*k).is_some_and(|o| o != *v))
        .count();
    for (n, what) in [(added, "added"), (removed, "taken out"), (redone, "changed")] {
        if n > 0 {
            parts.push(format!("{} {what}", count(n, "file", "files")));
        }
    }
    if parts.is_empty() {
        "no changes to what members see".into()
    } else {
        parts.join("; ")
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use std::path::Path;

    fn pkg(src: &str) -> Package {
        Package::from_source(Path::new("t"), src).unwrap()
    }

    #[test]
    fn says_what_changed() {
        let a = pkg(r##"(format: 1, title: "A", background: Solid("#000000"), items: [
            Text(rect: (0, 0, 10, 10), text: "one", font: Font(face: "sans", size: (0, 12)), color: "white"),
            Text(rect: (0, 20, 10, 10), text: "two", font: Font(face: "sans", size: (0, 12)), color: "white"),
        ])"##);
        assert_eq!(summary(&a, &a), "no changes to what members see");
        let b = pkg(r##"(format: 1, title: "B", background: Solid("#000000"), items: [
            Text(rect: (0, 0, 10, 10), text: "one", font: Font(face: "sans", size: (0, 12)), color: "white"),
            Text(rect: (0, 20, 10, 10), text: "TWO", font: Font(face: "sans", size: (0, 12)), color: "white"),
            Text(rect: (0, 40, 10, 10), text: "three", font: Font(face: "sans", size: (0, 12)), color: "white"),
        ])"##);
        assert_eq!(summary(&a, &b), "1 item added, 1 changed; Title changed");
        let mut c = a.clone();
        c.screen.items.clear();
        c.assets.insert("p.png".into(), vec![1]);
        assert_eq!(summary(&a, &c), "2 items taken out; 1 file added");
    }
}
