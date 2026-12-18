//! Making things (plan-m10.md 10.4): the toolbox's tools and the items
//! they make, files added to the screen's package, text changed in place,
//! and condition groups made from a selection.

use crate::tree::{self, ItemPath, List, Step};
use std::collections::BTreeMap;
use std::path::Path;
use thea_screen::types::{ButtonStyle, Item, Rect, Screen};

/// One tool in the toolbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tool {
    Text,
    Picture,
    Video,
    AddOnBox,
    Card,
    Raised,
    Flat,
    PictureButton,
    Hotspot,
    TextField,
    Password,
    Number,
    Check,
    Choice,
    MultiLine,
    Line,
    Rectangle,
    Rounded,
    Ellipse,
    Arc,
    Pie,
    Chord,
    Polygon,
    Curve,
    Dots,
    Sound,
    Include,
    Condition,
    /// A snap box (10.5): not an item, the builder's own.
    SnapBox,
}

/// How a tool is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// Drag out a box on the canvas (or click for its usual size).
    Draw,
    /// Has no place on the canvas: the button does it at once.
    Now,
}

impl Tool {
    /// The toolbox, in its groups.
    pub const GROUPS: [(&'static str, &'static [Tool]); 5] = [
        (
            "Basics",
            &[Tool::Text, Tool::Picture, Tool::Video, Tool::AddOnBox, Tool::Card],
        ),
        (
            "Buttons",
            &[Tool::Raised, Tool::Flat, Tool::PictureButton, Tool::Hotspot],
        ),
        (
            "Fields",
            &[
                Tool::TextField,
                Tool::Password,
                Tool::Number,
                Tool::Check,
                Tool::Choice,
                Tool::MultiLine,
            ],
        ),
        (
            "Shapes",
            &[
                Tool::Line,
                Tool::Rectangle,
                Tool::Rounded,
                Tool::Ellipse,
                Tool::Arc,
                Tool::Pie,
                Tool::Chord,
                Tool::Polygon,
                Tool::Curve,
                Tool::Dots,
            ],
        ),
        ("More", &[Tool::Sound, Tool::Include, Tool::Condition]),
    ];

    /// Every tool.
    pub fn all() -> impl Iterator<Item = Tool> {
        Tool::GROUPS
            .iter()
            .flat_map(|(_, t)| t.iter().copied())
            .chain(std::iter::once(Tool::SnapBox))
    }

    /// Its name, shown over its toolbox button and read by screen readers.
    pub fn name(self) -> &'static str {
        match self {
            Tool::Text => "Text",
            Tool::Picture => "Picture",
            Tool::Video => "Video",
            Tool::AddOnBox => "Add-on box",
            Tool::Card => "Playing card",
            Tool::Raised => "Raised button",
            Tool::Flat => "Flat button",
            Tool::PictureButton => "Picture button",
            Tool::Hotspot => "Hotspot",
            Tool::TextField => "One-line box",
            Tool::Password => "Password box",
            Tool::Number => "Number box",
            Tool::Check => "Check box",
            Tool::Choice => "Choice list",
            Tool::MultiLine => "Box for several lines",
            Tool::Line => "Line",
            Tool::Rectangle => "Rectangle",
            Tool::Rounded => "Rounded rectangle",
            Tool::Ellipse => "Ellipse",
            Tool::Arc => "Arc",
            Tool::Pie => "Pie",
            Tool::Chord => "Chord",
            Tool::Polygon => "Polygon",
            Tool::Curve => "Curve",
            Tool::Dots => "Dots",
            Tool::Sound => "Sound",
            Tool::Include => "Include a screen",
            Tool::Condition => "Condition",
            Tool::SnapBox => "Snap box",
        }
    }

    /// What it makes, in a sentence ("Add a raised button").
    pub fn noun(self) -> &'static str {
        match self {
            Tool::Text => "text",
            Tool::Picture => "a picture",
            Tool::Video => "a video",
            Tool::AddOnBox => "an add-on box",
            Tool::Card => "a card",
            Tool::Raised => "a raised button",
            Tool::Flat => "a flat button",
            Tool::PictureButton => "a picture button",
            Tool::Hotspot => "a hotspot",
            Tool::TextField => "a one-line box",
            Tool::Password => "a password box",
            Tool::Number => "a number box",
            Tool::Check => "a check box",
            Tool::Choice => "a choice list",
            Tool::MultiLine => "a box for several lines",
            Tool::Line => "a line",
            Tool::Rectangle => "a rectangle",
            Tool::Rounded => "a rounded rectangle",
            Tool::Ellipse => "an ellipse",
            Tool::Arc => "an arc",
            Tool::Pie => "a pie slice",
            Tool::Chord => "a chord",
            Tool::Polygon => "a polygon",
            Tool::Curve => "a curve",
            Tool::Dots => "dots",
            Tool::Sound => "a sound",
            Tool::Include => "an include",
            Tool::Condition => "a condition",
            Tool::SnapBox => "a snap box",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            Tool::Text => "Words on the screen; double-click one to change them",
            Tool::Picture => "A picture from a file, added to the screen",
            Tool::Video => {
                "A video from one of the board's libraries, played in a box; its poster shows until it plays"
            }
            Tool::AddOnBox => {
                "An add-on's window, live, in a box on the screen: a game members play right here"
            }
            Tool::Card => "A playing card",
            Tool::Raised => "A button with a caption, raised like a key",
            Tool::Flat => "A flat button with a caption",
            Tool::PictureButton => "A button that is a picture",
            Tool::Hotspot => "An invisible button over part of the screen",
            Tool::TextField => "A box members type one line into",
            Tool::Password => "A box for a password, never shown",
            Tool::Number => "A box for a number",
            Tool::Check => "A box to tick",
            Tool::Choice => "A list to pick one from",
            Tool::MultiLine => "A box for several lines",
            Tool::Line => "A straight line",
            Tool::Rectangle => "A rectangle",
            Tool::Rounded => "A rectangle with rounded corners",
            Tool::Ellipse => "An ellipse or a circle",
            Tool::Arc => "Part of an ellipse's edge",
            Tool::Pie => "A slice of an ellipse",
            Tool::Chord => "An ellipse cut by a straight line",
            Tool::Polygon => "A shape with straight sides",
            Tool::Curve => "A smooth curve",
            Tool::Dots => "Single dots",
            Tool::Sound => "A sound played when the screen opens",
            Tool::Include => "Another screen's items, such as a footer, drawn here",
            Tool::Condition => "Show the selected items only when something is true",
            Tool::SnapBox => {
                "A box buttons, pictures and text snap into when dropped in it; members never see it"
            }
        }
    }

    pub fn how(self) -> How {
        match self {
            Tool::Sound | Tool::Include | Tool::Condition => How::Now,
            _ => How::Draw,
        }
    }

    /// Whether it needs a picture file before it can be made.
    pub fn wants_picture(self) -> bool {
        matches!(self, Tool::Picture | Tool::PictureButton)
    }

    /// Its size when clicked rather than dragged out.
    pub fn usual_size(self) -> (i32, i32) {
        match self {
            Tool::Text => (400, 60),
            Tool::Picture => (400, 300),
            Tool::Video => (640, 360),
            Tool::AddOnBox => (720, 480),
            Tool::Card => (140, 190),
            Tool::Raised | Tool::Flat | Tool::PictureButton => (300, 80),
            Tool::Hotspot => (300, 200),
            Tool::TextField | Tool::Password | Tool::Number | Tool::Choice => (400, 50),
            Tool::Check => (50, 50),
            Tool::MultiLine => (600, 200),
            _ => (300, 200),
        }
    }

    /// The tool for a name from [`Tool::key`].
    pub fn from_key(key: &str) -> Option<Tool> {
        Tool::all().find(|t| t.key() == key)
    }

    /// A short name with no spaces, for drag and drop.
    pub fn key(self) -> String {
        format!("{self:?}")
    }
}

/// Every `id` on the screen, inside groups too.
fn ids(list: &[Item], out: &mut Vec<String>) {
    for it in list {
        if let Some(id) = it.id() {
            out.push(id.to_string());
        }
        if let Item::If { then, otherwise, .. } = it {
            ids(then, out);
            ids(otherwise, out);
        }
    }
}

/// `stem1`, `stem2`… : the first not yet an id on the screen.
pub fn fresh_id(screen: &Screen, stem: &str) -> String {
    let mut all = Vec::new();
    ids(&screen.items, &mut all);
    (1..)
        .map(|n| format!("{stem}{n}"))
        .find(|c| !all.contains(c))
        .unwrap_or_else(|| stem.to_string())
}

pub use thea_screen::check::is_sound;

/// The item `tool` makes in `rect` (made the right way round first).
/// Pictures get their `src` from [`set_picture`]; `Sound`, `Include` and
/// `Condition` are made by their own functions.
pub fn make(tool: Tool, rect: Rect, screen: &Screen) -> Option<Item> {
    let (x, y, w, h) = crate::geom::normal(rect);
    let (w, h) = (w.max(4), h.max(4));
    let (x2, y2, cx, cy) = (x + w, y + h, x + w / 2, y + h / 2);
    let r = (w.min(h) / 6).max(2);
    let size = (h * 3 / 4).clamp(8, 400);
    let pen = r#"pen: (color: "white", width: 3)"#;
    let shape = r##"pen: (color: "white", width: 2), fill: Solid("#3050a0")"##;
    let field = |kind: &str| {
        format!(
            r#"Field(id: "{}", rect: ({x}, {y}, {w}, {h}), kind: {kind})"#,
            fresh_id(screen, "field")
        )
    };
    let at = format!("rect: ({x}, {y}, {w}, {h})");
    let text = match tool {
        Tool::Text => {
            format!(r#"Text({at}, text: "Text", font: (face: "sans", size: (0, {size})), color: "white")"#)
        }
        Tool::Picture => format!(r#"Image({at}, src: "img/new.png", fit: Contain)"#),
        Tool::Video => format!(r#"Video({at}, file: "library/video.mp4", fit: Contain)"#),
        Tool::AddOnBox => format!(r#"AddOn({at}, name: "addon")"#),
        Tool::Card => format!(r#"Card({at}, card: "AS")"#),
        Tool::Raised => format!(r#"Button({at}, style: Raised(caption: "Button"), actions: [])"#),
        Tool::Flat => format!(r#"Button({at}, style: Flat(caption: "Button"), actions: [])"#),
        Tool::PictureButton => {
            format!(r#"Button({at}, style: ImageButton(normal: "img/new.png"), actions: [])"#)
        }
        Tool::Hotspot => format!("Button({at}, style: Hotspot, actions: [])"),
        Tool::TextField => field("Text(max: 40)"),
        Tool::Password => field("Password"),
        Tool::Number => field("Number(min: 0, max: 100)"),
        Tool::Check => field("Check"),
        Tool::Choice => field(r#"Choice(["One", "Two", "Three"])"#),
        Tool::MultiLine => field("MultiLine(max: 2000)"),
        Tool::Line => format!("Line(points: [({x}, {y2}), ({x2}, {y})], {pen})"),
        Tool::Rectangle => format!("Rect({at}, {shape})"),
        Tool::Rounded => format!("RoundRect({at}, radius: ({r}, {r}), {shape})"),
        Tool::Ellipse => format!("Ellipse({at}, {shape})"),
        Tool::Arc => format!("Arc({at}, start: ({x2}, {cy}), end: ({x}, {cy}), {pen})"),
        Tool::Pie => format!("Pie({at}, start: ({cx}, {y}), end: ({x2}, {cy}), {shape})"),
        Tool::Chord => format!("Chord({at}, start: ({cx}, {y}), end: ({x2}, {cy}), {shape})"),
        Tool::Polygon => format!("Polygon(points: [({cx}, {y}), ({x2}, {y2}), ({x}, {y2})], {shape})"),
        Tool::Curve => format!(
            "Bezier(points: [({x}, {y2}), ({}, {y}), ({}, {y2}), ({x2}, {y})], {pen})",
            x + w / 3,
            x + 2 * w / 3
        ),
        Tool::Dots => {
            let pts: Vec<String> = [y, cy, y2]
                .iter()
                .flat_map(|py| [x, cx, x2].map(|px| format!("({px}, {py})")))
                .collect();
            format!(r#"Dots(points: [{}], color: "white")"#, pts.join(", "))
        }
        Tool::Sound | Tool::Include | Tool::Condition | Tool::SnapBox => return None,
    };
    parse_item(&text)
}

/// One item from screen-format text, read the way a screen is.
pub fn parse_item(text: &str) -> Option<Item> {
    let source = format!(r##"(format: 1, background: Solid("#000000"), items: [{text}])"##);
    thea_screen::package::parse(Path::new("new"), &source)
        .ok()
        .and_then(|s| s.items.into_iter().next())
}

/// A sound played when the screen opens.
pub fn sound(src: &str) -> Item {
    Item::Sound {
        id: None,
        note: None,
        src: src.to_string(),
        repeat: false,
    }
}

/// Points a picture or picture button at `src`.
pub fn set_picture(item: &mut Item, src: &str) {
    match item {
        Item::Image { src: s, .. } => *s = src.to_string(),
        Item::Button {
            style: ButtonStyle::ImageButton { normal, .. },
            ..
        } => *normal = src.to_string(),
        _ => {}
    }
}

/// `want` made to fit inside `room`, its shape kept; never larger.
pub fn fit_inside(want: (u32, u32), room: (u32, u32)) -> (i32, i32) {
    let (w, h) = (f64::from(want.0.max(1)), f64::from(want.1.max(1)));
    let k = (f64::from(room.0) / w).min(f64::from(room.1) / h).min(1.0);
    ((w * k).round().max(1.0) as i32, (h * k).round().max(1.0) as i32)
}

/// A picture's width and height, if it is one the board can show.
pub fn picture_size(bytes: &[u8]) -> Option<(u32, u32)> {
    image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
}

/// What kind of file the screen can hold, by its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Picture,
    Sound,
    Font,
}

impl FileKind {
    pub fn of(name: &str) -> Option<FileKind> {
        let ext = Path::new(name)
            .extension()?
            .to_string_lossy()
            .to_ascii_lowercase();
        match ext.as_str() {
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" => Some(FileKind::Picture),
            "ogg" | "wav" | "mp3" | "flac" => Some(FileKind::Sound),
            "ttf" | "otf" => Some(FileKind::Font),
            _ => None,
        }
    }

    /// Its folder in the package.
    pub fn folder(self) -> &'static str {
        match self {
            FileKind::Picture => "img",
            FileKind::Sound => "snd",
            FileKind::Font => "fonts",
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            FileKind::Picture => "picture",
            FileKind::Sound => "sound",
            FileKind::Font => "font",
        }
    }
}

/// The name a file from the computer gets in the package: in its kind's
/// folder, lowercase, only letters, digits, `.`, `-` and `_`, and not a
/// name already there (`-2`, `-3`… added). None if it isn't a kind the
/// screen can hold.
pub fn file_name(from: &str, taken: &BTreeMap<String, Vec<u8>>) -> Option<String> {
    let kind = FileKind::of(from)?;
    let base = Path::new(from).file_name()?.to_string_lossy().to_lowercase();
    let mut clean = String::new();
    for c in base.chars() {
        let c = if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
            c
        } else {
            '-'
        };
        if !(c == '-' && clean.ends_with('-')) {
            clean.push(c);
        }
    }
    let clean = clean.trim_matches(['-', '.']).to_string();
    let (stem, ext) = clean.rsplit_once('.').unwrap_or((&clean, ""));
    let stem = stem.trim_matches(['-', '.', '_']);
    let stem = if stem.is_empty() { kind.word() } else { stem };
    (1..)
        .map(|n| {
            let tail = if n == 1 { String::new() } else { format!("-{n}") };
            format!("{}/{stem}{tail}.{ext}", kind.folder())
        })
        .find(|c| !taken.contains_key(c))
}

/// How many times the screen names the file `name`.
pub fn uses_of(screen: &Screen, name: &str) -> usize {
    let all = ron::to_string(screen).unwrap_or_default();
    all.matches(&format!("\"{name}\"")).count()
}

/// What is wrong with one item that the Items list can show at once: a
/// file it names that the screen hasn't (shared ones aside), or a fill
/// pattern that doesn't exist. Items in a group are looked at alone.
pub fn trouble(item: &Item, assets: &BTreeMap<String, Vec<u8>>) -> Option<String> {
    if matches!(item, Item::If { .. }) {
        return None;
    }
    let all = ron::to_string(item).ok()?;
    let quoted: Vec<&str> = all.split('"').skip(1).step_by(2).collect();
    for q in &quoted {
        let in_dir = thea_screen::package::ASSET_DIRS
            .iter()
            .any(|d| q.strip_prefix(d).is_some_and(|r| r.starts_with('/')));
        if in_dir && !assets.contains_key(*q) {
            return Some(format!("{q} isn't one of the screen's files"));
        }
    }
    for piece in all.split("Pattern(").skip(1) {
        let name = piece.split('"').nth(1).unwrap_or_default();
        if thea_screen::patterns::bits(&name.to_lowercase()).is_none() {
            return Some(format!("there is no pattern called \u{201c}{name}\u{201d}"));
        }
    }
    None
}

/// The screen with every use of the file `from` naming `to` instead.
pub fn rename_uses(screen: &Screen, from: &str, to: &str) -> Option<Screen> {
    let all = ron::to_string(screen).ok()?;
    let renamed = all.replace(&format!("\"{from}\""), &format!("\"{to}\""));
    ron::from_str(&renamed).ok()
}

/// The name a replacement keeps (#117 A20): the old one, unless the new
/// file is another kind (`img/harbor.jpg` replaced by a BMP becomes
/// `img/harbor.bmp`, or `img/harbor-2.bmp` if that is taken).
pub fn replacement_name(old: &str, new_file: &str, taken: &BTreeMap<String, Vec<u8>>) -> String {
    let ext = |n: &str| {
        let e = n
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default();
        if e == "jpeg" { "jpg".to_string() } else { e }
    };
    let (old_ext, new_ext) = (ext(old), ext(new_file));
    if new_ext.is_empty() || old_ext == new_ext {
        return old.to_string();
    }
    let stem = old.rsplit_once('.').map_or(old, |(s, _)| s);
    (1..)
        .map(|n| {
            let tail = if n == 1 { String::new() } else { format!("-{n}") };
            format!("{stem}{tail}.{new_ext}")
        })
        .find(|c| !taken.contains_key(c))
        .unwrap_or_else(|| old.to_string())
}

/// Gives the item the id `to` (fields always have one; others may).
pub fn set_id(item: &mut Item, to: String) {
    match item {
        Item::Line { id, .. }
        | Item::Rect { id, .. }
        | Item::RoundRect { id, .. }
        | Item::Ellipse { id, .. }
        | Item::Arc { id, .. }
        | Item::Pie { id, .. }
        | Item::Chord { id, .. }
        | Item::Polygon { id, .. }
        | Item::Bezier { id, .. }
        | Item::Dots { id, .. }
        | Item::Text { id, .. }
        | Item::Image { id, .. }
        | Item::Video { id, .. }
        | Item::AddOn { id, .. }
        | Item::Card { id, .. }
        | Item::Button { id, .. }
        | Item::Sound { id, .. } => *id = (!to.is_empty()).then_some(to),
        Item::Field { id, .. } => *id = to,
        Item::If { .. } | Item::Include(_) | Item::Generated { .. } => {}
    }
}

/// The words of a text item or a captioned button, to change in place.
pub fn words(item: &Item) -> Option<&str> {
    match item {
        Item::Text { text, .. } => Some(text),
        Item::Button {
            style: ButtonStyle::Raised { caption } | ButtonStyle::Flat { caption },
            ..
        } => Some(caption),
        _ => None,
    }
}

pub fn set_words(item: &mut Item, to: &str) {
    match item {
        Item::Text { text, .. } => *text = to.to_string(),
        Item::Button {
            style: ButtonStyle::Raised { caption } | ButtonStyle::Flat { caption },
            ..
        } => *caption = to.to_string(),
        _ => {}
    }
}

/// Puts the items at `paths` (all in one list) into a new condition group
/// `when`, where the first of them was; says where the group is. None if
/// they are not all in the same list.
pub fn group(screen: &mut Screen, paths: &[ItemPath], when: &str) -> Option<ItemPath> {
    let first = paths.first()?;
    let parent = first.parent();
    let list = first.last()?.list;
    if paths
        .iter()
        .any(|p| p.parent() != parent || p.last().map(|s| s.list) != Some(list))
    {
        return None;
    }
    let mut at: Vec<usize> = paths.iter().filter_map(|p| p.last()).map(|s| s.index).collect();
    at.sort_unstable();
    at.dedup();
    let items = tree::list_of_mut(screen, first)?;
    if at.iter().any(|i| *i >= items.len()) {
        return None;
    }
    let mut taken: Vec<Item> = at.iter().rev().map(|i| items.remove(*i)).collect();
    taken.reverse();
    let index = at[0];
    items.insert(
        index,
        Item::If {
            when: when.to_string(),
            then: taken,
            otherwise: Vec::new(),
        },
    );
    let step = Step { list, index };
    Some(match parent {
        Some(mut p) => {
            p.0.push(step);
            p
        }
        None => ItemPath(vec![step]),
    })
}

/// Where a new item goes: on top of everything, in the screen's own list.
pub fn on_top(screen: &Screen) -> ItemPath {
    ItemPath(vec![Step {
        list: List::Top,
        index: screen.items.len(),
    }])
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn a_replacement_of_another_kind_is_renamed_everywhere() {
        let mut taken = BTreeMap::new();
        taken.insert("img/harbor.jpg".to_string(), Vec::new());
        assert_eq!(
            replacement_name("img/harbor.jpg", "/tmp/new.JPEG", &taken),
            "img/harbor.jpg"
        );
        assert_eq!(
            replacement_name("img/harbor.jpg", "/tmp/new.bmp", &taken),
            "img/harbor.bmp"
        );
        taken.insert("img/harbor.bmp".to_string(), Vec::new());
        assert_eq!(
            replacement_name("img/harbor.jpg", "/tmp/new.bmp", &taken),
            "img/harbor-2.bmp"
        );
        let screen: Screen = thea_screen::package::parse(
            Path::new("t"),
            r##"(format: 1, background: Solid("#000000"), items: [Image(rect: (0, 0, 9, 9), src: "img/harbor.jpg")])"##,
        )
        .unwrap();
        let renamed = rename_uses(&screen, "img/harbor.jpg", "img/harbor.bmp").unwrap();
        assert_eq!(uses_of(&renamed, "img/harbor.bmp"), 1);
        assert_eq!(uses_of(&renamed, "img/harbor.jpg"), 0);
    }

    #[test]
    fn sounds_are_known_by_their_start_and_things_keep_on_the_canvas() {
        assert!(is_sound(b"OggS\0\x02") && is_sound(b"fLaC") && is_sound(b"ID3\x04"));
        assert!(is_sound(b"RIFF\0\0\0\0WAVEfmt "));
        assert!(!is_sound(b"this is junk") && !is_sound(b"RIFF\0\0\0\0AVI "));
        assert_eq!(crate::edit::keep_on(1900, 200, 1920), 1720);
        assert_eq!(crate::edit::keep_on(-5, 200, 1920), 0);
        assert_eq!(crate::edit::keep_on(100, 3000, 1920), 0);
    }

    fn blank() -> Screen {
        parse_screen(
            r##"(format: 1, background: Solid("#000000"), items: [Field(id: "field1", rect: (0,0,10,10), kind: Check)])"##,
        )
    }

    fn parse_screen(s: &str) -> Screen {
        thea_screen::package::parse(Path::new("t"), s).unwrap()
    }

    #[test]
    fn every_drawn_tool_makes_an_item_where_it_was_drawn() {
        let s = blank();
        for tool in Tool::all().filter(|t| t.how() == How::Draw && *t != Tool::SnapBox) {
            let item =
                make(tool, (100, 50, 300, 200), &s).unwrap_or_else(|| panic!("{tool:?} makes nothing"));
            let b = crate::geom::bounds(&item).unwrap();
            assert_eq!(b, (100, 50, 300, 200), "{tool:?}");
        }
        // Drawn from the bottom right, too.
        let item = make(Tool::Rectangle, (400, 250, -300, -200), &s).unwrap();
        assert_eq!(crate::geom::bounds(&item), Some((100, 50, 300, 200)));
    }

    #[test]
    fn fields_get_ids_nothing_else_has() {
        let s = blank();
        let Some(Item::Field { id, .. }) = make(Tool::TextField, (0, 0, 10, 10), &s) else {
            panic!("not a field")
        };
        assert_eq!(id, "field2");
    }

    #[test]
    fn files_get_safe_names_that_are_free() {
        let mut taken = BTreeMap::new();
        assert_eq!(
            file_name("/home/a/My Logo (1).PNG", &taken).as_deref(),
            Some("img/my-logo-1.png")
        );
        taken.insert("img/logo.png".to_string(), vec![]);
        assert_eq!(file_name("logo.png", &taken).as_deref(), Some("img/logo-2.png"));
        assert_eq!(file_name("tune.ogg", &taken).as_deref(), Some("snd/tune.ogg"));
        assert_eq!(file_name("notes.txt", &taken), None);
    }

    #[test]
    fn uses_are_counted_wherever_the_screen_names_a_file() {
        let s = parse_screen(
            r##"(format: 1, background: Image(src: "img/bg.png"), items: [
                Image(rect: (0,0,10,10), src: "img/bg.png"),
                Image(rect: (0,0,10,10), src: "img/other.png"),
            ])"##,
        );
        assert_eq!(uses_of(&s, "img/bg.png"), 2);
        assert_eq!(uses_of(&s, "img/none.png"), 0);
    }

    #[test]
    fn grouping_puts_the_selection_in_a_condition_where_it_was() {
        let mut s = parse_screen(
            r##"(format: 1, background: Solid("#000000"), items: [
                Rect(rect: (0,0,1,1)), Rect(rect: (1,1,1,1)), Rect(rect: (2,2,1,1)),
            ])"##,
        );
        let at = group(&mut s, &[ItemPath::top(2), ItemPath::top(1)], "user.approved").unwrap();
        assert_eq!(at, ItemPath::top(1));
        assert_eq!(s.items.len(), 2);
        let Item::If { when, then, .. } = &s.items[1] else {
            panic!("no group")
        };
        assert_eq!(when, "user.approved");
        assert_eq!(crate::geom::bounds(&then[0]), Some((1, 1, 1, 1)));
        assert_eq!(crate::geom::bounds(&then[1]), Some((2, 2, 1, 1)));
    }

    #[test]
    fn words_change_in_text_and_captions() {
        let s = blank();
        let mut b = make(Tool::Raised, (0, 0, 10, 10), &s).unwrap();
        assert_eq!(words(&b), Some("Button"));
        set_words(&mut b, "Go");
        assert_eq!(words(&b), Some("Go"));
        assert_eq!(words(&make(Tool::Hotspot, (0, 0, 10, 10), &s).unwrap()), None);
    }

    #[test]
    fn big_pictures_shrink_to_fit_and_small_ones_stay() {
        assert_eq!(fit_inside((4000, 2000), (1000, 1000)), (1000, 500));
        assert_eq!(fit_inside((100, 50), (1000, 1000)), (100, 50));
    }

    #[test]
    fn missing_files_and_patterns_are_seen() {
        let s = thea_screen::package::parse(
            Path::new("t"),
            r##"(format: 1, background: Solid("#000000"), items: [
                Image(rect: (0, 0, 9, 9), src: "img/photo.jpg"),
                Rect(rect: (0, 0, 9, 9), fill: Pattern("brix", "red", "white")),
                Rect(rect: (0, 0, 9, 9), fill: Pattern("bricks", "red", "white")),
                Image(rect: (0, 0, 9, 9), src: "shared:img/logo.png"),
            ])"##,
        )
        .unwrap();
        let mut assets = BTreeMap::new();
        assert!(trouble(&s.items[0], &assets).unwrap().contains("img/photo.jpg"));
        assets.insert("img/photo.jpg".to_string(), vec![1]);
        assert_eq!(trouble(&s.items[0], &assets), None);
        assert!(trouble(&s.items[1], &assets).unwrap().contains("brix"));
        assert_eq!(trouble(&s.items[2], &assets), None);
        assert_eq!(
            trouble(&s.items[3], &assets),
            None,
            "a shared file is the board's"
        );
    }
}
