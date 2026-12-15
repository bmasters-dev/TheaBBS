//! The layouts TheaBBS comes with (plan-m10.md 10.5): screens with snap
//! boxes, ready for buttons and pictures. A board's own layouts are packed
//! screens in `screen-layouts/`; these are made here, from text, so they
//! need no files.

use crate::doc::Extras;
use crate::snap::{Anchor, Holds, SnapBox};
use std::path::Path;
use thea_screen::package::Package;

/// A layout that comes with TheaBBS.
#[derive(Debug, Clone, Copy)]
pub struct Builtin {
    pub name: &'static str,
    pub about: &'static str,
    source: &'static str,
    boxes: fn() -> Vec<SnapBox>,
}

/// The title bar every built-in layout starts with.
const TITLE: &str = r##"
        Rect(rect: (0, 0, 1920, 130), fill: Solid("#18185a")),
        Line(points: [(0, 130), (1920, 130)], pen: (color: "#d4af37", width: 3)),
        Text(rect: (40, 25, 1000, 80), text: "{bbs.name}", font: (face: "serif", size: (0, 64), style: [Bold]), color: "#ffd75e"),
"##;

pub const BUILTIN: [Builtin; 4] = [
    Builtin {
        name: "Menu",
        about: "A title, a picture on the left, and eight buttons in two columns",
        source: r##"(format: 1, title: "Menu", background: Solid("#101030"), items: [TITLE
        Text(rect: (1000, 40, 880, 60), text: "Menu", font: (face: "sans", size: (0, 44)), color: "white", align: Right),
    ])"##,
        boxes: || {
            vec![
                SnapBox {
                    name: "Picture".into(),
                    rect: (80, 200, 640, 760),
                    holds: Holds::Pictures,
                    ..SnapBox::default()
                },
                SnapBox {
                    name: "Menu buttons".into(),
                    rect: (800, 200, 1040, 760),
                    rows: 4,
                    columns: 2,
                    gap: 40,
                    holds: Holds::Buttons,
                    ..SnapBox::default()
                },
            ]
        },
    },
    Builtin {
        name: "Gallery",
        about: "A title and six pictures in a grid",
        source: r##"(format: 1, title: "Gallery", background: Solid("#202020"), items: [TITLE
        Text(rect: (1000, 40, 880, 60), text: "Gallery", font: (face: "sans", size: (0, 44)), color: "white", align: Right),
    ])"##,
        boxes: || {
            vec![SnapBox {
                name: "Pictures".into(),
                rect: (80, 190, 1760, 800),
                rows: 2,
                columns: 3,
                gap: 40,
                padding: 10,
                holds: Holds::Pictures,
                ..SnapBox::default()
            }]
        },
    },
    Builtin {
        name: "Form",
        about: "A title, five labels beside five boxes to fill in, and two buttons",
        source: r##"(format: 1, title: "Form", background: Solid("#1c2733"), items: [TITLE
        Text(rect: (1000, 40, 880, 60), text: "Form", font: (face: "sans", size: (0, 44)), color: "white", align: Right),
    ])"##,
        boxes: || {
            vec![
                SnapBox {
                    name: "Labels".into(),
                    rect: (160, 220, 560, 600),
                    rows: 5,
                    gap: 30,
                    holds: Holds::Text,
                    ..SnapBox::default()
                },
                SnapBox {
                    name: "Boxes to fill in".into(),
                    rect: (760, 220, 1000, 600),
                    rows: 5,
                    gap: 30,
                    ..SnapBox::default()
                },
                SnapBox {
                    name: "Buttons".into(),
                    rect: (1160, 880, 600, 100),
                    columns: 2,
                    gap: 40,
                    holds: Holds::Buttons,
                    ..SnapBox::default()
                },
            ]
        },
    },
    Builtin {
        name: "Welcome",
        about: "A big picture, a few words of welcome, and three buttons",
        source: r##"(format: 1, title: "Welcome", background: Solid("#000000"), items: [TITLE
    ])"##,
        boxes: || {
            vec![
                SnapBox {
                    name: "Big picture".into(),
                    rect: (0, 133, 1920, 600),
                    holds: Holds::Pictures,
                    fill_pictures: true,
                    ..SnapBox::default()
                },
                SnapBox {
                    name: "Welcome words".into(),
                    rect: (160, 760, 1600, 120),
                    holds: Holds::Text,
                    anchor: Anchor::Center,
                    ..SnapBox::default()
                },
                SnapBox {
                    name: "Buttons".into(),
                    rect: (360, 920, 1200, 100),
                    columns: 3,
                    gap: 60,
                    holds: Holds::Buttons,
                    ..SnapBox::default()
                },
            ]
        },
    },
];

impl Builtin {
    /// The layout as a package, as if read from `screen-layouts/`.
    pub fn package(&self) -> Result<Package, String> {
        let source = self.source.replace("TITLE", TITLE);
        let mut pkg = Package::from_source(Path::new(self.name), &source).map_err(|e| e.to_string())?;
        let extras = Extras {
            boxes: (self.boxes)(),
            ..Extras::default()
        };
        pkg.builder = Some(ron::ser::to_string(&extras).map_err(|e| e.to_string())?);
        Ok(pkg)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::doc::Document;

    #[test]
    fn every_builtin_layout_loads_with_its_boxes() {
        for b in BUILTIN {
            let pkg = b.package().unwrap_or_else(|e| panic!("{}: {e}", b.name));
            let doc = Document::from_layout("new", pkg);
            assert!(!doc.extras.boxes.is_empty(), "{}", b.name);
            assert!(doc.dirty);
            for sb in &doc.extras.boxes {
                let (x, y, w, h) = sb.rect;
                let (cw, ch) = doc.screen.canvas();
                assert!(
                    x >= 0 && y >= 0 && x + w <= cw as i32 && y + h <= ch as i32,
                    "{} {}",
                    b.name,
                    sb.name
                );
            }
        }
    }
}
