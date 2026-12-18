//! The Properties panel's fields (plan-m10.md 10.6): what each kind of
//! item has, read and written as text, so the panel can show any of them
//! with the right control and several items can share one field. Anything
//! not here is still reachable: the panel also shows the whole item as
//! screen-format text.

use serde::Serialize;
use serde::de::DeserializeOwned;
use thea_screen::types::{
    Action, Align, Animate, ButtonStyle, Fill, Fit, FontStyle, Icon, IconPlace, Item, Key, Pen, PenStyle,
    Relief,
};

use crate::edit::fit_item;
use crate::geom::bounds;
use crate::make::FileKind;

/// The control a field gets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Int {
        min: i64,
        max: i64,
    },
    Num {
        min: f64,
        max: f64,
        step: f64,
    },
    Text,
    /// Several lines.
    Long,
    /// A color; `none` if it may be left empty (no outline, say).
    Color {
        none: bool,
    },
    /// A color, empty for none, or any fill written as screen format.
    Fill,
    Choice(&'static [&'static str]),
    Check,
    /// A file of the screen's; `optional` if it may be left empty.
    File {
        kind: FileKind,
        optional: bool,
    },
    /// A typeface: the logical ones or a font of the screen's.
    Face,
    /// A condition, checked as it is typed.
    Condition,
    /// What a button does: one action per line, as screen format.
    Actions,
    /// A small piece of screen format.
    Ron,
    /// A longer piece of screen format, over several lines.
    RonLong,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Prop {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    pub tip: &'static str,
}

pub const ALIGN: &[&str] = &["Left", "Center", "Right"];
pub const RELIEF: &[&str] = &["None", "Raised", "Lowered"];
pub const FIT: &[&str] = &["Stretch", "Center", "Tile", "Contain", "Cover"];
pub const ANIMATE: &[&str] = &["Always", "Hover"];
pub const PEN_STYLE: &[&str] = &["Solid", "Dash", "Dot", "DashDot", "DashDotDot"];
pub const BUTTON: &[&str] = &["Raised", "Flat", "Picture", "Hotspot"];
pub const ICON_PLACE: &[&str] = &["Left", "Above", "Right"];
/// The typefaces every board has (docs/screen-format.md).
pub const FACES: &[&str] = &[
    "sans", "serif", "mono", "symbol", "dingbats", "script", "logotype",
];

pub(crate) const fn p(key: &'static str, label: &'static str, kind: Kind, tip: &'static str) -> Prop {
    Prop {
        key,
        label,
        kind,
        tip,
    }
}

const PLACE: Kind = Kind::Int {
    min: -20000,
    max: 20000,
};
const SIZE: Kind = Kind::Int { min: 0, max: 20000 };

/// Every field, in the order the panel shows them.
pub const ALL: &[Prop] = &[
    p("x", "Left", PLACE, "From the canvas's left edge"),
    p("y", "Top", PLACE, "From the canvas's top edge"),
    p("w", "Width", SIZE, ""),
    p("h", "Height", SIZE, ""),
    p(
        "text",
        "Words",
        Kind::Long,
        "Placeholders such as {user.username} are filled in for each member",
    ),
    p("caption", "Caption", Kind::Text, "The words on the button"),
    p(
        "style",
        "Kind of button",
        Kind::Choice(BUTTON),
        "Picture uses pictures for its look; Hotspot is invisible, over a drawing",
    ),
    p(
        "normal",
        "Picture",
        Kind::File {
            kind: FileKind::Picture,
            optional: false,
        },
        "The button as it usually looks",
    ),
    p(
        "hover",
        "Picture, pointed at",
        Kind::File {
            kind: FileKind::Picture,
            optional: true,
        },
        "While the mouse is over it",
    ),
    p(
        "pressed",
        "Picture, pressed",
        Kind::File {
            kind: FileKind::Picture,
            optional: true,
        },
        "While it is pressed",
    ),
    p("color", "Color", Kind::Color { none: false }, ""),
    p(
        "face",
        "Typeface",
        Kind::Face,
        "sans, serif, mono… or a font in the screen's Files",
    ),
    p(
        "size",
        "Text size",
        Kind::Int { min: 4, max: 2000 },
        "Height of the letters, in canvas units",
    ),
    p("bold", "Bold", Kind::Check, ""),
    p("italic", "Italic", Kind::Check, ""),
    p("underline", "Underlined", Kind::Check, ""),
    p("strike", "Struck through", Kind::Check, ""),
    p("align", "Line up words", Kind::Choice(ALIGN), ""),
    p("wrap", "Wrap long lines", Kind::Check, ""),
    p(
        "relief",
        "Relief",
        Kind::Choice(RELIEF),
        "Letters raised or pressed in",
    ),
    p(
        "angle",
        "Turned (degrees)",
        Kind::Num {
            min: -360.0,
            max: 360.0,
            step: 1.0,
        },
        "Anticlockwise",
    ),
    p(
        "src",
        "File",
        Kind::File {
            kind: FileKind::Picture,
            optional: false,
        },
        "",
    ),
    p("fit", "Fit", Kind::Choice(FIT), "How the picture fills its box"),
    p(
        "animate",
        "Animation",
        Kind::Choice(ANIMATE),
        "When an animated picture (GIF, PNG or WebP) plays; a still picture stays still either way",
    ),
    p("radius", "Rounded corners", Kind::Int { min: 0, max: 2000 }, ""),
    p(
        "opacity",
        "Opacity",
        Kind::Num {
            min: 0.0,
            max: 1.0,
            step: 0.05,
        },
        "1 is solid; less lets what's under it show",
    ),
    p(
        "alt",
        "Said by screen readers",
        Kind::Text,
        "What the picture shows, in a few words",
    ),
    p(
        "decoration",
        "Only decoration",
        Kind::Check,
        "Screen readers skip it",
    ),
    p(
        "video",
        "Video",
        Kind::Text,
        "A video in one of the board's libraries: the library's short name, a slash, the file's name (skies/clouds.mp4)",
    ),
    p(
        "poster",
        "Poster",
        Kind::File {
            kind: FileKind::Picture,
            optional: true,
        },
        "The picture shown until it plays; a dark box with a play sign if none",
    ),
    p(
        "autoplay",
        "Plays by itself",
        Kind::Check,
        "Starts when the screen opens",
    ),
    p(
        "muted",
        "Sound off at first",
        Kind::Check,
        "The member can turn it on",
    ),
    p(
        "controls",
        "Play bar",
        Kind::Check,
        "Play, pause, seek and sound along its bottom; without it a click plays and pauses",
    ),
    p(
        "card",
        "Card",
        Kind::Text,
        "Such as \"AS\" for the ace of spades, or \"back\"",
    ),
    p(
        "pen",
        "Outline color",
        Kind::Color { none: true },
        "Empty for no outline",
    ),
    p("pen_width", "Outline width", Kind::Int { min: 1, max: 200 }, ""),
    p("pen_style", "Outline style", Kind::Choice(PEN_STYLE), ""),
    p(
        "fill",
        "Fill",
        Kind::Fill,
        "A color, empty for none, or a hatch, pattern or gradient written as screen format",
    ),
    p(
        "winding",
        "Fill overlaps",
        Kind::Check,
        "How parts that cross themselves are filled",
    ),
    p("tip", "Tooltip", Kind::Text, "Shown when the mouse rests on it"),
    p(
        "label",
        "Said by screen readers",
        Kind::Text,
        "For a button, its caption if empty; for a field, what it asks",
    ),
    p(
        "key",
        "Key",
        Kind::Text,
        "A key that presses it: F1, Enter, a letter, or \"any\" for any key",
    ),
    p(
        "tab",
        "Tab order",
        Kind::Int { min: 0, max: 9999 },
        "Lower comes first; 0 for list order",
    ),
    p(
        "icon",
        "Icon",
        Kind::File {
            kind: FileKind::Picture,
            optional: true,
        },
        "A small picture on the button",
    ),
    p(
        "icon_size",
        "Icon size",
        Kind::Int {
            min: Icon::MIN_SIZE as i64,
            max: Icon::MAX_SIZE as i64,
        },
        "In screen pixels",
    ),
    p("icon_place", "Icon goes", Kind::Choice(ICON_PLACE), ""),
    p(
        "on_hover",
        "Look when pointed at",
        Kind::Ron,
        "Glow, Darken, Outline(\"#ffffff\") or Tint(\"#ffd70060\"); empty for nothing",
    ),
    p(
        "on_press",
        "Look when pressed",
        Kind::Ron,
        "As for pointed at; empty to do the same",
    ),
    p(
        "actions",
        "What it does",
        Kind::Actions,
        "One action a line, such as Goto(\"files\") or Message(\"Hello\"); Choose… picks them from lists",
    ),
    p(
        "field_kind",
        "Kind of field",
        Kind::Ron,
        "Text(max: 40), Password, Number(min: 0, max: 99), Check, Choice([\"a\", \"b\"]) or MultiLine(max: 500)",
    ),
    p("required", "Must be filled in", Kind::Check, ""),
    p(
        "pattern",
        "Must match",
        Kind::Text,
        "A regular expression for the whole value; empty for anything",
    ),
    p("hint", "Hint when it doesn't", Kind::Text, ""),
    p(
        "value",
        "Starts with",
        Kind::Text,
        "Placeholders such as {user.location} are filled in",
    ),
    p(
        "when",
        "Shown when",
        Kind::Condition,
        "Such as user.approved or user.new.messages > 0",
    ),
    p("screen", "Screen", Kind::Text, "The screen whose items go here"),
    p("plugin", "Add-on", Kind::Text, ""),
    p("args", "Add-on's words", Kind::Text, ""),
    p(
        "sound",
        "Sound",
        Kind::File {
            kind: FileKind::Sound,
            optional: false,
        },
        "",
    ),
    p("repeat", "Over and over", Kind::Check, ""),
    p(
        "id",
        "Name",
        Kind::Text,
        "For buttons that select it or change its words, and fields' answers",
    ),
    p("note", "Your note", Kind::Long, "For you; members never see it"),
];

pub fn prop(key: &str) -> Option<&'static Prop> {
    ALL.iter().find(|p| p.key == key)
}

/// The fields `item` has, in panel order.
pub fn keys(item: &Item) -> Vec<&'static str> {
    ALL.iter()
        .map(|p| p.key)
        .filter(|k| get(item, k).is_some())
        .collect()
}

/// The fields all of `items` have, each with its value if they agree.
pub fn shared(items: &[&Item]) -> Vec<(&'static Prop, Option<String>)> {
    let Some(first) = items.first() else {
        return Vec::new();
    };
    keys(first)
        .into_iter()
        .filter(|k| items.iter().all(|i| get(i, k).is_some()))
        .filter_map(|k| {
            let p = prop(k)?;
            let v = get(first, k);
            let same = items.iter().all(|i| get(i, k) == v);
            Some((p, if same { v } else { None }))
        })
        .collect()
}

/// A value's word in screen format (`Center`).
/// A value as screen format, as the fields show it.
pub fn word_of<T: Serialize>(v: &T) -> String {
    word(v)
}

pub(crate) fn word<T: Serialize>(v: &T) -> String {
    // RON writes `None` as a raw name, `r#None`, so it isn't taken for
    // an Option's.
    ron::to_string(v).unwrap_or_default().replace("r#", "")
}

/// Reads a piece of screen format as the screen parser does.
pub fn ron_value<T: DeserializeOwned>(s: &str) -> Result<T, String> {
    ron::Options::default()
        .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
        .from_str::<T>(s.trim())
        .map_err(|e| plain(&e.code.to_string()))
}

/// RON's own words made short: a wrong name says only that, not every
/// right one.
pub(crate) fn plain(e: &str) -> String {
    let first = e.split(", expected one of").next().unwrap_or(e).trim();
    // The name between the first pair of backquotes, and the second.
    let quoted = |s: &str, n: usize| s.split('`').nth(2 * n + 1).unwrap_or_default().to_string();
    if first.starts_with("Unexpected variant named `") {
        return format!(
            "{:?} isn't one of the words that go here (docs/screen-format.md lists them)",
            quoted(first, 0)
        );
    }
    if first.starts_with("Unexpected missing field named `") || first.starts_with("missing field `") {
        let (field, of) = (quoted(first, 0), quoted(first, 1));
        return if of.is_empty() {
            format!("{field}: is missing: it has to be given")
        } else {
            format!("{of} needs its {field}: add {field}: …")
        };
    }
    if first.starts_with("Unexpected field named `") || first.starts_with("unknown field `") {
        let (field, of) = (quoted(first, 0), quoted(first, 1));
        return if of.is_empty() {
            format!("{field}: doesn't belong here")
        } else {
            format!("{of} has no {field}: take it out")
        };
    }
    if first.starts_with("Duplicate field named `") || first.starts_with("duplicate field `") {
        return format!("{}: is given twice", quoted(first, 0));
    }
    if let Some(c) = first.strip_prefix("Unexpected char ") {
        return format!("{c} doesn't belong here: something before it is missing or mistyped");
    }
    if first.contains("zip") || first.contains("Zip") || first.contains("is damaged") {
        return "that isn't a screen file the board can read: it is damaged or another kind of file".into();
    }
    let said = match first {
        "Expected identifier" => "a word goes here, such as Goto or Text",
        "Expected string" => "words in double quotes go here, \"like this\"",
        "Expected integer" | "Expected unsigned integer" => "a whole number goes here",
        "Expected float" => "a number goes here",
        "Expected boolean" => "true or false goes here",
        "Expected opening `[`" | "Expected array" => "a list goes here, in square brackets: [ … ]",
        "Expected closing `]`" => "a ] is missing to close the list",
        "Expected opening `(`" | "Expected struct" => "an opening ( is missing",
        "Expected closing `)`" => "a ) is missing",
        "Expected comma" => "a comma is missing between two things",
        "Unexpected end of RON" | "Unexpected end of input" => {
            "it stops too soon: something at the end is missing, such as a ) or ]"
        }
        "Expected option" => "a value or None goes here",
        _ => return first.to_string(),
    };
    said.to_string()
}

#[cfg(test)]
mod plain_words {
    #[test]
    fn the_parsers_words_are_put_plainly() {
        let p = super::plain;
        assert_eq!(
            p("Expected string"),
            "words in double quotes go here, \"like this\""
        );
        assert_eq!(
            p("Unexpected missing field named `font` in `Text`"),
            "Text needs its font: add font: …"
        );
        assert!(p("Unexpected char ']'").starts_with("']' doesn't belong here"));
        assert!(p("not a valid zip file: invalid Zip archive: Could not find EOCD").contains("damaged"));
        assert!(
            p("Unexpected variant named `Go` in enum `Action`, expected one of `Goto`").contains("\"Go\"")
        );
        assert_eq!(p("something new"), "something new");
    }
}

/// A choice as the panel shows it (#117 C8): plain words for the screen
/// format's own, which is still what is kept.
pub fn choice_words(key: &str, word: &str) -> String {
    fn dir(d: &str) -> &str {
        match d {
            "N" => "up",
            "NE" => "up and right",
            "E" => "right",
            "SE" => "down and right",
            "S" => "down",
            "SW" => "down and left",
            "W" => "left",
            "NW" => "up and left",
            "Horizontal" => "across",
            "Vertical" => "down",
            "Up" => "up",
            "Down" => "down",
            "Left" => "left",
            "Right" => "right",
            other => other,
        }
    }
    let inner = |w: &str| {
        w.split_once('(')
            .map(|(_, r)| r.trim_end_matches(')').to_string())
    };
    let said = match (key, word) {
        ("cache", "None") => "Not kept: sent on every visit",
        ("cache", "Session") => "Kept for the visit",
        ("cache", "Persistent") => "Kept between visits",
        ("transition", "None") => "None: shown at once",
        ("transition", "Random") => "A different one each time",
        ("transition", "SweepVertical") => "Sweep down",
        ("transition", "SweepHorizontal") => "Sweep across",
        ("transition", "BigBlock") => "Big blocks",
        ("transition", "SmallBlock") => "Small blocks",
        ("transition", "CounterClockwise") => "Counterclockwise",
        ("transition", "ToBlack") => "Through black",
        ("transition", "ToWhite") => "Through white",
        ("transition", "RectangleOut") => "A box growing",
        ("transition", "RectangleIn") => "A box shrinking",
        ("transition", "QuartersOut") => "Quarters opening",
        ("transition", "QuartersIn") => "Quarters closing",
        ("transition", w) if w.contains('(') => {
            let d = inner(w).unwrap_or_default();
            let how = match w.split('(').next().unwrap_or_default() {
                "Venetian" => "Blinds",
                "Scroll" => "Scroll",
                "Uncover" => "Uncover",
                "Cover" => "Cover",
                "ShutterOut" => "Shutters opening",
                "ShutterIn" => "Shutters closing",
                other => other,
            };
            return format!("{how}, {}", dir(&d));
        }
        ("relief", "None") => "Flat",
        ("relief", "Lowered") => "Sunken",
        ("pen_style", "Dash") => "Dashes",
        ("pen_style", "Dot") => "Dots",
        ("pen_style", "DashDot") => "Dash and dot",
        ("pen_style", "DashDotDot") => "Dash and two dots",
        ("fit" | "bg_fit", "Stretch") => "Stretched to fill",
        ("fit" | "bg_fit", "Center") => "Centered, as it is",
        ("fit" | "bg_fit", "Tile") => "Tiled",
        ("fit" | "bg_fit", "Contain") => "All of it, inside",
        ("fit" | "bg_fit", "Cover") => "Filling it, edges cut",
        ("style", "Hotspot") => "Hotspot (invisible)",
        ("animate", "Always") => "Plays all the time",
        ("animate", "Hover") => "Plays with the pointer on it",
        _ => word,
    };
    said.to_string()
}

/// "item:4:10: Unexpected …" as "line 3, column 10: …", counting the
/// box's own lines.
fn where_said(e: &str) -> String {
    let mut parts = e.splitn(4, ':');
    let (Some("item"), Some(line), Some(col), Some(msg)) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return plain(e);
    };
    match (line.parse::<usize>(), col.parse::<usize>()) {
        (Ok(l), Ok(c)) if l > 1 => format!("line {}, column {c}: {}", l - 1, plain(msg.trim())),
        _ => plain(msg.trim()),
    }
}

fn yes(b: bool) -> String {
    if b { "true" } else { "false" }.into()
}

fn truth(s: &str) -> Result<bool, String> {
    match s {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err("true or false".into()),
    }
}

pub(crate) fn int(s: &str, min: i64, max: i64) -> Result<i64, String> {
    let n: i64 = s.trim().parse().map_err(|_| "a whole number".to_string())?;
    if n < min || n > max {
        return Err(format!("from {min} to {max}"));
    }
    Ok(n)
}

pub(crate) fn color(s: &str) -> Result<String, String> {
    let s = s.trim();
    if thea_screen::color::parse_color(s).is_none() {
        let bare = s.trim_matches('"');
        if thea_screen::patterns::bits(&bare.to_lowercase()).is_some() {
            return Err(format!(
                "\u{201c}{bare}\u{201d} is a pattern, not a color: a fill takes Pattern(\"{bare}\", \"black\", \"white\"), with its two colors"
            ));
        }
        return Err(format!(
            "\u{201c}{s}\u{201d} isn't a color: #rrggbb, #rrggbbaa or a name such as navy"
        ));
    }
    Ok(s.to_string())
}

pub(crate) fn opt(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

fn note_mut(item: &mut Item) -> Option<&mut Option<String>> {
    match item {
        Item::Line { note, .. }
        | Item::Rect { note, .. }
        | Item::RoundRect { note, .. }
        | Item::Ellipse { note, .. }
        | Item::Arc { note, .. }
        | Item::Pie { note, .. }
        | Item::Chord { note, .. }
        | Item::Polygon { note, .. }
        | Item::Bezier { note, .. }
        | Item::Dots { note, .. }
        | Item::Text { note, .. }
        | Item::Image { note, .. }
        | Item::Video { note, .. }
        | Item::AddOn { note, .. }
        | Item::Card { note, .. }
        | Item::Button { note, .. }
        | Item::Field { note, .. }
        | Item::Sound { note, .. } => Some(note),
        Item::If { .. } | Item::Include(_) | Item::Generated { .. } => None,
    }
}

/// An outline that must be there (lines, arcs) or may not be.
enum PenSlot<'a> {
    Must(&'a mut Pen),
    May(&'a mut Option<Pen>),
}

fn pen_slot(item: &mut Item) -> Option<PenSlot<'_>> {
    match item {
        Item::Line { pen, .. } | Item::Arc { pen, .. } => Some(PenSlot::Must(pen)),
        Item::Rect { pen, .. }
        | Item::RoundRect { pen, .. }
        | Item::Ellipse { pen, .. }
        | Item::Pie { pen, .. }
        | Item::Chord { pen, .. }
        | Item::Polygon { pen, .. }
        | Item::Bezier { pen, .. } => Some(PenSlot::May(pen)),
        _ => None,
    }
}

/// `Some(None)`: it may have an outline and hasn't.
fn pen_of(item: &Item) -> Option<Option<&Pen>> {
    match item {
        Item::Line { pen, .. } | Item::Arc { pen, .. } => Some(Some(pen)),
        Item::Rect { pen, .. }
        | Item::RoundRect { pen, .. }
        | Item::Ellipse { pen, .. }
        | Item::Pie { pen, .. }
        | Item::Chord { pen, .. }
        | Item::Polygon { pen, .. }
        | Item::Bezier { pen, .. } => Some(pen.as_ref()),
        _ => None,
    }
}

fn fill_mut(item: &mut Item) -> Option<&mut Fill> {
    match item {
        Item::Rect { fill, .. }
        | Item::RoundRect { fill, .. }
        | Item::Ellipse { fill, .. }
        | Item::Pie { fill, .. }
        | Item::Chord { fill, .. }
        | Item::Polygon { fill, .. }
        | Item::Bezier { fill, .. } => Some(fill),
        _ => None,
    }
}

fn fill_text(fill: &Fill) -> String {
    match fill {
        Fill::None => String::new(),
        Fill::Solid(c) => c.clone(),
        other => word(other),
    }
}

fn caption_of(style: &ButtonStyle) -> Option<&String> {
    match style {
        ButtonStyle::Raised { caption } | ButtonStyle::Flat { caption } => Some(caption),
        _ => None,
    }
}

fn key_text(key: &Option<Key>) -> String {
    match key {
        None => String::new(),
        Some(Key::AnyKey) => "any".into(),
        Some(Key::Key(k)) => k.clone(),
    }
}

pub fn actions_text(actions: &[Action]) -> String {
    actions.iter().map(word).collect::<Vec<_>>().join("\n")
}

fn style_word(style: &ButtonStyle) -> &'static str {
    match style {
        ButtonStyle::Raised { .. } => "Raised",
        ButtonStyle::Flat { .. } => "Flat",
        ButtonStyle::ImageButton { .. } => "Picture",
        ButtonStyle::Hotspot => "Hotspot",
    }
}

/// The value of field `key`, or none if the item hasn't that field.
pub fn get(item: &Item, key: &str) -> Option<String> {
    let geometry = || bounds(item);
    let v = match key {
        "x" => geometry()?.0.to_string(),
        "y" => geometry()?.1.to_string(),
        "w" => geometry()?.2.to_string(),
        "h" => geometry()?.3.to_string(),
        "id" => match item {
            Item::If { .. } | Item::Include(_) | Item::Generated { .. } => return None,
            _ => item.id().unwrap_or_default().to_string(),
        },
        "note" => {
            let mut copy = item.clone();
            note_mut(&mut copy)?.clone().unwrap_or_default()
        }
        "pen" => pen_of(item)?.map(|p| p.color.clone()).unwrap_or_default(),
        "pen_width" => pen_of(item)??.width.to_string(),
        "pen_style" => word(&pen_of(item)??.style),
        "fill" => {
            let mut copy = item.clone();
            fill_text(fill_mut(&mut copy)?)
        }
        _ => match (item, key) {
            (Item::Text { text, .. }, "text") => text.clone(),
            (Item::Text { color, .. } | Item::Dots { color, .. }, "color") => color.clone(),
            (Item::Text { font, .. }, "face") => font.face.clone(),
            (Item::Text { font, .. }, "size") => font.size.1.to_string(),
            (Item::Text { font, .. }, "bold" | "italic" | "underline" | "strike") => {
                let want = match key {
                    "bold" => FontStyle::Bold,
                    "italic" => FontStyle::Italic,
                    "underline" => FontStyle::Underline,
                    _ => FontStyle::Strike,
                };
                yes(font.style.contains(&want))
            }
            (Item::Text { align, .. }, "align") => word(align),
            (Item::Text { wrap, .. }, "wrap") => yes(*wrap),
            (Item::Text { relief, .. }, "relief") => word(relief),
            (Item::Text { angle, .. }, "angle") => angle.to_string(),
            (Item::Image { src, .. }, "src") => src.clone(),
            (Item::Image { fit, .. }, "fit") => word(fit),
            (Item::Image { animate, .. }, "animate") => word(animate),
            (Item::Image { radius, .. }, "radius") => radius.to_string(),
            (Item::RoundRect { radius, .. }, "radius") => radius.0.to_string(),
            (Item::Image { opacity, .. }, "opacity") => opacity.unwrap_or(1.0).to_string(),
            (Item::Image { alt, .. }, "alt") => alt.clone().unwrap_or_default(),
            (Item::Image { alt, .. }, "decoration") => yes(alt.as_deref() == Some("")),
            (Item::Card { card, .. }, "card") => card.clone(),
            (Item::Polygon { winding, .. } | Item::Bezier { winding, .. }, "winding") => yes(*winding),
            (Item::Button { style, .. }, "style") => style_word(style).into(),
            (Item::Button { style, .. }, "caption") => caption_of(style)?.clone(),
            (
                Item::Button {
                    style:
                        ButtonStyle::ImageButton {
                            normal,
                            hover,
                            pressed,
                        },
                    ..
                },
                "normal" | "hover" | "pressed",
            ) => match key {
                "normal" => normal.clone(),
                "hover" => hover.clone().unwrap_or_default(),
                _ => pressed.clone().unwrap_or_default(),
            },
            (Item::Button { tip, .. }, "tip") => tip.clone(),
            (Item::Button { label, .. } | Item::Field { label, .. }, "label") => label.clone(),
            (Item::Button { key: k, .. }, "key") => key_text(k),
            (Item::Button { tab, .. } | Item::Field { tab, .. }, "tab") => tab.unwrap_or(0).to_string(),
            (Item::Button { icon, .. }, "icon") => icon.as_ref().map(|i| i.src.clone()).unwrap_or_default(),
            (Item::Button { icon: Some(i), .. }, "icon_size") => i.size.to_string(),
            (Item::Button { icon: Some(i), .. }, "icon_place") => word(&i.place),
            (Item::Button { on_hover, .. }, "on_hover") => on_hover.as_ref().map(word).unwrap_or_default(),
            (Item::Button { on_press, .. }, "on_press") => on_press.as_ref().map(word).unwrap_or_default(),
            (Item::Button { actions, .. }, "actions") => actions_text(actions),
            (Item::Field { kind, .. }, "field_kind") => word(kind),
            (Item::Field { required, .. }, "required") => yes(*required),
            (Item::Field { pattern, .. }, "pattern") => pattern.clone().unwrap_or_default(),
            (Item::Field { hint, .. }, "hint") => hint.clone(),
            (Item::Field { value, .. }, "value") => value.clone(),
            (Item::If { when, .. }, "when") => when.clone(),
            (Item::Include(name), "screen") => name.clone(),
            (Item::Generated { plugin, .. }, "plugin") => plugin.clone(),
            (Item::Generated { args, .. }, "args") => args.clone(),
            (Item::AddOn { name, .. }, "plugin") => name.clone(),
            (Item::AddOn { args, .. }, "args") => args.clone(),
            (Item::Video { file, .. }, "video") => file.clone(),
            (Item::Video { poster, .. }, "poster") => poster.clone().unwrap_or_default(),
            (Item::Video { fit, .. }, "fit") => word(fit),
            (Item::Video { autoplay, .. }, "autoplay") => yes(*autoplay),
            (Item::Video { repeat, .. }, "repeat") => yes(*repeat),
            (Item::Video { muted, .. }, "muted") => yes(*muted),
            (Item::Video { no_controls, .. }, "controls") => yes(!*no_controls),
            (Item::Video { alt, .. }, "alt") => alt.clone().unwrap_or_default(),
            (Item::Sound { src, .. }, "sound") => src.clone(),
            (Item::Sound { repeat, .. }, "repeat") => yes(*repeat),
            _ => return None,
        },
    };
    Some(v)
}

/// The conditions the Show only when… dialog gives as examples.
pub const CONDITION_EXAMPLES: [&str; 3] = ["user.approved", "user.new.messages > 0", "admin"];

/// Checks a condition against the names every board has.
pub fn check_condition(s: &str) -> Result<(), String> {
    thea_expr::Expression::condition(s, &thea_expr::Builtin)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Reads what a button does, one action a line.
pub fn parse_actions(s: &str) -> Result<Vec<Action>, String> {
    s.lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(n, l)| {
            ron_value::<Action>(l).map_err(|e| match needs_parts(l.trim()) {
                Some(hint) => format!("line {}: {hint}", n + 1),
                None => format!("line {}: {e}", n + 1),
            })
        })
        .collect()
}

/// For a step written bare that takes parts (`OpenForums`), what it
/// needs, with an example.
fn needs_parts(line: &str) -> Option<String> {
    let example = match line {
        "OpenForums" => r#"OpenForums(forum: "main", title: "Forums")"#,
        "OpenLibraries" => r#"OpenLibraries(forum: "main", title: "Files")"#,
        "Document" => r#"Document(name: "rules", title: "House rules")"#,
        "Goto" => r#"Goto("games")"#,
        "Chat" => r#"Chat("lobby")"#,
        "Upload" => r#"Upload("uploads")"#,
        "WriteMail" => r#"WriteMail("{bbs.admin}")"#,
        "Message" => r#"Message("Hello")"#,
        "SetFlag" | "ClearFlag" | "ToggleFlag" => {
            return Some(format!(
                r#"{line} needs the flag's name in brackets, such as {line}("vip"). Add a step… asks for it."#
            ));
        }
        "Plugin" => r#"Plugin(name: "trivia")"#,
        "PlaySound" => r#"PlaySound("snd/bell.ogg")"#,
        _ => return None,
    };
    Some(format!(
        "{line} needs its parts in brackets, such as {example}. Add a step… asks for each."
    ))
}

/// Sets field `key` to `value` (as [`get`] gives it).
pub fn set(item: &mut Item, key: &str, value: &str) -> Result<(), String> {
    if get(item, key).is_none() {
        return Err(format!("a {} has no {key}", item.kind()));
    }
    match key {
        "x" | "y" | "w" | "h" => {
            let b = bounds(item).ok_or("it has no place")?;
            let n = int(value, -20000, 20000)? as i32;
            let to = match key {
                "x" => (n, b.1, b.2, b.3),
                "y" => (b.0, n, b.2, b.3),
                "w" => (b.0, b.1, n.max(1), b.3),
                _ => (b.0, b.1, b.2, n.max(1)),
            };
            if (key == "w" && b.2 == 0) || (key == "h" && b.3 == 0) {
                return Err("a straight line has no size that way".into());
            }
            fit_item(item, b, to);
            return Ok(());
        }
        "id" => {
            let v = value.trim();
            if matches!(item, Item::Field { .. }) && v.is_empty() {
                return Err("a field needs a name: its answer is sent under it".into());
            }
            if v.chars()
                .any(|c| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
            {
                return Err("letters, digits, _ and -".into());
            }
            crate::make::set_id(item, v.to_string());
            return Ok(());
        }
        "note" => {
            if let Some(n) = note_mut(item) {
                *n = opt(value);
            }
            return Ok(());
        }
        "pen" | "pen_width" | "pen_style" => {
            let Some(slot) = pen_slot(item) else { return Ok(()) };
            let pen = match slot {
                PenSlot::Must(pen) => pen,
                PenSlot::May(pen) => {
                    if key == "pen" && value.trim().is_empty() {
                        *pen = None;
                        return Ok(());
                    }
                    pen.get_or_insert_with(|| Pen {
                        color: "#ffffff".into(),
                        width: 1,
                        style: PenStyle::Solid,
                    })
                }
            };
            match key {
                "pen" => pen.color = color(value)?,
                "pen_width" => pen.width = int(value, 1, 200)? as u32,
                _ => pen.style = ron_value(value)?,
            }
            return Ok(());
        }
        "fill" => {
            let v = value.trim();
            let new = if v.is_empty() || v == "None" {
                Fill::None
            } else if v.contains('(') {
                ron_value::<Fill>(v)?
            } else {
                Fill::Solid(color(v)?)
            };
            if let Some(f) = fill_mut(item) {
                *f = new;
            }
            return Ok(());
        }
        _ => {}
    }
    match (item, key) {
        (Item::Text { text, .. }, "text") => *text = value.to_string(),
        (Item::Text { color: c, .. } | Item::Dots { color: c, .. }, "color") => *c = color(value)?,
        (Item::Text { font, .. }, "face") => {
            let v = value.trim();
            if v.is_empty() {
                return Err("name a typeface".into());
            }
            font.face = v.to_string();
        }
        (Item::Text { font, .. }, "size") => font.size = (0, int(value, 4, 2000)? as u32),
        (Item::Text { font, .. }, "bold" | "italic" | "underline" | "strike") => {
            let want = match key {
                "bold" => FontStyle::Bold,
                "italic" => FontStyle::Italic,
                "underline" => FontStyle::Underline,
                _ => FontStyle::Strike,
            };
            font.style.retain(|s| *s != want);
            if truth(value)? {
                font.style.push(want);
            }
        }
        (Item::Text { align, .. }, "align") => *align = ron_value::<Align>(value)?,
        (Item::Text { wrap, .. }, "wrap") => *wrap = truth(value)?,
        (Item::Text { relief, .. }, "relief") => *relief = ron_value::<Relief>(value)?,
        (Item::Text { angle, .. }, "angle") => {
            *angle = value.trim().parse::<f32>().map_err(|_| "a number of degrees")?
        }
        (Item::Image { src, .. }, "src") => *src = need(value, "a picture")?,
        (Item::Image { fit, .. }, "fit") => *fit = ron_value::<Fit>(value)?,
        (Item::Image { animate, .. }, "animate") => *animate = ron_value::<Animate>(value)?,
        (Item::Image { radius, .. }, "radius") => *radius = int(value, 0, 2000)? as u32,
        (Item::RoundRect { radius, .. }, "radius") => {
            let r = int(value, 0, 2000)? as i32;
            *radius = (r, r);
        }
        (Item::Image { opacity, .. }, "opacity") => {
            let o: f32 = value.trim().parse().map_err(|_| "from 0 to 1")?;
            if !(0.0..=1.0).contains(&o) {
                return Err("from 0 to 1".into());
            }
            *opacity = (o < 1.0).then_some(o);
        }
        (Item::Image { alt, .. }, "alt") => {
            // Emptied on a picture marked as decoration, it stays one.
            let decoration = alt.as_deref() == Some("");
            *alt = opt(value).or_else(|| decoration.then(String::new));
        }
        (Item::Image { alt, .. }, "decoration") => {
            if truth(value)? {
                *alt = Some(String::new());
            } else if alt.as_deref() == Some("") {
                *alt = None;
            }
        }
        (Item::Card { card, .. }, "card") => *card = need(value, "a card")?,
        (Item::Polygon { winding, .. } | Item::Bezier { winding, .. }, "winding") => *winding = truth(value)?,
        (Item::Button { style, .. }, "style") => {
            let caption = caption_of(style).cloned().unwrap_or_else(|| "Button".into());
            let picture = match style {
                ButtonStyle::ImageButton { normal, .. } => normal.clone(),
                _ => String::new(),
            };
            *style = match value {
                "Raised" => ButtonStyle::Raised { caption },
                "Flat" => ButtonStyle::Flat { caption },
                "Hotspot" => ButtonStyle::Hotspot,
                "Picture" => {
                    if picture.is_empty() {
                        return Err("choose its picture with Picture… first".into());
                    }
                    ButtonStyle::ImageButton {
                        normal: picture,
                        hover: None,
                        pressed: None,
                    }
                }
                _ => return Err("Raised, Flat, Picture or Hotspot".into()),
            };
        }
        (Item::Button { style, .. }, "caption") => match style {
            ButtonStyle::Raised { caption } | ButtonStyle::Flat { caption } => *caption = value.to_string(),
            _ => {}
        },
        (
            Item::Button {
                style:
                    ButtonStyle::ImageButton {
                        normal,
                        hover,
                        pressed,
                    },
                ..
            },
            "normal" | "hover" | "pressed",
        ) => match key {
            "normal" => *normal = need(value, "a picture")?,
            "hover" => *hover = opt(value),
            _ => *pressed = opt(value),
        },
        (Item::Button { tip, .. }, "tip") => *tip = value.to_string(),
        (Item::Button { label, .. } | Item::Field { label, .. }, "label") => *label = value.to_string(),
        (Item::Button { key: k, .. }, "key") => {
            *k = match value.trim() {
                "" => None,
                "any" | "Any" | "AnyKey" => Some(Key::AnyKey),
                other => Some(Key::Key(other.to_string())),
            }
        }
        (Item::Button { tab, .. } | Item::Field { tab, .. }, "tab") => {
            let n = int(value, 0, 9999)?;
            *tab = (n > 0).then_some(n as u32);
        }
        (Item::Button { icon, .. }, "icon") => match opt(value) {
            None => *icon = None,
            Some(src) => match icon {
                Some(i) => i.src = src,
                None => {
                    *icon = Some(Icon {
                        src,
                        size: 32,
                        place: IconPlace::Left,
                    })
                }
            },
        },
        (Item::Button { icon: Some(i), .. }, "icon_size") => {
            i.size = int(value, Icon::MIN_SIZE.into(), Icon::MAX_SIZE.into())? as u32
        }
        (Item::Button { icon: Some(i), .. }, "icon_place") => i.place = ron_value(value)?,
        (Item::Button { on_hover, .. }, "on_hover") => {
            *on_hover = match opt(value) {
                None => None,
                Some(v) => Some(ron_value(&v)?),
            }
        }
        (Item::Button { on_press, .. }, "on_press") => {
            *on_press = match opt(value) {
                None => None,
                Some(v) => Some(ron_value(&v)?),
            }
        }
        (Item::Button { actions, .. }, "actions") => *actions = parse_actions(value)?,
        (Item::Field { kind, .. }, "field_kind") => *kind = ron_value(value)?,
        (Item::Field { required, .. }, "required") => *required = truth(value)?,
        (Item::Field { pattern, .. }, "pattern") => {
            if let Some(p) = opt(value) {
                regex_lite_check(&p)?;
            }
            *pattern = opt(value);
        }
        (Item::Field { hint, .. }, "hint") => *hint = value.to_string(),
        (Item::Field { value: v, .. }, "value") => *v = value.to_string(),
        (Item::If { when, .. }, "when") => {
            check_condition(value)?;
            *when = value.trim().to_string();
        }
        (Item::Include(name), "screen") => *name = need(value, "a screen")?,
        (Item::Generated { plugin, .. }, "plugin") => *plugin = need(value, "an add-on")?,
        (Item::Generated { args, .. }, "args") => *args = value.to_string(),
        (Item::AddOn { name, .. }, "plugin") => *name = need(value, "an add-on")?,
        (Item::AddOn { args, .. }, "args") => *args = value.to_string(),
        (Item::Video { file, .. }, "video") => {
            let v = need(value, "a video, as library/file name")?;
            if thea_screen::resolve::video_file(&v).is_none() {
                return Err(
                    "the library's short name, a slash, then the file's name: skies/clouds.mp4".into(),
                );
            }
            *file = v;
        }
        (Item::Video { poster, .. }, "poster") => *poster = opt(value),
        (Item::Video { fit, .. }, "fit") => *fit = ron_value::<Fit>(value)?,
        (Item::Video { autoplay, .. }, "autoplay") => *autoplay = truth(value)?,
        (Item::Video { repeat, .. }, "repeat") => *repeat = truth(value)?,
        (Item::Video { muted, .. }, "muted") => *muted = truth(value)?,
        (Item::Video { no_controls, .. }, "controls") => *no_controls = !truth(value)?,
        (Item::Video { alt, .. }, "alt") => *alt = opt(value),
        (Item::Sound { src, .. }, "sound") => *src = need(value, "a sound")?,
        (Item::Sound { repeat, .. }, "repeat") => *repeat = truth(value)?,
        _ => return Err(format!("{key} can't be changed here")),
    }
    Ok(())
}

fn need(value: &str, what: &str) -> Result<String, String> {
    opt(value).ok_or_else(|| format!("choose {what}"))
}

/// The pattern must at least be balanced; the board checks it fully.
fn regex_lite_check(p: &str) -> Result<(), String> {
    let mut depth = 0i32;
    let mut escaped = false;
    for c in p.chars() {
        match (escaped, c) {
            (true, _) => escaped = false,
            (false, '\\') => escaped = true,
            (false, '(') => depth += 1,
            (false, ')') => {
                depth -= 1;
                if depth < 0 {
                    return Err("a ) with no ( before it".into());
                }
            }
            _ => {}
        }
    }
    if depth != 0 {
        return Err("a ( that isn't closed".into());
    }
    Ok(())
}

/// The whole item as screen-format text.
pub fn as_text(item: &Item) -> String {
    ron::ser::to_string_pretty(item, ron::ser::PrettyConfig::default().indentor("  ".to_string()))
        .unwrap_or_default()
}

/// Reads an item from screen-format text, saying what's wrong if it can't.
pub fn from_text(text: &str) -> Result<Item, String> {
    // The item gets lines of its own, so RON's line numbers are the box's.
    let source = format!("(format: 1, background: Solid(\"#000000\"), items: [\n{text}\n])");
    let screen = thea_screen::package::parse(std::path::Path::new("item"), &source)
        .map_err(|e| where_said(&e.to_string()))?;
    let mut items = screen.items;
    match items.len() {
        1 => Ok(items.remove(0)),
        0 => Err("there's no item here".into()),
        _ => Err("only one item here, please".into()),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn whole_item_errors_say_the_line() {
        let e = from_text(
            "Button(\n  rect: (0, 0, 10, 10),\n  style: Raisedzz(caption: \"x\"),\n  actions: [],\n)",
        )
        .unwrap_err();
        assert!(e.starts_with("line 3, column "), "{e}");
        assert!(e.contains("\"Raisedzz\" isn't one of"), "{e}");
        assert!(
            from_text(
                "Button(\n  rect: (0, 0, 10, 10),\n  style: Raised(caption: \"x\"),\n  actions: [],\n)"
            )
            .is_ok()
        );
    }

    fn item(s: &str) -> Item {
        from_text(s).unwrap()
    }

    #[test]
    fn every_field_an_item_shows_can_be_set_back() {
        let all = [
            r##"Text(rect: (1,2,300,40), text: "Hi", font: (face: "sans", size: (0, 30)), color: "#ffffff")"##,
            r##"Rect(rect: (0,0,10,10), pen: (color: "#ff0000"), fill: Solid("#00ff00"))"##,
            r##"RoundRect(rect: (0,0,10,10), radius: (4, 4))"##,
            r##"Line(points: [(0,0), (10,10)], pen: (color: "#ffffff"))"##,
            r##"Image(rect: (0,0,10,10), src: "img/a.png", alt: "")"##,
            r##"Button(rect: (0,0,10,10), style: Raised(caption: "Go"), key: Key("F1"), tab: 3, icon: (src: "img/i.png"), on_hover: Glow, actions: [Goto("files"), Message("Hi")])"##,
            r##"Button(rect: (0,0,10,10), style: ImageButton(normal: "img/n.png"), actions: [])"##,
            r##"Field(id: "name", rect: (0,0,10,10), kind: Text(max: 40), pattern: "[a-z]+")"##,
            r##"If(when: "user.approved", then: [])"##,
            r##"Sound(src: "snd/a.ogg", repeat: true)"##,
            r##"Video(rect: (0,0,640,360), file: "skies/clouds.mp4", poster: "img/p.png", fit: Cover, autoplay: true, repeat: true, muted: true, no_controls: true, alt: "Clouds")"##,
            r##"Video(rect: (0,0,640,360), file: "skies/clouds.mp4")"##,
            r##"Include("parts/footer")"##,
        ];
        for text in all {
            let it = item(text);
            for k in keys(&it) {
                let v = get(&it, k).unwrap();
                let mut copy = it.clone();
                set(&mut copy, k, &v).unwrap_or_else(|e| panic!("{text}: {k} = {v:?}: {e}"));
                assert_eq!(copy, it, "{text}: {k} = {v:?} changed it");
            }
        }
    }

    #[test]
    fn fields_change_what_they_say() {
        let mut t = item(
            r##"Text(rect: (1,2,300,40), text: "Hi", font: (face: "sans", size: (0, 30)), color: "#ffffff")"##,
        );
        set(&mut t, "x", "100").unwrap();
        set(&mut t, "w", "500").unwrap();
        set(&mut t, "bold", "true").unwrap();
        set(&mut t, "align", "Center").unwrap();
        assert_eq!(bounds(&t), Some((100, 2, 500, 40)));
        assert_eq!(get(&t, "bold").as_deref(), Some("true"));
        assert_eq!(get(&t, "align").as_deref(), Some("Center"));
        assert!(set(&mut t, "color", "not a color").is_err());
        assert!(set(&mut t, "src", "x").is_err(), "a text has no picture");

        let mut r = item(r##"Rect(rect: (0,0,10,10), pen: (color: "#ff0000"))"##);
        set(&mut r, "pen", "").unwrap();
        assert_eq!(get(&r, "pen").as_deref(), Some(""));
        assert_eq!(get(&r, "pen_width"), None, "no outline, no width");
        set(&mut r, "fill", r##"Hatch(Cross, "#ffffff", None)"##).unwrap();
        assert!(get(&r, "fill").unwrap().starts_with("Hatch"));

        let mut b = item(r##"Button(rect: (0,0,10,10), style: Raised(caption: "Go"), actions: [])"##);
        set(&mut b, "actions", "Goto(\"files\")\n\nBack").unwrap();
        assert_eq!(get(&b, "actions").unwrap().lines().count(), 2);
        let e = set(&mut b, "actions", "Goto(\"a\")\nNope(").unwrap_err();
        assert!(e.starts_with("line 2"), "{e}");
        set(&mut b, "style", "Flat").unwrap();
        assert_eq!(get(&b, "caption").as_deref(), Some("Go"));
        assert!(set(&mut b, "style", "Picture").is_err());

        let mut g = item(r##"If(when: "user.approved", then: [])"##);
        assert!(set(&mut g, "when", "user.approved and").is_err());
        assert!(set(&mut g, "when", "user.visits").is_err(), "not true or false");
        set(&mut g, "when", "user.visits > 3").unwrap();

        let mut f = item(r##"Field(id: "name", rect: (0,0,10,10), kind: Password)"##);
        assert!(set(&mut f, "id", "").is_err());
        assert!(set(&mut f, "pattern", "(a").is_err());
        set(&mut f, "field_kind", "Number(min: 0, max: 9)").unwrap();
    }

    #[test]
    fn several_items_share_what_they_all_have() {
        let a = item(r##"Rect(rect: (0,0,10,10), fill: Solid("#ffffff"))"##);
        let b = item(r##"Ellipse(rect: (5,0,10,10), fill: Solid("#ffffff"))"##);
        let t = item(
            r##"Text(rect: (0,0,10,10), text: "x", font: (face: "sans", size: (0, 30)), color: "#ffffff")"##,
        );
        let both = shared(&[&a, &b]);
        let find = |k: &str| both.iter().find(|(p, _)| p.key == k).map(|(_, v)| v.clone());
        assert_eq!(find("fill"), Some(Some("#ffffff".into())));
        assert_eq!(find("x"), Some(None), "different, so no one value");
        assert!(shared(&[&a, &t]).iter().all(|(p, _)| p.key != "fill"));
    }

    #[test]
    fn whole_items_read_back_from_text() {
        let b = item(r##"Button(rect: (0,0,10,10), style: Raised(caption: "Go"), actions: [Back])"##);
        assert_eq!(from_text(&as_text(&b)).unwrap(), b);
        assert!(from_text("Button(").is_err());
    }

    #[test]
    fn the_condition_examples_can_be_read() {
        for c in CONDITION_EXAMPLES {
            assert_eq!(check_condition(c), Ok(()), "{c}");
        }
    }

    #[test]
    fn a_bare_step_that_needs_parts_says_which() {
        let e = parse_actions("Back\nOpenForums").unwrap_err();
        assert!(e.starts_with("line 2: OpenForums needs its parts"), "{e}");
        assert!(e.contains(r#"title: "Forums""#), "{e}");
        assert!(parse_actions(r#"OpenForums(forum: "main", title: "Forums")"#).is_ok());
    }

    #[test]
    fn wipes_are_named_alike() {
        assert_eq!(choice_words("transition", "Scroll(Up)"), "Scroll, up");
        assert_eq!(choice_words("transition", "Uncover(N)"), "Uncover, up");
    }
}
