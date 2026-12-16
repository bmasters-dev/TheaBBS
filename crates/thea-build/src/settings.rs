//! The screen's own settings (plan-m10.md 10.6), shown in the Selected
//! panel when nothing is selected: title, canvas size, background, margin,
//! how members' machines keep it, the wipe it arrives with, and its menus
//! and timers as screen format. Read and written as text, like an item's
//! fields in [`crate::props`].

use thea_screen::types::{Background, Cache, Fit, MenuBarEntry, Screen, Timer, Transition};

use crate::make::FileKind;
use crate::props::{Kind, Prop, color, int, opt, p, plain, ron_value, word};

/// The biggest canvas side the builder offers.
pub const MAX_SIDE: i64 = 8192;

pub const CACHE: &[&str] = &["None", "Session", "Persistent"];

/// Every wipe, each direction its own word.
pub const TRANSITIONS: &[&str] = &[
    "None",
    "Fade",
    "Random",
    "SweepVertical",
    "SweepHorizontal",
    "BigBlock",
    "SmallBlock",
    "Venetian(Horizontal)",
    "Venetian(Vertical)",
    "Scroll(Up)",
    "Scroll(Down)",
    "Scroll(Left)",
    "Scroll(Right)",
    "Uncover(N)",
    "Uncover(NE)",
    "Uncover(E)",
    "Uncover(SE)",
    "Uncover(S)",
    "Uncover(SW)",
    "Uncover(W)",
    "Uncover(NW)",
    "Cover(N)",
    "Cover(NE)",
    "Cover(E)",
    "Cover(SE)",
    "Cover(S)",
    "Cover(SW)",
    "Cover(W)",
    "Cover(NW)",
    "Clockwise",
    "CounterClockwise",
    "ToBlack",
    "ToWhite",
    "ShutterOut(Horizontal)",
    "ShutterOut(Vertical)",
    "ShutterIn(Horizontal)",
    "ShutterIn(Vertical)",
    "RectangleOut",
    "RectangleIn",
    "QuartersOut",
    "QuartersIn",
];

pub const ALL: &[Prop] = &[
    p(
        "title",
        "Title",
        Kind::Text,
        "The window's title on the member's terminal",
    ),
    p(
        "width",
        "Canvas width",
        Kind::Int {
            min: 64,
            max: MAX_SIDE,
        },
        "In canvas units; the terminal scales the canvas to its window",
    ),
    p(
        "height",
        "Canvas height",
        Kind::Int {
            min: 64,
            max: MAX_SIDE,
        },
        "In canvas units",
    ),
    p(
        "background",
        "Background color",
        Kind::Color { none: false },
        "Fills the screen, and shows under and around a background picture",
    ),
    p(
        "bg_picture",
        "Background picture",
        Kind::File {
            kind: FileKind::Picture,
            optional: true,
        },
        "A picture over the whole screen; (none) for the color alone",
    ),
    p(
        "bg_fit",
        "Picture fit",
        Kind::Choice(crate::props::FIT),
        "How the picture fills the screen",
    ),
    p(
        "bg_opacity",
        "Picture opacity",
        Kind::Num {
            min: 0.0,
            max: 1.0,
            step: 0.05,
        },
        "Below 1 the color shows through",
    ),
    p(
        "margin",
        "Margin color",
        Kind::Color { none: true },
        "What fills the window round a canvas of another shape; empty for the background",
    ),
    p(
        "cache",
        "Kept by members",
        Kind::Choice(CACHE),
        "None: sent each time. Session: once a visit. Persistent: kept between visits until it changes. A member's own details in it (their username) make a copy for each member; the clock and minutes on don't: they are filled in as it shows",
    ),
    p(
        "transition",
        "Arrives with",
        Kind::Choice(TRANSITIONS),
        "The wipe the screen is drawn with",
    ),
    p(
        "transition_ms",
        "Wipe time (ms)",
        Kind::Int { min: 0, max: 10_000 },
        "0 for the terminal's own",
    ),
    p(
        "menus",
        "Menu bar",
        Kind::RonLong,
        "A list of Menu(title: \"File\", items: [Item(text: \"Quit\", actions: [SignOut])]) in screen format",
    ),
    p(
        "timers",
        "Timers",
        Kind::RonLong,
        "A list of Timer(after: 10, actions: [Goto(\"main\")]) in screen format",
    ),
];

/// The fields the screen has now, with their values. The picture's own
/// fields show only when it has one.
pub fn fields(screen: &Screen) -> Vec<(&'static Prop, Option<String>)> {
    ALL.iter()
        .filter_map(|p| get(screen, p.key).map(|v| (p, Some(v))))
        .collect()
}

fn pretty<T: serde::Serialize>(v: &T) -> String {
    let config = ron::ser::PrettyConfig::default()
        .indentor("  ".to_string())
        .struct_names(true);
    ron::ser::to_string_pretty(v, config).unwrap_or_default()
}

/// A field as text, or none if the screen hasn't that field now.
pub fn get(s: &Screen, key: &str) -> Option<String> {
    let picture = match &s.background {
        Background::Image {
            src, fit, opacity, ..
        } => Some((src, fit, opacity)),
        Background::Solid(_) => None,
    };
    Some(match key {
        "title" => s.title.clone(),
        "width" => s.canvas().0.to_string(),
        "height" => s.canvas().1.to_string(),
        "background" => match &s.background {
            Background::Solid(c) => c.clone(),
            Background::Image { color, .. } => color.clone().unwrap_or_else(|| "#000000".into()),
        },
        "bg_picture" => picture.map(|p| p.0.clone()).unwrap_or_default(),
        "bg_fit" => word(picture?.1),
        "bg_opacity" => picture?.2.unwrap_or(1.0).to_string(),
        "margin" => match &s.margin {
            None => String::new(),
            Some(Background::Solid(c)) => c.clone(),
            // A picture margin is left to the screen file.
            Some(Background::Image { .. }) => return None,
        },
        "cache" => word(&s.cache),
        "transition" => word(&s.transition),
        "transition_ms" => s.transition_ms.unwrap_or(0).to_string(),
        "menus" => {
            if s.menus.is_empty() {
                String::new()
            } else {
                pretty(&s.menus)
            }
        }
        "timers" => {
            if s.timers.is_empty() {
                String::new()
            } else {
                pretty(&s.timers)
            }
        }
        _ => return None,
    })
}

/// Sets a field from text, or says what's wrong and changes nothing.
pub fn set(s: &mut Screen, key: &str, value: &str) -> Result<(), String> {
    match key {
        "title" => s.title = value.trim().to_string(),
        "width" | "height" => {
            let n = int(value, 64, MAX_SIDE)? as u32;
            let (mut w, mut h) = s.canvas();
            if key == "width" {
                w = n;
            } else {
                h = n;
            }
            s.canvas = ((w, h) != thea_screen::types::DEFAULT_CANVAS).then_some((w, h));
        }
        "background" => {
            let c = color(value)?;
            match &mut s.background {
                Background::Solid(old) => *old = c,
                Background::Image { color, .. } => *color = Some(c),
            }
        }
        "bg_picture" => {
            let src = opt(value);
            s.background = match (
                std::mem::replace(&mut s.background, Background::Solid(String::new())),
                src,
            ) {
                (Background::Solid(c), Some(src)) => Background::Image {
                    src,
                    fit: Fit::Cover,
                    opacity: None,
                    color: Some(c),
                },
                (
                    Background::Image {
                        fit, opacity, color, ..
                    },
                    Some(src),
                ) => Background::Image {
                    src,
                    fit,
                    opacity,
                    color,
                },
                (Background::Image { color, .. }, None) => {
                    Background::Solid(color.unwrap_or_else(|| "#000000".into()))
                }
                (solid, None) => solid,
            };
        }
        "bg_fit" => {
            let f = ron_value::<Fit>(value)?;
            match &mut s.background {
                Background::Image { fit, .. } => *fit = f,
                Background::Solid(_) => return Err("choose a background picture first".into()),
            }
        }
        "bg_opacity" => {
            let o: f32 = value.trim().parse().map_err(|_| "from 0 to 1")?;
            if !(0.0..=1.0).contains(&o) {
                return Err("from 0 to 1".into());
            }
            match &mut s.background {
                Background::Image { opacity, .. } => *opacity = (o < 1.0).then_some(o),
                Background::Solid(_) => return Err("choose a background picture first".into()),
            }
        }
        "margin" => {
            s.margin = match opt(value) {
                None => None,
                Some(c) => Some(Background::Solid(color(&c)?)),
            }
        }
        "cache" => s.cache = ron_value::<Cache>(value)?,
        "transition" => s.transition = ron_value::<Transition>(value)?,
        "transition_ms" => {
            let n = int(value, 0, 10_000)? as u32;
            s.transition_ms = (n > 0).then_some(n);
        }
        "menus" => {
            s.menus = if value.trim().is_empty() {
                Vec::new()
            } else {
                ron_list::<MenuBarEntry>(value)?
            }
        }
        "timers" => {
            s.timers = if value.trim().is_empty() {
                Vec::new()
            } else {
                ron_list::<Timer>(value)?
            }
        }
        _ => return Err(format!("a screen has no {key:?}")),
    }
    Ok(())
}

/// A list in screen format, its errors naming the line.
fn ron_list<T: serde::de::DeserializeOwned>(text: &str) -> Result<Vec<T>, String> {
    ron::Options::default()
        .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
        .from_str::<Vec<T>>(text.trim())
        .map_err(|e| {
            let what = plain(&e.code.to_string());
            format!("line {}, column {}: {what}", e.span.start.line, e.span.start.col)
        })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn blank() -> Screen {
        thea_screen::package::parse(
            std::path::Path::new("t"),
            r##"(format: 1, background: Solid("#202030"))"##,
        )
        .unwrap()
    }

    #[test]
    fn every_field_reads_back_what_it_was_given() {
        let mut s = blank();
        for (k, v) in [
            ("title", "Welcome"),
            ("width", "800"),
            ("height", "600"),
            ("background", "navy"),
            ("margin", "#101010"),
            ("cache", "Session"),
            ("transition", "Scroll(Left)"),
            ("transition_ms", "400"),
        ] {
            set(&mut s, k, v).unwrap();
            assert_eq!(get(&s, k).as_deref(), Some(v), "{k}");
        }
        assert_eq!(s.canvas, Some((800, 600)));
        set(&mut s, "width", "1920").unwrap();
        set(&mut s, "height", "1080").unwrap();
        assert_eq!(s.canvas, None, "the default size isn't written");
        assert!(set(&mut s, "width", "10").is_err());
        assert!(set(&mut s, "transition", "Sideways").is_err());
        assert!(set(&mut s, "background", "plaid").is_err());
    }

    #[test]
    fn a_background_picture_keeps_the_color_underneath() {
        let mut s = blank();
        assert!(get(&s, "bg_fit").is_none(), "no picture, no fit");
        assert!(set(&mut s, "bg_fit", "Tile").is_err());
        set(&mut s, "bg_picture", "img/sky.png").unwrap();
        assert_eq!(get(&s, "background").as_deref(), Some("#202030"));
        set(&mut s, "bg_fit", "Tile").unwrap();
        set(&mut s, "bg_opacity", "0.5").unwrap();
        set(&mut s, "background", "black").unwrap();
        set(&mut s, "bg_picture", "img/sea.png").unwrap();
        assert_eq!(get(&s, "bg_fit").as_deref(), Some("Tile"));
        set(&mut s, "bg_picture", "").unwrap();
        assert_eq!(s.background, Background::Solid("black".into()));
    }

    #[test]
    fn menus_and_timers_are_screen_format() {
        let mut s = blank();
        set(&mut s, "timers", "[Timer(after: 10, actions: [Back])]").unwrap();
        assert_eq!(s.timers.len(), 1);
        let text = get(&s, "timers").unwrap();
        set(&mut s, "timers", &text).unwrap();
        assert_eq!(s.timers.len(), 1, "its own text reads back");
        let e = set(&mut s, "menus", "[\n  Menu(title: \"F\", items: [Nope])\n]").unwrap_err();
        assert!(e.starts_with("line 2"), "{e}");
        set(&mut s, "timers", "").unwrap();
        assert!(s.timers.is_empty());
        for t in TRANSITIONS {
            set(&mut s, "transition", t).unwrap();
            assert_eq!(get(&s, "transition").as_deref(), Some(*t));
        }
    }
}
