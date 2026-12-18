//! The screen format as written in `screen.ron` (docs/screen-format.md).
//!
//! These types mirror the RON text one to one. Defaults follow the spec:
//! anything shown with a default may be left out, `Option` fields default to
//! `None`, lists to empty.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The only format version this crate reads and writes.
pub const FORMAT: u32 = 1;

/// The default canvas, in canvas units (docs/screen-format.md §4).
pub const DEFAULT_CANVAS: (u32, u32) = (1920, 1080);

/// A color as written: `"#rrggbb"`, `"#rrggbbaa"`, `"transparent"` or a CSS color name.
pub type Color = String;
/// `(x, y)` in canvas units.
pub type Point = (i32, i32);
/// `(x, y, w, h)` in canvas units.
pub type Rect = (i32, i32, i32, i32);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Screen {
    pub format: u32,
    #[serde(default, skip_serializing_if = "is_default")]
    pub title: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub canvas: Option<(u32, u32)>,
    pub background: Background,
    #[serde(default, skip_serializing_if = "is_default")]
    pub margin: Option<Background>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub cache: Cache,
    #[serde(default, skip_serializing_if = "is_default")]
    pub transition: Transition,
    #[serde(default, skip_serializing_if = "is_default")]
    pub transition_ms: Option<u32>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub menus: Vec<MenuBarEntry>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub timers: Vec<Timer>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub items: Vec<Item>,
}

impl Screen {
    /// The canvas size, with the default filled in.
    pub fn canvas(&self) -> (u32, u32) {
        self.canvas.unwrap_or(DEFAULT_CANVAS)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Background {
    Solid(Color),
    Image {
        src: String,
        #[serde(default, skip_serializing_if = "is_default")]
        fit: Fit,
        /// 0 to 1; below 1 the color underneath shows through.
        #[serde(default, skip_serializing_if = "is_default")]
        opacity: Option<f32>,
        /// Drawn under the image: shows through transparent and faded parts,
        /// and around `Contain` and `Center` images. Black if not given.
        #[serde(default, skip_serializing_if = "is_default")]
        #[serde(alias = "colour")]
        color: Option<Color>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Cache {
    #[default]
    None,
    Session,
    Persistent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Fit {
    #[default]
    Stretch,
    #[serde(alias = "Centre")]
    Center,
    Tile,
    Contain,
    Cover,
}

/// When an animated picture (GIF, PNG, WebP) plays: all the time, or only
/// while the pointer is over it (its first frame otherwise).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Animate {
    #[default]
    Always,
    Hover,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dir2 {
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dir4 {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dir8 {
    N,
    NE,
    E,
    SE,
    S,
    SW,
    W,
    NW,
}

/// The classic screen wipes (docs/screen-format.md §4.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Transition {
    #[default]
    None,
    Random,
    SweepVertical,
    SweepHorizontal,
    BigBlock,
    SmallBlock,
    Venetian(Dir2),
    Scroll(Dir4),
    Uncover(Dir8),
    Cover(Dir8),
    Clockwise,
    CounterClockwise,
    Fade,
    ToBlack,
    ToWhite,
    ShutterOut(Dir2),
    ShutterIn(Dir2),
    RectangleOut,
    RectangleIn,
    QuartersOut,
    QuartersIn,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Timer {
    /// Seconds; 0 means at once.
    pub after: u32,
    pub actions: Vec<Action>,
}

/// A top-level menu, or a group of menus shown only when a condition holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MenuBarEntry {
    Menu {
        title: String,
        items: Vec<MenuEntry>,
    },
    If {
        when: String,
        then: Vec<MenuBarEntry>,
        #[serde(default, rename = "else", skip_serializing_if = "is_default")]
        otherwise: Vec<MenuBarEntry>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MenuEntry {
    Item {
        text: String,
        #[serde(default, skip_serializing_if = "is_default")]
        tip: String,
        actions: Vec<Action>,
    },
    Separator,
    Submenu {
        title: String,
        items: Vec<MenuEntry>,
    },
    If {
        when: String,
        then: Vec<MenuEntry>,
        #[serde(default, rename = "else", skip_serializing_if = "is_default")]
        otherwise: Vec<MenuEntry>,
    },
}

/// Whether a field still has its default, so a written screen leaves it
/// out and stays as short as one written by hand.
fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

fn one() -> u32 {
    1
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pen {
    #[serde(alias = "colour")]
    pub color: Color,
    #[serde(default = "one")]
    pub width: u32,
    #[serde(default, skip_serializing_if = "is_default")]
    pub style: PenStyle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PenStyle {
    #[default]
    Solid,
    Dash,
    Dot,
    DashDot,
    DashDotDot,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum Fill {
    #[default]
    None,
    Solid(Color),
    /// Kind, color, background (`None` = transparent).
    Hatch(HatchKind, Color, Option<Color>),
    /// A named pattern (`bricks`, see [`crate::patterns`]), foreground, background.
    Pattern(String, Color, Color),
    Gradient(Gradient),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HatchKind {
    Horizontal,
    Vertical,
    ForwardDiagonal,
    BackwardDiagonal,
    Cross,
    DiagonalCross,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Gradient {
    Linear {
        from: Point,
        to: Point,
        stops: Vec<(f32, Color)>,
    },
    Radial {
        center: Point,
        radius: i32,
        stops: Vec<(f32, Color)>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Font {
    /// Logical face: `serif`, `sans`, `mono`, `symbol`, `dingbats`, `script`,
    /// `logotype`, or a board font.
    pub face: String,
    /// `(width, height)`; width 0 = natural for the height.
    pub size: (u32, u32),
    #[serde(default, skip_serializing_if = "is_default")]
    pub style: Vec<FontStyle>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FontStyle {
    Bold,
    Italic,
    Underline,
    Strike,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Align {
    #[default]
    Left,
    #[serde(alias = "Centre")]
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Relief {
    #[default]
    None,
    Raised,
    Lowered,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shadow {
    pub depth: u32,
    #[serde(alias = "colour")]
    pub color: Color,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ButtonStyle {
    /// Invisible: the drawing underneath is the button.
    Hotspot,
    /// A 3-D button (the classic "Standard" style).
    Raised {
        caption: String,
    },
    Flat {
        caption: String,
    },
    ImageButton {
        normal: String,
        #[serde(default, skip_serializing_if = "is_default")]
        hover: Option<String>,
        #[serde(default, skip_serializing_if = "is_default")]
        pressed: Option<String>,
    },
}

/// A button's icon: a picture (PNG, JPEG, GIF, WebP, BMP; not `.ico`)
/// drawn `size` screen pixels square, its shape kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Icon {
    pub src: String,
    #[serde(default = "Icon::default_size")]
    pub size: u32,
    #[serde(default, skip_serializing_if = "is_default")]
    pub place: IconPlace,
}

impl Icon {
    pub const MIN_SIZE: u32 = 8;
    pub const MAX_SIZE: u32 = 512;

    fn default_size() -> u32 {
        32
    }
}

/// Where the icon goes; alone in the middle when there is no caption.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum IconPlace {
    #[default]
    Left,
    Above,
    Right,
}

/// An optional effect drawn over a button while the mouse is over it or
/// pressing it. Mostly for `Hotspot`, which otherwise shows nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Highlight {
    /// A soft white wash.
    Glow,
    /// A soft dark wash, as if pushed in.
    Darken,
    /// A line round the edge, in this color.
    Outline(Color),
    /// A wash of this color; give it an alpha, such as "#ffd70060".
    Tint(Color),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Key {
    AnyKey,
    Key(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FieldKind {
    Text { max: u32 },
    Password,
    Number { min: i64, max: i64 },
    Check,
    Choice(Vec<String>),
    MultiLine { max: u32 },
}

/// One entry of a screen's `items` list (docs/screen-format.md §5).
///
/// Every drawable item may carry an `id` (for `Select` and `SetText`) and a
/// `note` for the designer, which is never sent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Item {
    Line {
        #[serde(default, skip_serializing_if = "is_default")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "is_default")]
        note: Option<String>,
        points: Vec<Point>,
        pen: Pen,
    },
    Rect {
        #[serde(default, skip_serializing_if = "is_default")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "is_default")]
        note: Option<String>,
        rect: Rect,
        #[serde(default, skip_serializing_if = "is_default")]
        pen: Option<Pen>,
        #[serde(default, skip_serializing_if = "is_default")]
        fill: Fill,
    },
    RoundRect {
        #[serde(default, skip_serializing_if = "is_default")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "is_default")]
        note: Option<String>,
        rect: Rect,
        radius: (i32, i32),
        #[serde(default, skip_serializing_if = "is_default")]
        pen: Option<Pen>,
        #[serde(default, skip_serializing_if = "is_default")]
        fill: Fill,
    },
    Ellipse {
        #[serde(default, skip_serializing_if = "is_default")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "is_default")]
        note: Option<String>,
        rect: Rect,
        #[serde(default, skip_serializing_if = "is_default")]
        pen: Option<Pen>,
        #[serde(default, skip_serializing_if = "is_default")]
        fill: Fill,
    },
    /// Start and end points lie on rays from the center (the Windows convention).
    Arc {
        #[serde(default, skip_serializing_if = "is_default")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "is_default")]
        note: Option<String>,
        rect: Rect,
        start: Point,
        end: Point,
        pen: Pen,
    },
    Pie {
        #[serde(default, skip_serializing_if = "is_default")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "is_default")]
        note: Option<String>,
        rect: Rect,
        start: Point,
        end: Point,
        #[serde(default, skip_serializing_if = "is_default")]
        pen: Option<Pen>,
        #[serde(default, skip_serializing_if = "is_default")]
        fill: Fill,
    },
    Chord {
        #[serde(default, skip_serializing_if = "is_default")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "is_default")]
        note: Option<String>,
        rect: Rect,
        start: Point,
        end: Point,
        #[serde(default, skip_serializing_if = "is_default")]
        pen: Option<Pen>,
        #[serde(default, skip_serializing_if = "is_default")]
        fill: Fill,
    },
    Polygon {
        #[serde(default, skip_serializing_if = "is_default")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "is_default")]
        note: Option<String>,
        points: Vec<Point>,
        #[serde(default, skip_serializing_if = "is_default")]
        winding: bool,
        #[serde(default, skip_serializing_if = "is_default")]
        pen: Option<Pen>,
        #[serde(default, skip_serializing_if = "is_default")]
        fill: Fill,
    },
    /// Cubic Bézier: a start point, then three points per segment.
    Bezier {
        #[serde(default, skip_serializing_if = "is_default")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "is_default")]
        note: Option<String>,
        points: Vec<Point>,
        #[serde(default, skip_serializing_if = "is_default")]
        winding: bool,
        #[serde(default, skip_serializing_if = "is_default")]
        pen: Option<Pen>,
        #[serde(default, skip_serializing_if = "is_default")]
        fill: Fill,
    },
    Dots {
        #[serde(default, skip_serializing_if = "is_default")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "is_default")]
        note: Option<String>,
        points: Vec<Point>,
        #[serde(alias = "colour")]
        color: Color,
    },
    Text {
        #[serde(default, skip_serializing_if = "is_default")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "is_default")]
        note: Option<String>,
        rect: Rect,
        text: String,
        font: Font,
        #[serde(alias = "colour")]
        color: Color,
        #[serde(default, skip_serializing_if = "is_default")]
        align: Align,
        #[serde(default, skip_serializing_if = "is_default")]
        wrap: bool,
        #[serde(default, skip_serializing_if = "is_default")]
        shadow: Option<Shadow>,
        #[serde(default, skip_serializing_if = "is_default")]
        relief: Relief,
        /// Degrees, anticlockwise.
        #[serde(default, skip_serializing_if = "is_default")]
        angle: f32,
        /// Translations by language tag.
        #[serde(default, skip_serializing_if = "is_default")]
        lang: BTreeMap<String, String>,
    },
    Image {
        #[serde(default, skip_serializing_if = "is_default")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "is_default")]
        note: Option<String>,
        rect: Rect,
        src: String,
        #[serde(default, skip_serializing_if = "is_default")]
        fit: Fit,
        #[serde(default, skip_serializing_if = "is_default")]
        radius: u32,
        #[serde(default, skip_serializing_if = "is_default")]
        opacity: Option<f32>,
        /// An animated picture plays always, or only under the pointer.
        #[serde(default, skip_serializing_if = "is_default")]
        animate: Animate,
        /// What a screen reader says for it; `""` marks a picture as only
        /// decoration, not to be read (D-95).
        #[serde(default, skip_serializing_if = "is_default")]
        alt: Option<String>,
    },
    /// A video in a box on the screen (D-113): its poster until it plays,
    /// then the video, streamed from one of the board's file libraries,
    /// with a bar to play, pause, seek and mute.
    Video {
        #[serde(default, skip_serializing_if = "is_default")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "is_default")]
        note: Option<String>,
        rect: Rect,
        /// The video: `"library/file name"`, a video in one of the board's
        /// file libraries, by the library's short name (as `Upload` names it). It streams like one played in Files, for
        /// members who may see that library, against their allowance.
        file: String,
        /// The picture shown until it plays (`img/`); a dark box with a
        /// play sign if not given.
        #[serde(default, skip_serializing_if = "is_default")]
        poster: Option<String>,
        /// How the video and the poster fill the box.
        #[serde(default, skip_serializing_if = "is_default")]
        fit: Fit,
        /// Starts by itself when the screen opens.
        #[serde(default, skip_serializing_if = "is_default")]
        autoplay: bool,
        /// Starts again at the end.
        #[serde(default, skip_serializing_if = "is_default")]
        repeat: bool,
        /// Without sound until the member turns it on.
        #[serde(default, skip_serializing_if = "is_default")]
        muted: bool,
        /// Hides the bar (play, pause, seek, sound); a click still plays
        /// and pauses.
        #[serde(default, skip_serializing_if = "is_default")]
        no_controls: bool,
        /// What a screen reader says for it (D-95).
        #[serde(default, skip_serializing_if = "is_default")]
        alt: Option<String>,
    },
    /// An add-on's window, live, in a box on the screen: the member's
    /// window for that add-on while the screen shows (D-119).
    AddOn {
        #[serde(default, skip_serializing_if = "is_default")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "is_default")]
        note: Option<String>,
        rect: Rect,
        /// The add-on, by its name in `addon.toml`.
        name: String,
        /// Handed to the add-on's `open`, as `Plugin(name, args)` does.
        #[serde(default, skip_serializing_if = "is_default")]
        args: String,
    },
    Card {
        #[serde(default, skip_serializing_if = "is_default")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "is_default")]
        note: Option<String>,
        rect: Rect,
        card: String,
    },
    Button {
        #[serde(default, skip_serializing_if = "is_default")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "is_default")]
        note: Option<String>,
        rect: Rect,
        style: ButtonStyle,
        #[serde(default, skip_serializing_if = "is_default")]
        key: Option<Key>,
        #[serde(default, skip_serializing_if = "is_default")]
        tip: String,
        /// What a screen reader says for it (D-95); its caption if empty.
        #[serde(default, skip_serializing_if = "is_default")]
        label: String,
        /// Its place in the Tab order (D-95): lower first; buttons and
        /// fields without one come after, in list order.
        #[serde(default, skip_serializing_if = "is_default")]
        tab: Option<u32>,
        /// A small picture on the button, beside or above its caption.
        #[serde(default, skip_serializing_if = "is_default")]
        icon: Option<Icon>,
        /// Drawn over the button while the mouse is over it.
        #[serde(default, skip_serializing_if = "is_default")]
        on_hover: Option<Highlight>,
        /// Drawn over the button while it is pressed; `on_hover` if not given.
        #[serde(default, skip_serializing_if = "is_default")]
        on_press: Option<Highlight>,
        actions: Vec<Action>,
    },
    Field {
        id: String,
        #[serde(default, skip_serializing_if = "is_default")]
        note: Option<String>,
        rect: Rect,
        kind: FieldKind,
        #[serde(default, skip_serializing_if = "is_default")]
        label: String,
        #[serde(default, skip_serializing_if = "is_default")]
        required: bool,
        /// A regular expression the whole value must match (D-32).
        #[serde(default, skip_serializing_if = "is_default")]
        pattern: Option<String>,
        /// Shown when the pattern does not match.
        #[serde(default, skip_serializing_if = "is_default")]
        hint: String,
        /// What the field holds when the screen opens, with placeholders:
        /// `"{user.location}"`. Never for passwords.
        #[serde(default, skip_serializing_if = "is_default")]
        value: String,
        /// Its place in the Tab order, as for buttons (D-95).
        #[serde(default, skip_serializing_if = "is_default")]
        tab: Option<u32>,
    },
    If {
        when: String,
        then: Vec<Item>,
        #[serde(default, rename = "else", skip_serializing_if = "is_default")]
        otherwise: Vec<Item>,
    },
    Include(String),
    Generated {
        plugin: String,
        #[serde(default, skip_serializing_if = "is_default")]
        args: String,
    },
    Sound {
        #[serde(default, skip_serializing_if = "is_default")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "is_default")]
        note: Option<String>,
        src: String,
        #[serde(default, skip_serializing_if = "is_default")]
        repeat: bool,
    },
}

impl Item {
    /// The item's `id`, if it has one.
    pub fn id(&self) -> Option<&str> {
        match self {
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
            | Item::Sound { id, .. } => id.as_deref(),
            Item::Field { id, .. } => Some(id),
            Item::If { .. } | Item::Include(_) | Item::Generated { .. } => None,
        }
    }

    /// The kind's name as written in RON, for messages.
    pub fn kind(&self) -> &'static str {
        match self {
            Item::Line { .. } => "Line",
            Item::Rect { .. } => "Rect",
            Item::RoundRect { .. } => "RoundRect",
            Item::Ellipse { .. } => "Ellipse",
            Item::Arc { .. } => "Arc",
            Item::Pie { .. } => "Pie",
            Item::Chord { .. } => "Chord",
            Item::Polygon { .. } => "Polygon",
            Item::Bezier { .. } => "Bezier",
            Item::Dots { .. } => "Dots",
            Item::Text { .. } => "Text",
            Item::Image { .. } => "Image",
            Item::Video { .. } => "Video",
            Item::AddOn { .. } => "AddOn",
            Item::Card { .. } => "Card",
            Item::Button { .. } => "Button",
            Item::Field { .. } => "Field",
            Item::If { .. } => "If",
            Item::Include(_) => "Include",
            Item::Generated { .. } => "Generated",
            Item::Sound { .. } => "Sound",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TemplateMode {
    Absolute,
    Minimum,
}

/// What buttons, menu items and timers do (docs/screen-format.md §11).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Action {
    Goto(String),
    Back,
    Forward,
    Home,
    Bookmark,
    Bookmarks,
    Jump,
    Message(String),
    Confirm {
        text: String,
        yes: Vec<Action>,
        #[serde(default, skip_serializing_if = "is_default")]
        no: Vec<Action>,
    },
    Document {
        name: String,
        title: String,
    },
    SetFlag(String),
    ClearFlag(String),
    ToggleFlag(String),
    OpenLibraries {
        #[serde(alias = "conference")]
        forum: String,
        title: String,
    },
    OpenForums {
        #[serde(alias = "conference")]
        forum: String,
        title: String,
    },
    Mail,
    /// Opens mail with a new letter to these handles (comma separated;
    /// placeholders such as `{bbs.admin}` are filled in).
    WriteMail(String),
    /// Who's online (`WhosOnline` before D-83).
    #[serde(alias = "WhoIsOn")]
    WhosOnline,
    /// Asks the admin to chat (`Page` before D-83).
    #[serde(alias = "Page")]
    ChatWithAdmin,
    Download(String),
    Preview(String),
    Plugin {
        name: String,
        #[serde(default, skip_serializing_if = "is_default")]
        args: String,
    },
    Purchase {
        item: String,
        price: i64,
        then: Vec<Action>,
    },
    Chat(String),
    /// Picks a member to ask to chat (`PageUser` before D-83).
    #[serde(alias = "PageUser")]
    ChatWithMember,
    Search,
    /// The About you window: profile fields (accounts.md §2a).
    Profile,
    Transfers,
    Upload(String),
    Callback(String),
    ApplyTemplate {
        id: String,
        mode: TemplateMode,
    },
    PlaySound(String),
    Submit {
        to: String,
    },
    Select {
        id: String,
        on: bool,
    },
    SetText {
        id: String,
        text: String,
    },
    Repaint,
    /// Signs out (`SignOut` before D-83).
    #[serde(alias = "Logoff")]
    SignOut,
    If {
        when: String,
        then: Vec<Action>,
        #[serde(default, rename = "else", skip_serializing_if = "is_default")]
        otherwise: Vec<Action>,
    },
}
