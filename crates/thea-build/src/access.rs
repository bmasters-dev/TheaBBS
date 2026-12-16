//! Accessibility (plan-m10.md 10.9, D-95): what a screen reader would be
//! missing, which the builder won't publish without; the Tab order, as the
//! terminal follows it; and how readable text is against what's under it.

use thea_screen::color::Rgba;
use thea_screen::types::{ButtonStyle, Item, Screen};

use crate::tree::{self, ItemPath};

/// Something a screen reader needs that the screen doesn't give.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Need {
    pub path: ItemPath,
    /// "The button "Go" has no label".
    pub what: String,
    /// It's a picture: alt text, or marked as decoration, settles it.
    pub picture: bool,
    /// Words it could take: a button's tip, without its key.
    pub suggest: Option<String>,
}

/// A tip's words without the key it names: "Mail (key M)" is "Mail".
pub fn tip_words(tip: &str) -> Option<String> {
    let t = tip.trim();
    let t = match t.rfind(" (key ") {
        Some(i) if t.ends_with(')') => t[..i].trim(),
        _ => t,
    };
    (!t.is_empty()).then(|| t.to_string())
}

/// A caption's words, without the `&` that marks its key.
fn spoken(caption: &str) -> String {
    caption.replace('&', "").trim().to_string()
}

/// Every button and field without a label a screen reader can speak, and
/// every picture neither described nor marked as decoration, in list
/// order (those in condition groups too: someone sees them).
pub fn missing(screen: &Screen) -> Vec<Need> {
    let mut out = Vec::new();
    for path in tree::paths(screen) {
        let Some(item) = tree::item(screen, &path) else {
            continue;
        };
        // The board's rule (it publishes at a set time by it too).
        if !thea_screen::spoken::needs_words(item) {
            continue;
        }
        let name = tree::title(item);
        let (what, picture, suggest) = match item {
            Item::Button {
                label, style, tip, ..
            } if label.trim().is_empty() => {
                let caption = match style {
                    ButtonStyle::Raised { caption } | ButtonStyle::Flat { caption } => spoken(caption),
                    _ => String::new(),
                };
                if !caption.is_empty() {
                    continue;
                }
                let tip = tip_words(tip);
                match &tip {
                    Some(t) => (
                        format!("{name} (\"{t}\") has only a tip: give it words for screen readers"),
                        false,
                        tip,
                    ),
                    None => (
                        format!("{name} has nothing a screen reader can say: give it words"),
                        false,
                        None,
                    ),
                }
            }
            Item::Field { label, id, .. } if label.trim().is_empty() => (
                format!("the field \"{id}\" has no words for screen readers"),
                false,
                None,
            ),
            Item::Image { alt: None, .. } => (
                format!("{name} needs words for screen readers, or marking as only decoration"),
                true,
                None,
            ),
            _ => continue,
        };
        out.push(Need {
            path,
            what,
            picture,
            suggest,
        });
    }
    out
}

/// The buttons and fields in the order Tab goes through them: those with a
/// place first, by it, then the rest in list order, as the terminal does.
pub fn tab_order(screen: &Screen) -> Vec<ItemPath> {
    let mut order: Vec<(u32, usize, ItemPath)> = tree::paths(screen)
        .into_iter()
        .enumerate()
        .filter_map(|(i, p)| match tree::item(screen, &p)? {
            Item::Button { tab, .. } | Item::Field { tab, .. } => Some((tab.unwrap_or(u32::MAX), i, p)),
            _ => None,
        })
        .collect();
    order.sort_by_key(|(t, i, _)| (*t, *i));
    order.into_iter().map(|(.., p)| p).collect()
}

/// Takes every place in the Tab order away (all in list order).
pub fn clear_tab_order(screen: &mut Screen) {
    for p in tree::paths(screen) {
        if let Some(Item::Button { tab, .. } | Item::Field { tab, .. }) = tree::item_mut(screen, &p) {
            *tab = None;
        }
    }
}

/// Gives `path` place `n` in the Tab order. False if it isn't a button or
/// field.
pub fn set_tab(screen: &mut Screen, path: &ItemPath, n: u32) -> bool {
    match tree::item_mut(screen, path) {
        Some(Item::Button { tab, .. } | Item::Field { tab, .. }) => {
            *tab = Some(n);
            true
        }
        _ => false,
    }
}

/// A color's relative luminance (WCAG 2), from 0 (black) to 1 (white).
pub fn luminance(c: Rgba) -> f64 {
    let lin = |v: u8| {
        let v = f64::from(v) / 255.0;
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.0) + 0.7152 * lin(c.1) + 0.0722 * lin(c.2)
}

/// The contrast ratio of two luminances: 1 (none) to 21 (black on white).
pub fn ratio(a: f64, b: f64) -> f64 {
    let (hi, lo) = if a > b { (a, b) } else { (b, a) };
    (hi + 0.05) / (lo + 0.05)
}

/// Below this, text is hard to read (WCAG's least for large text).
pub const LEAST_CONTRAST: f64 = 3.0;

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use std::path::Path;

    #[test]
    fn every_starter_screen_passes_the_check() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../starter/screens");
        let names = thea_screen::folder::Folder::new(&dir).screens();
        assert!(names.len() > 10);
        for name in names {
            let pkg = thea_screen::package::Package::load(&dir.join(format!("{name}.screen"))).unwrap();
            let needs: Vec<String> = missing(&pkg.screen).into_iter().map(|n| n.what).collect();
            assert!(needs.is_empty(), "{name}: {needs:?}");
        }
        assert_eq!(tip_words("Private mail (key M)").as_deref(), Some("Private mail"));
        assert_eq!(tip_words("  "), None);
    }

    fn screen(items: &str) -> Screen {
        thea_screen::package::parse(
            Path::new("t"),
            &format!(r##"(format: 1, background: Solid("#000000"), items: [{items}])"##),
        )
        .unwrap()
    }

    #[test]
    fn what_a_screen_reader_would_miss() {
        let s = screen(
            r#"
            Button(rect: (0, 0, 10, 10), style: Raised(caption: "&Go"), actions: []),
            Button(rect: (0, 0, 10, 10), style: Hotspot, actions: []),
            Button(rect: (0, 0, 10, 10), style: Hotspot, label: "Map", actions: []),
            Button(rect: (0, 0, 10, 10), style: Raised(caption: "&"), actions: []),
            If(when: "vip", then: [Field(id: "name", rect: (0, 0, 10, 10), kind: Text(max: 20))]),
            Image(rect: (0, 0, 10, 10), src: "a.png"),
            Image(rect: (0, 0, 10, 10), src: "b.png", alt: ""),
            Image(rect: (0, 0, 10, 10), src: "c.png", alt: "A map"),
        "#,
        );
        let m = missing(&s);
        assert_eq!(m.len(), 4, "{m:?}");
        assert_eq!(m[0].path, ItemPath::top(1));
        assert_eq!(m[1].path, ItemPath::top(3), "a caption of only & says nothing");
        assert_eq!(m[2].path.depth(), 1, "inside the group too");
        assert!(m[2].what.contains("\"name\""));
        assert!(m[3].picture && m[3].path == ItemPath::top(5));
    }

    #[test]
    fn tab_goes_by_place_then_list_order() {
        let mut s = screen(
            r#"
            Button(rect: (0, 0, 10, 10), style: Hotspot, actions: []),
            Button(rect: (0, 0, 10, 10), style: Hotspot, actions: []),
            Text(rect: (0, 0, 10, 10), text: "x", font: Font(face: "sans", size: (0, 12)), color: "white"),
            Button(rect: (0, 0, 10, 10), style: Hotspot, tab: Some(1), actions: []),
        "#,
        );
        let tops = |s: &Screen| -> Vec<usize> { tab_order(s).iter().map(|p| p.0[0].index).collect() };
        assert_eq!(tops(&s), [3, 0, 1]);
        assert!(set_tab(&mut s, &ItemPath::top(1), 2));
        assert!(!set_tab(&mut s, &ItemPath::top(2), 3), "text has no place");
        assert_eq!(tops(&s), [3, 1, 0]);
        clear_tab_order(&mut s);
        assert_eq!(tops(&s), [0, 1, 3]);
    }

    #[test]
    fn contrast_as_wcag_measures_it() {
        let (black, white) = (Rgba(0, 0, 0, 255), Rgba(255, 255, 255, 255));
        assert!((ratio(luminance(black), luminance(white)) - 21.0).abs() < 0.01);
        let gray = luminance(Rgba(119, 119, 119, 255));
        assert!(ratio(gray, luminance(white)) > 4.4 && ratio(gray, luminance(white)) < 4.6);
        assert!(ratio(luminance(Rgba(100, 0, 0, 255)), luminance(black)) < LEAST_CONTRAST);
    }
}
