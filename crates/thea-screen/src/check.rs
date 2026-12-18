//! Checks a loaded screen against the rules of docs/screen-format.md, so
//! mistakes show up when a screen is saved, not when a member meets them.

use crate::color::parse_color;
use crate::package::{ASSET_DIRS, Package};
use crate::types::*;
use std::collections::BTreeSet;
use std::fmt;

/// What the checker needs to know about the rest of the board.
pub trait Board {
    /// Whether a screen with this name exists.
    fn screen_exists(&self, name: &str) -> bool;
    /// Loads another screen, to follow `Include`s.
    fn load_screen(&self, name: &str) -> Option<Screen>;
    /// Whether a `shared:` asset exists.
    fn shared_asset_exists(&self, path: &str) -> bool;
    /// Whether the board has a `kind` called `name`; `None` when it can't
    /// say (a screens folder on its own), and then nothing is checked.
    fn known(&self, _kind: Named, _name: &str) -> Option<bool> {
        None
    }
    /// The names conditions may use: built in, and what the board's
    /// add-ons declare.
    fn schema(&self) -> &dyn thea_expr::Schema {
        &thea_expr::Builtin
    }
}

/// What a screen names that lives elsewhere on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Named {
    Template,
    Room,
    Document,
    Library,
    Forum,
    /// A profile field's key, as `{user.field.<key>}` names it.
    Field,
    /// An installed add-on.
    AddOn,
    /// A flag the admin defined.
    Flag,
    /// A flag screens may set and clear.
    ScreenFlag,
    /// A template screens may apply.
    ScreenTemplate,
}

impl Named {
    fn word(self) -> &'static str {
        match self {
            Named::Template => "template",
            Named::Room => "chat room",
            Named::Document => "document",
            Named::Library => "library",
            Named::Forum => "forum",
            Named::Field => "profile field",
            Named::AddOn => "add-on",
            Named::Flag | Named::ScreenFlag => "flag",
            Named::ScreenTemplate => "template",
        }
    }
}

/// One problem found in a screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// Where, such as `items[3].then[0].actions[1]`.
    pub at: String,
    pub message: String,
    /// The same place in words, such as `the button "Go Away", step 2 of
    /// what it does` (#117 C2); empty where there are none.
    pub what: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.what.is_empty() {
            write!(f, "{}: {}", self.at, self.message)
        } else {
            write!(f, "{}: {}", self.what, self.message)
        }
    }
}

/// Built-in form handlers (docs/screen-format.md §7.3).
pub const BUILTIN_HANDLERS: [&str; 9] = [
    "sign_in",
    "guest",
    "new_member",
    "totp",
    "totp_setup",
    "change_password",
    "profile",
    "forget_computers",
    "forget_this_computer",
];

/// Keys that belong to the terminal and cannot be button keys
/// (Go menu, moving between buttons and full screen, docs/terminal.md §1).
pub const RESERVED_KEYS: [&str; 9] = [
    "Esc", "Escape", "Tab", "Left", "Right", "Up", "Down", "Alt", "F11",
];

const NAMED_KEYS: [&str; 10] = [
    "Enter",
    "Space",
    "Backspace",
    "Delete",
    "Insert",
    "PageUp",
    "PageDown",
    "Home",
    "End",
    "Return",
];

/// Where an asset reference points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssetRef<'a> {
    /// Inside the screen's own package.
    Package(&'a str),
    /// A board-wide asset, written `shared:img/logo.png`.
    Shared(&'a str),
    /// Made by the server for this member (`generated:totp_qr`); only the
    /// items a generator returns may use it, never a screen file.
    Generated(&'a str),
}

/// Splits a `src` into package or shared form.
pub fn asset_ref(src: &str) -> AssetRef<'_> {
    if let Some(rest) = src.strip_prefix("shared:") {
        AssetRef::Shared(rest)
    } else if let Some(rest) = src.strip_prefix("generated:") {
        AssetRef::Generated(rest)
    } else {
        AssetRef::Package(src)
    }
}

/// Whether `bytes` begin as an Ogg, WAV, MP3 or FLAC file does.
pub fn is_sound(bytes: &[u8]) -> bool {
    bytes.starts_with(b"OggS")
        || bytes.starts_with(b"fLaC")
        || bytes.starts_with(b"ID3")
        || (bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WAVE")
        || (bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] & 0xE0 == 0xE0)
}

/// Whether `name` is a valid screen name: lower-case parts of letters,
/// digits, `-` and `_`, separated by `/`.
pub fn valid_screen_name(name: &str) -> bool {
    !name.is_empty()
        && name.split('/').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
        })
}

/// Whether `name` is a valid add-on name (docs/addons.md §5).
pub fn valid_addon_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    matches!(bytes.next(), Some(b'a'..=b'z'))
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Whether a key name may be used for a button, or why not.
pub fn check_key(name: &str) -> Result<(), String> {
    if name.contains('+') || RESERVED_KEYS.iter().any(|r| r.eq_ignore_ascii_case(name)) {
        return Err(format!("key {name:?} is reserved for the terminal"));
    }
    let single = name.len() == 1 && name.bytes().all(|b| b.is_ascii_alphanumeric());
    let function = name
        .strip_prefix('F')
        .and_then(|n| n.parse::<u8>().ok())
        .is_some_and(|n| (1..=24).contains(&n));
    if single || function || NAMED_KEYS.contains(&name) {
        Ok(())
    } else {
        Err(format!(
            "unknown key {name:?}: use a letter, a digit, F1-F24, or one of {}",
            NAMED_KEYS.join(", ")
        ))
    }
}

/// The hot key a caption marks with `&`, if any (`&&` is a literal `&`).
pub fn caption_key(caption: &str) -> Option<char> {
    let mut chars = caption.chars();
    while let Some(c) = chars.next() {
        if c == '&' {
            match chars.next() {
                Some('&') => continue,
                Some(k) => return Some(k.to_ascii_uppercase()),
                None => return None,
            }
        }
    }
    None
}

/// Checks a package. `name` is the screen's own name, for include cycles.
pub fn check(name: &str, pkg: &Package, board: &dyn Board) -> Vec<Problem> {
    let mut c = Checker {
        pkg,
        board,
        problems: Vec::new(),
        ids: Vec::new(),
        id_uses: Vec::new(),
    };
    c.screen(name);
    c.formats();
    let mut problems = c.problems;
    for p in &mut problems {
        p.what = place_words(&pkg.screen, &p.at);
    }
    problems
}

/// `items[0].then[1]` and the like: the list's name and the number.
fn indexed(seg: &str) -> Option<(&str, usize)> {
    let (name, rest) = seg.split_once('[')?;
    Some((name, rest.strip_suffix(']')?.parse().ok()?))
}

/// An item in words: its kind, and what tells it apart.
pub fn item_words(item: &Item) -> String {
    let short = |t: &str| {
        let t = t.trim();
        if t.chars().count() > 30 {
            format!("{}\u{2026}", t.chars().take(30).collect::<String>())
        } else {
            t.to_string()
        }
    };
    let named = |kind: &str| match item.id() {
        Some(id) => format!("the {kind} {id}"),
        None => format!("a {kind}"),
    };
    match item {
        Item::Button { style, label, .. } => {
            let caption = match style {
                ButtonStyle::Raised { caption } | ButtonStyle::Flat { caption } => caption.as_str(),
                _ => "",
            };
            let words = if caption.trim().is_empty() {
                label.as_str()
            } else {
                caption
            };
            // Without the & that marks its key: as it shows.
            let words = crate::placeholder::caption_text(words);
            if words.trim().is_empty() {
                named("button")
            } else {
                format!("the button {:?}", short(&words))
            }
        }
        Item::Text { text, .. } => format!("the text {:?}", short(text)),
        Item::Image { src, .. } => format!("the picture {src}"),
        Item::Video { file, .. } => format!("the video {file}"),
        Item::Sound { src, .. } => format!("the sound {src}"),
        Item::Field { label, .. } if !label.trim().is_empty() => format!("the field {:?}", short(label)),
        Item::Field { .. } => named("field"),
        Item::If { when, .. } => format!("the group shown when {when}"),
        Item::Include(n) => format!("the included screen {n}"),
        Item::Line { .. } => named("line"),
        Item::Rect { .. } => named("rectangle"),
        Item::RoundRect { .. } => named("rounded rectangle"),
        Item::Ellipse { .. } => named("ellipse"),
        Item::Arc { .. } => named("arc"),
        Item::Pie { .. } => named("pie slice"),
        Item::Chord { .. } => named("chord"),
        Item::Polygon { .. } => named("polygon"),
        Item::Bezier { .. } => named("curve"),
        Item::Dots { .. } => named("row of dots"),
        Item::Card { .. } => named("card"),
        Item::Generated { .. } => named("generated part"),
        Item::AddOn { name, .. } => format!("the add-on box {:?}", short(name)),
    }
}

/// A problem's place in words (#117 C2): the item it is in, and the step
/// of what it does; empty when the place has no better name.
pub fn place_words(screen: &Screen, at: &str) -> String {
    let mut segs = at.split('.');
    let Some(first) = segs.next() else {
        return String::new();
    };
    let step = |rest: &mut std::str::Split<'_, char>| match rest.next().and_then(indexed) {
        Some(("actions", k)) => format!(", step {} of what it does", k + 1),
        _ => String::new(),
    };
    match indexed(first) {
        Some(("items", i)) => {
            let Some(mut item) = screen.items.get(i) else {
                return String::new();
            };
            let mut rest = segs.clone();
            // Into groups shown on a condition, as far as the path goes.
            while let Some((list, k)) = rest.clone().next().and_then(indexed) {
                let inner = match (item, list) {
                    (Item::If { then, .. }, "then") => then.get(k),
                    (Item::If { otherwise, .. }, "otherwise") => otherwise.get(k),
                    _ => None,
                };
                let Some(next) = inner else { break };
                item = next;
                rest.next();
            }
            format!("{}{}", item_words(item), step(&mut rest))
        }
        Some(("timers", i)) => format!("timer {}{}", i + 1, step(&mut segs)),
        Some(("menus", _)) => "the menu bar".into(),
        _ => match first {
            "background" => "the background".into(),
            "margin" => "the margin".into(),
            "canvas" => "the canvas".into(),
            _ => String::new(),
        },
    }
}

struct Checker<'a> {
    pkg: &'a Package,
    board: &'a dyn Board,
    problems: Vec<Problem>,
    /// Ids seen, by scope; `If` branches get their own scope.
    ids: Vec<BTreeSet<String>>,
    /// Ids used by `Select` and `SetText`, checked at the end.
    id_uses: Vec<(String, String)>,
}

impl Checker<'_> {
    fn problem(&mut self, at: &str, message: impl Into<String>) {
        self.problems.push(Problem {
            at: at.to_string(),
            message: message.into(),
            what: String::new(),
        });
    }

    fn screen(&mut self, name: &str) {
        let s = &self.pkg.screen;
        let (w, h) = s.canvas();
        if w == 0 || h == 0 {
            self.problem("canvas", "width and height must be above 0");
        }
        self.background("background", &s.background);
        if let Some(m) = &s.margin {
            self.background("margin", m);
        }
        if s.transition_ms.is_some_and(|ms| ms > 10_000) {
            self.problem("transition_ms", "longer than 10 seconds");
        }
        for (i, m) in s.menus.iter().enumerate() {
            self.menu_bar(&format!("menus[{i}]"), m);
        }
        for (i, t) in s.timers.iter().enumerate() {
            self.actions(&format!("timers[{i}].actions"), &t.actions);
        }
        self.ids.push(BTreeSet::new());
        self.items("items", &s.items);
        let all: BTreeSet<String> = self.ids.iter().flatten().cloned().collect();
        for (at, id) in std::mem::take(&mut self.id_uses) {
            if !all.contains(&id) {
                self.problem(&at, format!("no item has id {id:?}"));
            }
        }
        self.includes(name);
    }

    fn background(&mut self, at: &str, b: &Background) {
        match b {
            Background::Solid(c) => self.color(at, c),
            Background::Image {
                src, opacity, color, ..
            } => {
                self.asset(at, src, Some("img"));
                if opacity.is_some_and(|o| !(0.0..=1.0).contains(&o)) {
                    self.problem(at, "opacity must be between 0 and 1");
                }
                if let Some(c) = color {
                    self.color(at, c);
                }
            }
        }
    }

    fn color(&mut self, at: &str, c: &str) {
        if parse_color(c).is_none() {
            self.problem(
                at,
                format!(
                    "{c:?} is not a color: use \"#rrggbb\", \"#rrggbbaa\" or a color name such as \"gold\""
                ),
            );
        }
    }

    fn asset(&mut self, at: &str, src: &str, folder: Option<&str>) {
        match asset_ref(src) {
            AssetRef::Generated(_) => {
                self.problem(
                    at,
                    format!("{src:?}: generated: images come only from the server"),
                );
            }
            AssetRef::Shared(path) => {
                if !self.board.shared_asset_exists(path) {
                    self.problem(at, format!("shared asset {path:?} does not exist"));
                }
            }
            AssetRef::Package(path) => {
                let top = path.split('/').next().unwrap_or_default();
                if !ASSET_DIRS.contains(&top) {
                    self.problem(at, format!("{path:?} must be inside img/, snd/ or fonts/"));
                } else if let Some(f) = folder
                    && top != f
                {
                    self.problem(at, format!("{path:?} should be in {f}/"));
                }
                match self.pkg.assets.get(path) {
                    None => self.problem(at, format!("{path:?} isn't one of the screen's files")),
                    Some(data) if folder == Some("snd") && !is_sound(data) => self.problem(
                        at,
                        format!("{path:?} isn't a sound the terminal can play (Ogg, WAV, MP3, FLAC)"),
                    ),

                    Some(_) => {}
                }
            }
        }
    }

    fn icon(&mut self, at: &str, i: &Icon, style: &ButtonStyle) {
        if i.src.to_ascii_lowercase().ends_with(".ico") {
            self.problem(
                at,
                format!(
                    "{:?}: icons are pictures (PNG, JPEG, GIF, WebP or BMP), not .ico files",
                    i.src
                ),
            );
        } else {
            self.asset(at, &i.src, Some("img"));
        }
        if !(Icon::MIN_SIZE..=Icon::MAX_SIZE).contains(&i.size) {
            self.problem(
                &format!("{at}.size"),
                format!(
                    "{} is not an icon size: use {} to {} (16, 32, 48 and 64 are usual)",
                    i.size,
                    Icon::MIN_SIZE,
                    Icon::MAX_SIZE
                ),
            );
        }
        if matches!(style, ButtonStyle::ImageButton { .. }) {
            self.problem(at, "an ImageButton is a picture already: its icon is not drawn");
        }
    }

    fn rect(&mut self, at: &str, r: &Rect) {
        if r.2 < 0 || r.3 < 0 {
            self.problem(at, "width and height cannot be negative");
        }
    }

    /// A button or field wholly off the canvas can't be seen or clicked.
    fn reachable(&mut self, at: &str, r: &Rect) {
        let (w, h) = self.pkg.screen.canvas();
        let (w, h) = (i64::from(w), i64::from(h));
        let (x, y, rw, rh) = (i64::from(r.0), i64::from(r.1), i64::from(r.2), i64::from(r.3));
        // A negative size is reported already.
        if rw < 0 || rh < 0 {
            return;
        }
        if x >= w || y >= h || x + rw <= 0 || y + rh <= 0 {
            self.problem(
                at,
                format!("it is off the screen, whose canvas is {w} × {h}, so nobody can see or click it"),
            );
        }
    }

    fn pen(&mut self, at: &str, p: &Pen) {
        self.color(&format!("{at}.color"), &p.color);
    }

    fn fill(&mut self, at: &str, f: &Fill) {
        match f {
            Fill::None => {}
            Fill::Solid(c) => self.color(at, c),
            Fill::Hatch(_, c, bg) => {
                self.color(at, c);
                if let Some(bg) = bg {
                    self.color(at, bg);
                }
            }
            Fill::Pattern(name, fg, bg) => {
                if crate::patterns::bits(name).is_none() {
                    self.problem(
                        at,
                        format!("{name:?} is not a pattern: use one of the names in screen-format.md §6.1, such as \"dots-50\" or \"bricks\""),
                    );
                }
                self.color(at, fg);
                self.color(at, bg);
            }
            Fill::Gradient(g) => {
                let stops = match g {
                    Gradient::Linear { stops, .. } => stops,
                    Gradient::Radial { radius, stops, .. } => {
                        if *radius <= 0 {
                            self.problem(at, "gradient radius must be above 0");
                        }
                        stops
                    }
                };
                if stops.len() < 2 {
                    self.problem(at, "a gradient needs at least two stops");
                }
                let mut last = 0.0f32;
                for (pos, c) in stops {
                    if !(0.0..=1.0).contains(pos) || *pos < last {
                        self.problem(at, "gradient stops must be between 0 and 1, in order");
                    }
                    last = *pos;
                    self.color(at, c);
                }
            }
        }
    }

    fn pen_fill(&mut self, at: &str, pen: &Option<Pen>, fill: &Fill) {
        if let Some(p) = pen {
            self.pen(&format!("{at}.pen"), p);
        }
        self.fill(&format!("{at}.fill"), fill);
    }

    fn id(&mut self, at: &str, id: Option<&str>) {
        let Some(id) = id else { return };
        if id.is_empty() {
            self.problem(at, "id is empty");
        } else if self.ids.iter().any(|s| s.contains(id)) {
            self.problem(at, format!("id {id:?} is used twice"));
        } else if let Some(scope) = self.ids.last_mut() {
            scope.insert(id.to_string());
        }
    }

    fn items(&mut self, at: &str, items: &[Item]) {
        for (i, item) in items.iter().enumerate() {
            let at = format!("{at}[{i}]");
            self.id(&at, item.id());
            self.item(&at, item);
        }
    }

    fn item(&mut self, at: &str, item: &Item) {
        match item {
            Item::Line { points, pen, .. } => {
                if points.len() < 2 {
                    self.problem(at, "a Line needs at least two points");
                }
                self.pen(&format!("{at}.pen"), pen);
            }
            Item::Rect { rect, pen, fill, .. } | Item::Ellipse { rect, pen, fill, .. } => {
                self.rect(at, rect);
                self.pen_fill(at, pen, fill);
            }
            Item::RoundRect {
                rect,
                radius,
                pen,
                fill,
                ..
            } => {
                self.rect(at, rect);
                if radius.0 < 0 || radius.1 < 0 {
                    self.problem(at, "radius cannot be negative");
                }
                self.pen_fill(at, pen, fill);
            }
            Item::Arc { rect, pen, .. } => {
                self.rect(at, rect);
                self.pen(&format!("{at}.pen"), pen);
            }
            Item::Pie { rect, pen, fill, .. } | Item::Chord { rect, pen, fill, .. } => {
                self.rect(at, rect);
                self.pen_fill(at, pen, fill);
            }
            Item::Polygon {
                points, pen, fill, ..
            } => {
                if points.len() < 3 {
                    self.problem(at, "a Polygon needs at least three points");
                }
                self.pen_fill(at, pen, fill);
            }
            Item::Bezier {
                points, pen, fill, ..
            } => {
                if points.len() < 4 || (points.len() - 1) % 3 != 0 {
                    self.problem(
                        at,
                        "a Bezier needs a start point and then three points per segment",
                    );
                }
                self.pen_fill(at, pen, fill);
            }
            Item::Dots { points, color, .. } => {
                if points.is_empty() {
                    self.problem(at, "Dots has no points");
                }
                self.color(at, color);
            }
            Item::Text {
                rect,
                font,
                color,
                shadow,
                lang,
                ..
            } => {
                self.rect(at, rect);
                self.font(&format!("{at}.font"), font);
                self.color(&format!("{at}.color"), color);
                if let Some(s) = shadow {
                    self.color(&format!("{at}.shadow"), &s.color);
                }
                for tag in lang.keys() {
                    if tag.is_empty() || !tag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                        self.problem(at, format!("{tag:?} is not a language tag"));
                    }
                }
            }
            Item::Image {
                rect, src, opacity, ..
            } => {
                self.rect(at, rect);
                self.asset(at, src, Some("img"));
                if opacity.is_some_and(|o| !(0.0..=1.0).contains(&o)) {
                    self.problem(at, "opacity must be between 0 and 1");
                }
            }
            Item::Video {
                rect, file, poster, ..
            } => {
                self.rect(at, rect);
                match crate::resolve::video_file(file) {
                    Some((library, _)) => self.named(at, Named::Library, library),
                    None => self.problem(
                        at,
                        format!(
                            "{file:?}: name the video as \"library/file name\", such as \"skies/clouds.mp4\""
                        ),
                    ),
                }
                if let Some(p) = poster {
                    self.asset(&format!("{at}.poster"), p, Some("img"));
                }
            }
            Item::Card { rect, card, .. } => {
                self.rect(at, rect);
                if !valid_card(card) {
                    self.problem(at, format!("{card:?} is not a card name"));
                }
            }
            Item::Button {
                rect,
                style,
                key,
                actions,
                on_hover,
                on_press,
                icon,
                ..
            } => {
                self.reachable(at, rect);
                if let Some(i) = icon {
                    self.icon(&format!("{at}.icon"), i, style);
                }
                self.rect(at, rect);
                for (name, h) in [("on_hover", on_hover), ("on_press", on_press)] {
                    if let Some(Highlight::Outline(c) | Highlight::Tint(c)) = h {
                        self.color(&format!("{at}.{name}"), c);
                    }
                }
                let caption = match style {
                    ButtonStyle::Raised { caption } | ButtonStyle::Flat { caption } => Some(caption),
                    ButtonStyle::Hotspot => None,
                    ButtonStyle::ImageButton {
                        normal,
                        hover,
                        pressed,
                    } => {
                        for src in std::iter::once(normal).chain(hover).chain(pressed) {
                            self.asset(at, src, Some("img"));
                        }
                        None
                    }
                };
                match key {
                    Some(Key::Key(k)) => {
                        if let Err(e) = check_key(k) {
                            self.problem(&format!("{at}.key"), e);
                        }
                    }
                    Some(Key::AnyKey) => {}
                    None => {
                        if let Some(k) = caption.and_then(|c| caption_key(c))
                            && let Err(e) = check_key(&k.to_string())
                        {
                            self.problem(&format!("{at}.style"), format!("caption hot key: {e}"));
                        }
                    }
                }
                self.actions(&format!("{at}.actions"), actions);
            }
            Item::Field {
                rect, kind, pattern, ..
            } => {
                self.rect(at, rect);
                self.reachable(at, rect);
                match kind {
                    FieldKind::Number { min, max } if min > max => {
                        self.problem(at, "Number: min is above max");
                    }
                    FieldKind::Choice(options) if options.is_empty() => {
                        self.problem(at, "Choice has no options");
                    }
                    FieldKind::Text { max: 0 } | FieldKind::MultiLine { max: 0 } => {
                        self.problem(at, "max must be above 0");
                    }
                    _ => {}
                }
                if let Some(p) = pattern {
                    if matches!(kind, FieldKind::Password) {
                        self.problem(at, "a Password field cannot have a pattern");
                    }
                    if let Err(e) = regex::Regex::new(&format!("^(?:{p})$")) {
                        self.problem(&format!("{at}.pattern"), format!("not a valid pattern: {e}"));
                    }
                }
            }
            Item::If {
                when,
                then,
                otherwise,
            } => {
                self.condition(at, when);
                // The same id may appear in `then` and in `else` (only one of
                // them is ever shown), but not outside the If as well.
                let mut seen = Vec::new();
                for (branch, list) in [("then", then), ("else", otherwise)] {
                    self.ids.push(BTreeSet::new());
                    self.items(&format!("{at}.{branch}"), list);
                    seen.push(self.ids.pop().unwrap_or_default());
                }
                if let Some(scope) = self.ids.last_mut() {
                    seen.into_iter().for_each(|s| scope.extend(s));
                }
            }
            Item::Include(name) => {
                if !valid_screen_name(name) {
                    self.problem(at, format!("{name:?} is not a valid screen name"));
                } else if !self.board.screen_exists(name) {
                    self.problem(at, format!("screen {name:?} does not exist"));
                }
            }
            Item::Generated { plugin, .. } => {
                if !valid_addon_name(plugin) {
                    self.problem(at, format!("{plugin:?} is not a valid add-on name"));
                } else if plugin != "totp_qr" {
                    self.named(at, Named::AddOn, plugin);
                }
            }
            Item::Sound { src, .. } => self.asset(at, src, Some("snd")),
            Item::AddOn { rect, name, .. } => {
                self.rect(at, rect);
                self.reachable(at, rect);
                if !valid_addon_name(name) {
                    self.problem(at, format!("{name:?} is not a valid add-on name"));
                } else {
                    self.named(at, Named::AddOn, name);
                }
            }
        }
    }

    fn font(&mut self, at: &str, f: &Font) {
        if f.face.is_empty() {
            self.problem(at, "font face is empty");
        }
        if f.size.1 == 0 {
            self.problem(at, "font height must be above 0");
        }
    }

    /// Every `{name:format}` in the screen's text uses a format TheaBBS
    /// knows (docs/expressions.md §4). The text is found by writing the
    /// screen out, so the problem names the placeholder, not the item.
    fn formats(&mut self) {
        let Ok(all) = ron::to_string(&self.pkg.screen) else {
            return;
        };
        self.calls_in_text(&all);
        let mut seen = BTreeSet::new();
        for t in crate::placeholder::tokens(&all) {
            if let crate::placeholder::Token::Var { name, .. } = &t
                && seen.insert(name.clone())
            {
                self.placeholder(name);
            }
            if let crate::placeholder::Token::Var {
                name,
                format: Some(f),
            } = t
                && !thea_expr::format::known(&f)
                && seen.insert(format!("{name}:{f}"))
            {
                self.problem(
                    &format!("{{{name}:{f}}}"),
                    "unknown format: use thousands, upper, lower, date, time, relative, \
                     count(word) or count(word, plural)",
                );
            }
        }
    }

    /// `{trivia.rank(user.username)}` in text: a function call, which text
    /// can't hold (it is shown as written). Functions work in conditions
    /// (the guide test's A19).
    fn calls_in_text(&mut self, all: &str) {
        let mut seen = BTreeSet::new();
        let mut rest = all;
        while let Some(i) = rest.find('{') {
            let after = &rest[i + 1..];
            if let Some(past) = after.strip_prefix('{') {
                // `{{` is a written brace.
                rest = past;
                continue;
            }
            let name: String = after
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '.')
                .collect();
            if name.contains('.')
                && after[name.len()..].starts_with('(')
                && after.contains('}')
                && seen.insert(name.clone())
            {
                self.problem(
                    &format!("{{{name}(…)}}"),
                    "text can't call a function: it is shown as written. Use a value in \
                     text, and functions in conditions",
                );
            }
            rest = after;
        }
    }

    /// A `{name}` TheaBBS fills in must be one it knows; other roots are
    /// add-ons' values, which come with the add-on.
    fn placeholder(&mut self, name: &str) {
        let at = format!("{{{name}}}");
        if let Some(key) = name.strip_prefix("user.field.") {
            if self.board.known(Named::Field, key) == Some(false) {
                self.problem(&at, format!("the board has no profile field {key:?}"));
            }
            return;
        }
        let root = name.split('.').next().unwrap_or("");
        if thea_expr::check::RESERVED.contains(&root) && thea_expr::check::builtin(name).is_none() {
            self.problem(
                &at,
                "not a name TheaBBS knows (the screen format guide lists them)",
            );
        } else if name.contains('.') && !thea_expr::check::RESERVED.contains(&root) {
            // An add-on's value: the add-on must be there and declare it.
            match self.board.known(Named::AddOn, root) {
                Some(false) => self.problem(&at, format!("no add-on called {root} is installed")),
                Some(true) if self.board.schema().name(name).is_none() => {
                    self.problem(&at, format!("the add-on {root} has no value called that"));
                }
                _ => {}
            }
        }
    }

    fn condition(&mut self, at: &str, when: &str) {
        if when.trim().is_empty() {
            self.problem(&format!("{at}.when"), "condition is empty");
        } else if let Err(e) = thea_expr::Expression::condition(when, self.board.schema()) {
            self.problem(&format!("{at}.when"), e.to_string());
        }
    }

    fn menu_bar(&mut self, at: &str, m: &MenuBarEntry) {
        match m {
            MenuBarEntry::Menu { title, items } => {
                if title.is_empty() {
                    self.problem(at, "menu title is empty");
                }
                for (i, e) in items.iter().enumerate() {
                    self.menu_entry(&format!("{at}.items[{i}]"), e);
                }
            }
            MenuBarEntry::If {
                when,
                then,
                otherwise,
            } => {
                self.condition(at, when);
                for (i, e) in then.iter().enumerate() {
                    self.menu_bar(&format!("{at}.then[{i}]"), e);
                }
                for (i, e) in otherwise.iter().enumerate() {
                    self.menu_bar(&format!("{at}.else[{i}]"), e);
                }
            }
        }
    }

    fn menu_entry(&mut self, at: &str, e: &MenuEntry) {
        match e {
            MenuEntry::Item { text, actions, .. } => {
                if text.is_empty() {
                    self.problem(at, "menu item text is empty");
                }
                self.actions(&format!("{at}.actions"), actions);
            }
            MenuEntry::Separator => {}
            MenuEntry::Submenu { title, items } => {
                if title.is_empty() {
                    self.problem(at, "submenu title is empty");
                }
                for (i, e) in items.iter().enumerate() {
                    self.menu_entry(&format!("{at}.items[{i}]"), e);
                }
            }
            MenuEntry::If {
                when,
                then,
                otherwise,
            } => {
                self.condition(at, when);
                for (i, e) in then.iter().enumerate() {
                    self.menu_entry(&format!("{at}.then[{i}]"), e);
                }
                for (i, e) in otherwise.iter().enumerate() {
                    self.menu_entry(&format!("{at}.else[{i}]"), e);
                }
            }
        }
    }

    /// A name the board must know, when it can say.
    fn named(&mut self, at: &str, kind: Named, name: &str) {
        let name = name.trim();
        if !name.is_empty() && self.board.known(kind, name) == Some(false) {
            self.problem(
                at,
                format!("{} {name:?} does not exist on this board", kind.word()),
            );
        }
    }

    fn actions(&mut self, at: &str, actions: &[Action]) {
        for (i, a) in actions.iter().enumerate() {
            self.action(&format!("{at}[{i}]"), a);
        }
    }

    fn action(&mut self, at: &str, a: &Action) {
        let non_empty = |c: &mut Self, what: &str, s: &str| {
            if s.trim().is_empty() {
                c.problem(at, format!("{what} is empty"));
            }
        };
        match a {
            Action::Goto(name) => {
                if !valid_screen_name(name) {
                    self.problem(at, format!("{name:?} is not a valid screen name"));
                } else if !self.board.screen_exists(name) {
                    self.problem(at, format!("screen {name:?} does not exist"));
                }
            }
            Action::Message(t) => non_empty(self, "message", t),
            Action::WriteMail(t) => non_empty(self, "recipient", t),
            Action::Confirm { text, yes, no } => {
                non_empty(self, "question", text);
                self.actions(&format!("{at}.yes"), yes);
                self.actions(&format!("{at}.no"), no);
            }
            Action::Document { name, .. } => {
                non_empty(self, "document name", name);
                self.named(at, Named::Document, name);
            }
            Action::SetFlag(f) | Action::ClearFlag(f) | Action::ToggleFlag(f) => {
                if f.is_empty() || !f.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                    self.problem(at, format!("{f:?} is not a flag name (letters, digits and _)"));
                } else if self.board.known(Named::Flag, f) == Some(false) {
                    self.problem(
                        at,
                        format!(
                            "flag {f:?} does not exist on this board (thea-admin flag define {f} --screen-settable makes one screens may set)"
                        ),
                    );
                } else if self.board.known(Named::ScreenFlag, f) == Some(false) {
                    self.problem(
                        at,
                        format!(
                            "screens may not change the flag {f:?} (thea-admin flag define {f} --screen-settable lets them)"
                        ),
                    );
                }
            }
            Action::OpenLibraries { forum, .. } | Action::OpenForums { forum, .. } => {
                non_empty(self, "forum", forum);
                self.named(at, Named::Forum, forum);
            }
            Action::Download(f) | Action::Preview(f) => non_empty(self, "file", f),
            Action::Plugin { name, .. } => {
                non_empty(self, "plugin name", name);
                if !name.trim().is_empty() {
                    self.named(at, Named::AddOn, name);
                }
            }
            Action::Purchase { item, price, then } => {
                non_empty(self, "item", item);
                if *price < 0 {
                    self.problem(at, "price cannot be negative");
                }
                self.actions(&format!("{at}.then"), then);
            }
            Action::Chat(room) => {
                non_empty(self, "chat room", room);
                self.named(at, Named::Room, room);
            }
            Action::Upload(lib) => {
                non_empty(self, "library", lib);
                self.named(at, Named::Library, lib);
            }
            Action::Callback(name) => non_empty(self, "callback name", name),
            Action::ApplyTemplate { id, .. } => {
                non_empty(self, "template", id);
                self.named(at, Named::Template, id);
                if self.board.known(Named::Template, id) == Some(true)
                    && self.board.known(Named::ScreenTemplate, id) == Some(false)
                {
                    self.problem(
                        at,
                        format!(
                            "screens may not apply the template {id:?} (thea-admin template screens {id} on lets them)"
                        ),
                    );
                }
            }
            Action::PlaySound(src) => self.asset(at, src, Some("snd")),
            Action::Submit { to } => {
                let to = crate::names::modern_handler(to);
                if !BUILTIN_HANDLERS.contains(&to) && !valid_addon_name(to) {
                    self.problem(
                        at,
                        format!("{to:?} is neither a built-in handler nor an add-on name"),
                    );
                } else if !BUILTIN_HANDLERS.contains(&to) {
                    self.named(at, Named::AddOn, to);
                }
            }
            Action::Select { id, .. } | Action::SetText { id, .. } => {
                self.id_uses.push((at.to_string(), id.clone()));
            }
            Action::If {
                when,
                then,
                otherwise,
            } => {
                self.condition(at, when);
                self.actions(&format!("{at}.then"), then);
                self.actions(&format!("{at}.else"), otherwise);
            }
            Action::Back
            | Action::Forward
            | Action::Home
            | Action::Bookmark
            | Action::Bookmarks
            | Action::Jump
            | Action::Mail
            | Action::WhosOnline
            | Action::ChatWithAdmin
            | Action::ChatWithMember
            | Action::Search
            | Action::Profile
            | Action::Transfers
            | Action::Repaint
            | Action::SignOut => {}
        }
    }

    /// Follows `Include`s depth first and reports a cycle once.
    fn includes(&mut self, name: &str) {
        let mut path = vec![name.to_string()];
        let own = self.pkg.screen.items.clone();
        self.walk_includes(&own, &mut path);
    }

    fn walk_includes(&mut self, items: &[Item], path: &mut Vec<String>) {
        for item in items {
            match item {
                Item::Include(next) => {
                    if path.contains(next) {
                        let mut cycle = path.clone();
                        cycle.push(next.clone());
                        self.problem("items", format!("Include cycle: {}", cycle.join(" -> ")));
                        continue;
                    }
                    if let Some(screen) = self.board.load_screen(next) {
                        path.push(next.clone());
                        self.walk_includes(&screen.items, path);
                        path.pop();
                    }
                }
                Item::If { then, otherwise, .. } => {
                    self.walk_includes(then, path);
                    self.walk_includes(otherwise, path);
                }
                _ => {}
            }
        }
    }
}

/// `A`, `2`-`10`, `J`, `Q`, `K` + `S`/`H`/`D`/`C`, `JOKER1`, `JOKER2`, `BACK1`…
fn valid_card(card: &str) -> bool {
    if card == "JOKER1" || card == "JOKER2" {
        return true;
    }
    if let Some(n) = card.strip_prefix("BACK") {
        return n.parse::<u32>().is_ok_and(|n| n >= 1);
    }
    let Some((rank, suit)) = card.split_at_checked(card.len().saturating_sub(1)) else {
        return false;
    };
    let rank_ok =
        matches!(rank, "A" | "J" | "Q" | "K") || rank.parse::<u8>().is_ok_and(|n| (2..=10).contains(&n));
    rank_ok && matches!(suit, "S" | "H" | "D" | "C")
}
