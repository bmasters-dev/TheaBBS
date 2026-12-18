//! Resolving: from a screen package to what one member sees
//! (docs/protocol.md §7.1).
//!
//! The result has every condition decided, every placeholder filled, one
//! language per text, `Include`s and `Generated` items expanded, every asset
//! replaced by its content hash, and every button, field and menu item
//! replaced by a control number. Actions, timers and names stay on the server
//! in [`Resolution`].

use crate::check::{AssetRef, asset_ref};
use crate::color::{Rgba, parse_color};
use crate::package::Package;
use crate::placeholder::{Caption, Values, caption, fill};
use crate::types::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;
use thea_expr::{Builtin, Env, Expression};

/// How deep `Include`s may nest.
pub const MAX_INCLUDE_DEPTH: usize = 16;

/// BLAKE3 hash of an asset's bytes. Sent as one CBOR byte string.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct AssetHash(#[serde(with = "serde_bytes")] pub [u8; 32]);

impl AssetHash {
    pub fn of(data: &[u8]) -> AssetHash {
        AssetHash(*blake3::hash(data).as_bytes())
    }
}

impl ResolvedScreen {
    /// Whether pressing this control (a button or a menu item) may log
    /// off.
    pub fn leaves(&self, control: u32) -> bool {
        fn in_menu(items: &[RMenuEntry], control: u32) -> bool {
            items.iter().any(|e| match e {
                RMenuEntry::Item {
                    control: c, leaves, ..
                } => *c == control && *leaves,
                RMenuEntry::Submenu { items, .. } => in_menu(items, control),
                RMenuEntry::Separator => false,
            })
        }
        self.items
            .iter()
            .any(|i| matches!(i, RItem::Button { control: c, leaves: true, .. } if *c == control))
            || self.menus.iter().any(|m| in_menu(&m.items, control))
    }

    /// Every asset the screen draws or plays, each once, in first-use order.
    pub fn asset_hashes(&self) -> Vec<AssetHash> {
        let mut out: Vec<AssetHash> = Vec::new();
        let mut add = |h: &AssetHash| {
            if !out.contains(h) {
                out.push(*h);
            }
        };
        for b in [Some(&self.background), self.margin.as_ref()]
            .into_iter()
            .flatten()
        {
            if let RBackground::Image { asset, .. } = b {
                add(asset);
            }
        }
        for item in &self.items {
            match item {
                RItem::Image { asset, .. } | RItem::Sound { asset, .. } => add(asset),
                RItem::Video { poster: Some(p), .. } => add(p),
                RItem::Button {
                    look:
                        RButtonLook::Image {
                            normal,
                            hover,
                            pressed,
                        },
                    icon,
                    ..
                } => {
                    add(normal);
                    hover.iter().chain(pressed).for_each(&mut add);
                    if let Some(i) = icon {
                        add(&i.asset);
                    }
                }
                RItem::Button { icon: Some(i), .. } => add(&i.asset),
                _ => {}
            }
        }
        out
    }
}

impl fmt::Display for AssetHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|b| write!(f, "{b:02x}"))
    }
}

impl fmt::Debug for AssetHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "AssetHash({self})")
    }
}

/// What the resolver asks of the session: placeholder values, and the
/// values and flags conditions are decided with (docs/expressions.md).
pub trait Facts: Values + Env {
    /// The member's language tag, if not the board's default.
    fn language(&self) -> Option<&str> {
        None
    }
    /// Items an add-on generates for `Generated(plugin, args)`.
    fn generate(&self, _plugin: &str, _args: &str) -> Vec<Item> {
        Vec::new()
    }
    /// An image made for this member, named `generated:<name>` by the
    /// items [`Facts::generate`] returns (the set-up QR code, #16).
    fn generated_asset(&self, _name: &str) -> Option<Arc<Vec<u8>>> {
        None
    }
    /// The names conditions may use: the built-in ones, plus what the
    /// board's add-ons declare.
    fn schema(&self) -> &dyn thea_expr::Schema {
        &Builtin
    }
}

/// Decides a condition (docs/expressions.md). One that does not parse, or
/// fails when evaluated (an unknown age compared with `>=`), is false, and
/// the reason comes back for the log.
pub fn decide(when: &str, env: &dyn Env) -> (bool, Option<String>) {
    decide_with(when, env, &Builtin)
}

/// [`decide`], with add-ons' names known too.
pub fn decide_with(when: &str, env: &dyn Env, schema: &dyn thea_expr::Schema) -> (bool, Option<String>) {
    match Expression::condition(when, schema) {
        Ok(e) => {
            let (holds, error) = e.holds(env);
            (holds, error.map(|e| format!("condition {when:?}: {}", e.message)))
        }
        Err(e) => (false, Some(format!("condition {when:?}: {e}"))),
    }
}

/// Where included screens and shared assets come from.
pub trait Library {
    fn screen(&self, name: &str) -> Option<Arc<Package>>;
    fn shared_asset(&self, path: &str) -> Option<Arc<Vec<u8>>>;
}

/// A library with nothing in it.
#[derive(Debug, Default)]
pub struct NoLibrary;

impl Library for NoLibrary {
    fn screen(&self, _: &str) -> Option<Arc<Package>> {
        None
    }
    fn shared_asset(&self, _: &str) -> Option<Arc<Vec<u8>>> {
        None
    }
}

// ---------------------------------------------------------------- resolved form

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolvedScreen {
    pub title: String,
    pub canvas: (u32, u32),
    pub background: RBackground,
    pub margin: Option<RBackground>,
    pub cache: Cache,
    pub transition: Transition,
    pub transition_ms: Option<u32>,
    pub menus: Vec<RMenu>,
    pub items: Vec<RItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum RBackground {
    Solid(Rgba),
    Image {
        asset: AssetHash,
        fit: Fit,
        opacity: f32,
        /// Drawn under the image.
        #[serde(alias = "colour")]
        color: Rgba,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RPen {
    #[serde(alias = "colour")]
    pub color: Rgba,
    pub width: u32,
    pub style: PenStyle,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum RFill {
    None,
    Solid(Rgba),
    Hatch(HatchKind, Rgba, Option<Rgba>),
    Pattern(String, Rgba, Rgba),
    Linear {
        from: Point,
        to: Point,
        stops: Vec<(f32, Rgba)>,
    },
    Radial {
        center: Point,
        radius: i32,
        stops: Vec<(f32, Rgba)>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RShadow {
    pub depth: u32,
    #[serde(alias = "colour")]
    pub color: Rgba,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum RHighlight {
    Glow,
    Darken,
    Outline(Rgba),
    Tint(Rgba),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum RButtonLook {
    Hotspot,
    Raised(Caption),
    Flat(Caption),
    Image {
        normal: AssetHash,
        hover: Option<AssetHash>,
        pressed: Option<AssetHash>,
    },
}

/// A button's icon, resolved: the picture, its size on the screen and
/// where it goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RIcon {
    pub asset: AssetHash,
    pub size: u32,
    pub place: IconPlace,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RKey {
    Any,
    Key(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum RItem {
    Line {
        points: Vec<Point>,
        pen: RPen,
    },
    Rect {
        rect: Rect,
        pen: Option<RPen>,
        fill: RFill,
    },
    RoundRect {
        rect: Rect,
        radius: (i32, i32),
        pen: Option<RPen>,
        fill: RFill,
    },
    Ellipse {
        rect: Rect,
        pen: Option<RPen>,
        fill: RFill,
    },
    Arc {
        rect: Rect,
        start: Point,
        end: Point,
        pen: RPen,
    },
    Pie {
        rect: Rect,
        start: Point,
        end: Point,
        pen: Option<RPen>,
        fill: RFill,
    },
    Chord {
        rect: Rect,
        start: Point,
        end: Point,
        pen: Option<RPen>,
        fill: RFill,
    },
    Polygon {
        points: Vec<Point>,
        winding: bool,
        pen: Option<RPen>,
        fill: RFill,
    },
    Bezier {
        points: Vec<Point>,
        winding: bool,
        pen: Option<RPen>,
        fill: RFill,
    },
    Dots {
        points: Vec<Point>,
        #[serde(alias = "colour")]
        color: Rgba,
    },
    Text {
        rect: Rect,
        text: String,
        font: Font,
        #[serde(alias = "colour")]
        color: Rgba,
        align: Align,
        wrap: bool,
        shadow: Option<RShadow>,
        relief: Relief,
        angle: f32,
    },
    Image {
        rect: Rect,
        asset: AssetHash,
        fit: Fit,
        radius: u32,
        opacity: f32,
        /// What a screen reader says; `""` for decoration, `None` unsaid.
        #[serde(default)]
        alt: Option<String>,
        /// Plays always, or only under the pointer (an animated picture).
        #[serde(default)]
        animate: Animate,
    },
    Card {
        rect: Rect,
        card: String,
    },
    Sound {
        asset: AssetHash,
        repeat: bool,
    },
    /// A video (D-113), from a file library: the terminal asks the board
    /// for it by `library` and `name` when it plays, and streams it as Files
    /// does. `control` is the terminal's own (see [`VIDEO_CONTROLS`]).
    Video {
        control: u32,
        rect: Rect,
        library: String,
        name: String,
        poster: Option<AssetHash>,
        fit: Fit,
        autoplay: bool,
        repeat: bool,
        muted: bool,
        controls: bool,
        #[serde(default)]
        alt: Option<String>,
    },
    /// Protocol 1.5: an add-on's window in a box (D-119). The board opens
    /// it and sends it on a slot channel of its own, placed here
    /// (`PlaceSlot`); until then, or if it isn't running, an empty panel.
    AddOn {
        rect: Rect,
        name: String,
    },
    Button {
        control: u32,
        rect: Rect,
        look: RButtonLook,
        key: Option<RKey>,
        tip: String,
        /// What a screen reader says for it: its label, else its caption.
        #[serde(default)]
        label: String,
        /// Its place in the Tab order, if the screen gives one.
        #[serde(default)]
        tab: Option<u32>,
        /// Its icon, if it has one (and the picture is there).
        #[serde(default)]
        icon: Option<RIcon>,
        on_hover: Option<RHighlight>,
        on_press: Option<RHighlight>,
        /// The button sends the screen's form (`Submit`), so the terminal
        /// sends the field values with the press.
        #[serde(default)]
        submit: bool,
        /// The button may sign out, so the terminal asks first when a
        /// letter or message is still unsent (#59).
        #[serde(default)]
        leaves: bool,
    },
    Field {
        control: u32,
        rect: Rect,
        kind: FieldKind,
        label: String,
        required: bool,
        pattern: Option<String>,
        hint: String,
        /// What it holds when the screen opens (placeholders filled).
        #[serde(default)]
        value: String,
        /// Its place in the Tab order, if the screen gives one.
        #[serde(default)]
        tab: Option<u32>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RMenu {
    pub title: Caption,
    pub items: Vec<RMenuEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum RMenuEntry {
    Item {
        control: u32,
        text: Caption,
        tip: String,
        /// As for buttons: the entry may sign out.
        #[serde(default)]
        leaves: bool,
    },
    Separator,
    Submenu {
        title: Caption,
        items: Vec<RMenuEntry>,
    },
}

/// What a control number stands for, kept on the server.
#[derive(Debug, Clone, PartialEq)]
pub enum Control {
    Button { actions: Vec<Action> },
    MenuItem { actions: Vec<Action> },
    Field { id: String, secret: bool },
}

/// A resolved screen plus what the server keeps for it.
#[derive(Debug, Clone)]
pub struct Resolution {
    pub screen: ResolvedScreen,
    /// Indexed by control number.
    pub controls: Vec<Control>,
    pub timers: Vec<Timer>,
    /// Item ids to positions in `screen.items`, for `Select` and `SetText`.
    pub ids: BTreeMap<String, usize>,
    /// Every asset the screen uses, by hash.
    pub assets: BTreeMap<AssetHash, Arc<Vec<u8>>>,
    /// The sounds its `PlaySound` steps name, by `src`: the server sends
    /// the hash when one runs (#121).
    pub sounds: BTreeMap<String, AssetHash>,
    /// Things that went wrong but did not stop the screen: missing assets,
    /// unknown placeholders, include cycles. The server logs them.
    pub warnings: Vec<String>,
    /// Text items whose placeholders change with time (the clock, minutes
    /// on): position in `screen.items` and the text as written, to fill in
    /// again each minute (#57).
    pub ticking: Vec<(usize, String)>,
    /// The add-on boxes shown (D-119): each add-on's name and the args for
    /// its `open`, in screen order; the board opens them.
    pub boxes: Vec<(String, String)>,
}

/// Resolves a screen for one member.
pub fn resolve(name: &str, pkg: &Arc<Package>, facts: &dyn Facts, library: &dyn Library) -> Resolution {
    let s = &pkg.screen;
    let mut r = Resolver {
        facts,
        library,
        controls: Vec::new(),
        ids: BTreeMap::new(),
        assets: BTreeMap::new(),
        warnings: Vec::new(),
        unknown: Vec::new(),
        includes: vec![name.to_string()],
        items: Vec::new(),
        ticking: Vec::new(),
        generating: 0,
        late: Vec::new(),
        boxes: Vec::new(),
    };
    let background = r
        .background(pkg, &s.background)
        .unwrap_or(RBackground::Solid(Rgba(0, 0, 0, 255)));
    let margin = s.margin.as_ref().and_then(|m| r.background(pkg, m));
    let mut menus = Vec::new();
    r.menu_bar(&s.menus, &mut menus);
    r.items(pkg, &s.items);
    for (id, item) in std::mem::take(&mut r.late) {
        r.push(id.as_deref(), item);
    }
    let mut sounds = BTreeMap::new();
    let mut named = Vec::new();
    for c in &r.controls {
        if let Control::Button { actions } | Control::MenuItem { actions } = c {
            sound_steps(actions, &mut named);
        }
    }
    for t in &s.timers {
        sound_steps(&t.actions, &mut named);
    }
    for src in named {
        if !sounds.contains_key(&src)
            && let Some(h) = r.asset(pkg, &src)
        {
            sounds.insert(src, h);
        }
    }
    let title = r.text(&s.title);
    let mut unknown = std::mem::take(&mut r.unknown);
    unknown.sort();
    unknown.dedup();
    r.warnings.extend(
        unknown
            .into_iter()
            .map(|u| format!("unknown placeholder {{{u}}}")),
    );
    Resolution {
        screen: ResolvedScreen {
            title,
            canvas: s.canvas(),
            background,
            margin,
            cache: s.cache,
            transition: s.transition,
            transition_ms: s.transition_ms,
            menus,
            items: r.items,
        },
        controls: r.controls,
        timers: s.timers.clone(),
        ids: r.ids,
        assets: r.assets,
        sounds,
        warnings: r.warnings,
        ticking: r.ticking,
        boxes: r.boxes,
    }
}

/// Videos' control numbers start here: the terminal handles them itself,
/// and the board's own (buttons, fields, menu items) never come near.
pub const VIDEO_CONTROLS: u32 = 0xFFFF_0000;

/// A `Video` item's `file`, `"library/file name"`, as its two parts; the
/// library's short name holds no `/`.
pub fn video_file(file: &str) -> Option<(&str, &str)> {
    let (library, name) = file.split_once('/')?;
    let (library, name) = (library.trim(), name.trim());
    (!library.is_empty() && !name.is_empty()).then_some((library, name))
}

struct Resolver<'a> {
    facts: &'a dyn Facts,
    library: &'a dyn Library,
    controls: Vec<Control>,
    ids: BTreeMap<String, usize>,
    assets: BTreeMap<AssetHash, Arc<Vec<u8>>>,
    warnings: Vec<String>,
    unknown: Vec<String>,
    includes: Vec<String>,
    items: Vec<RItem>,
    ticking: Vec<(usize, String)>,
    /// Inside a `Generated` item: how deep.
    generating: usize,
    /// Buttons an add-on generated, put after the screen's own items so
    /// the board's buttons win where they overlap (the guide test's A21).
    late: Vec<(Option<String>, RItem)>,
    boxes: Vec<(String, String)>,
}

impl Resolver<'_> {
    fn text(&mut self, s: &str) -> String {
        fill(s, self.facts, &mut self.unknown)
    }

    fn caption(&mut self, s: &str) -> Caption {
        caption(s, self.facts, &mut self.unknown)
    }

    fn highlight(&mut self, h: &Highlight) -> RHighlight {
        match h {
            Highlight::Glow => RHighlight::Glow,
            Highlight::Darken => RHighlight::Darken,
            Highlight::Outline(c) => RHighlight::Outline(self.color(c)),
            Highlight::Tint(c) => RHighlight::Tint(self.color(c)),
        }
    }

    fn color(&mut self, c: &str) -> Rgba {
        parse_color(c).unwrap_or_else(|| {
            self.warnings.push(format!("bad color {c:?}, drawn as black"));
            Rgba(0, 0, 0, 255)
        })
    }

    fn asset(&mut self, pkg: &Package, src: &str) -> Option<AssetHash> {
        let data = match asset_ref(src) {
            AssetRef::Package(path) => pkg.assets.get(path).map(|d| Arc::new(d.clone())),
            AssetRef::Shared(path) => self.library.shared_asset(path),
            AssetRef::Generated(name) => self.facts.generated_asset(name),
        };
        let Some(data) = data else {
            self.warnings.push(format!("missing asset {src:?}"));
            return None;
        };
        let hash = AssetHash::of(&data);
        self.assets.entry(hash).or_insert(data);
        Some(hash)
    }

    fn background(&mut self, pkg: &Package, b: &Background) -> Option<RBackground> {
        Some(match b {
            Background::Solid(c) => RBackground::Solid(self.color(c)),
            Background::Image {
                src,
                fit,
                opacity,
                color,
            } => RBackground::Image {
                asset: self.asset(pkg, src)?,
                fit: *fit,
                opacity: opacity.unwrap_or(1.0).clamp(0.0, 1.0),
                color: color.as_ref().map_or(Rgba(0, 0, 0, 255), |c| self.color(c)),
            },
        })
    }

    fn pen(&mut self, p: &Pen) -> RPen {
        RPen {
            color: self.color(&p.color),
            width: p.width,
            style: p.style,
        }
    }

    fn opt_pen(&mut self, p: &Option<Pen>) -> Option<RPen> {
        p.as_ref().map(|p| self.pen(p))
    }

    fn fill(&mut self, f: &Fill) -> RFill {
        match f {
            Fill::None => RFill::None,
            Fill::Solid(c) => RFill::Solid(self.color(c)),
            Fill::Hatch(k, c, bg) => {
                let c = self.color(c);
                let bg = bg.as_ref().map(|b| self.color(b));
                RFill::Hatch(*k, c, bg)
            }
            Fill::Pattern(n, fg, bg) => {
                let (fg, bg) = (self.color(fg), self.color(bg));
                RFill::Pattern(n.clone(), fg, bg)
            }
            Fill::Gradient(Gradient::Linear { from, to, stops }) => RFill::Linear {
                from: *from,
                to: *to,
                stops: stops.iter().map(|(p, c)| (*p, self.color(c))).collect(),
            },
            Fill::Gradient(Gradient::Radial {
                center,
                radius,
                stops,
            }) => RFill::Radial {
                center: *center,
                radius: *radius,
                stops: stops.iter().map(|(p, c)| (*p, self.color(c))).collect(),
            },
        }
    }

    fn control(&mut self, c: Control) -> u32 {
        self.controls.push(c);
        u32::try_from(self.controls.len() - 1).unwrap_or(u32::MAX)
    }

    fn push(&mut self, id: Option<&str>, item: RItem) {
        if self.generating > 0 && matches!(item, RItem::Button { .. }) {
            self.late.push((id.map(str::to_string), item));
            return;
        }
        if let Some(id) = id {
            self.ids.insert(id.to_string(), self.items.len());
        }
        self.items.push(item);
    }

    fn items(&mut self, pkg: &Package, items: &[Item]) {
        for item in items {
            self.item(pkg, item);
        }
    }

    fn item(&mut self, pkg: &Package, item: &Item) {
        let id = item.id();
        let r = match item {
            Item::Line { points, pen, .. } => RItem::Line {
                points: points.clone(),
                pen: self.pen(pen),
            },
            Item::Rect { rect, pen, fill, .. } => RItem::Rect {
                rect: *rect,
                pen: self.opt_pen(pen),
                fill: self.fill(fill),
            },
            Item::RoundRect {
                rect,
                radius,
                pen,
                fill,
                ..
            } => RItem::RoundRect {
                rect: *rect,
                radius: *radius,
                pen: self.opt_pen(pen),
                fill: self.fill(fill),
            },
            Item::Ellipse { rect, pen, fill, .. } => RItem::Ellipse {
                rect: *rect,
                pen: self.opt_pen(pen),
                fill: self.fill(fill),
            },
            Item::Arc {
                rect,
                start,
                end,
                pen,
                ..
            } => RItem::Arc {
                rect: *rect,
                start: *start,
                end: *end,
                pen: self.pen(pen),
            },
            Item::Pie {
                rect,
                start,
                end,
                pen,
                fill,
                ..
            } => RItem::Pie {
                rect: *rect,
                start: *start,
                end: *end,
                pen: self.opt_pen(pen),
                fill: self.fill(fill),
            },
            Item::Chord {
                rect,
                start,
                end,
                pen,
                fill,
                ..
            } => RItem::Chord {
                rect: *rect,
                start: *start,
                end: *end,
                pen: self.opt_pen(pen),
                fill: self.fill(fill),
            },
            Item::Polygon {
                points,
                winding,
                pen,
                fill,
                ..
            } => RItem::Polygon {
                points: points.clone(),
                winding: *winding,
                pen: self.opt_pen(pen),
                fill: self.fill(fill),
            },
            Item::Bezier {
                points,
                winding,
                pen,
                fill,
                ..
            } => RItem::Bezier {
                points: points.clone(),
                winding: *winding,
                pen: self.opt_pen(pen),
                fill: self.fill(fill),
            },
            Item::Dots { points, color, .. } => RItem::Dots {
                points: points.clone(),
                color: self.color(color),
            },
            Item::Text {
                rect,
                text,
                font,
                color,
                align,
                wrap,
                shadow,
                relief,
                angle,
                lang,
                ..
            } => {
                let chosen = self.facts.language().and_then(|l| lang.get(l)).unwrap_or(text);
                if crate::placeholder::has_ticking(chosen) {
                    // Pushed next, at this position.
                    self.ticking.push((self.items.len(), chosen.clone()));
                }
                RItem::Text {
                    rect: *rect,
                    text: self.text(chosen),
                    font: font.clone(),
                    color: self.color(color),
                    align: *align,
                    wrap: *wrap,
                    shadow: shadow.as_ref().map(|s| RShadow {
                        depth: s.depth,
                        color: self.color(&s.color),
                    }),
                    relief: *relief,
                    angle: *angle,
                }
            }
            Item::Image {
                rect,
                src,
                fit,
                radius,
                opacity,
                alt,
                animate,
                ..
            } => {
                let Some(asset) = self.asset(pkg, src) else { return };
                RItem::Image {
                    rect: *rect,
                    asset,
                    fit: *fit,
                    radius: *radius,
                    opacity: opacity.unwrap_or(1.0).clamp(0.0, 1.0),
                    alt: alt.as_ref().map(|a| self.text(a)),
                    animate: *animate,
                }
            }
            Item::Card { rect, card, .. } => RItem::Card {
                rect: *rect,
                card: card.clone(),
            },
            Item::Video {
                rect,
                file,
                poster,
                fit,
                autoplay,
                repeat,
                muted,
                no_controls,
                alt,
                ..
            } => {
                let Some((library, name)) = video_file(file) else {
                    self.warnings.push(format!("bad video {file:?}"));
                    return;
                };
                let (library, name) = (self.text(library), self.text(name));
                let poster = poster.as_ref().and_then(|p| self.asset(pkg, p));
                RItem::Video {
                    control: VIDEO_CONTROLS.saturating_add(u32::try_from(self.items.len()).unwrap_or(0)),
                    rect: *rect,
                    library,
                    name,
                    poster,
                    fit: *fit,
                    autoplay: *autoplay,
                    repeat: *repeat,
                    muted: *muted,
                    controls: !*no_controls,
                    alt: alt.as_ref().map(|a| self.text(a)),
                }
            }
            Item::AddOn { rect, name, args, .. } => {
                let name = name.trim();
                // Never from an add-on's own items, and one box per add-on.
                if self.generating > 0 || name.is_empty() || self.boxes.iter().any(|(n, _)| n == name) {
                    return;
                }
                self.boxes.push((name.to_string(), args.clone()));
                RItem::AddOn {
                    rect: *rect,
                    name: name.to_string(),
                }
            }
            Item::Sound { src, repeat, .. } => {
                let Some(asset) = self.asset(pkg, src) else { return };
                RItem::Sound {
                    asset,
                    repeat: *repeat,
                }
            }
            Item::Button {
                rect,
                style,
                key,
                tip,
                label,
                tab,
                icon,
                on_hover,
                on_press,
                actions,
                ..
            } => {
                // A missing picture leaves the button without its icon.
                let icon = icon.as_ref().and_then(|i| {
                    Some(RIcon {
                        asset: self.asset(pkg, &i.src)?,
                        size: i.size.clamp(Icon::MIN_SIZE, Icon::MAX_SIZE),
                        place: i.place,
                    })
                });
                let on_hover = on_hover.as_ref().map(|h| self.highlight(h));
                let on_press = on_press.as_ref().map(|h| self.highlight(h));
                let look = match style {
                    ButtonStyle::Hotspot => RButtonLook::Hotspot,
                    ButtonStyle::Raised { caption } => RButtonLook::Raised(self.caption(caption)),
                    ButtonStyle::Flat { caption } => RButtonLook::Flat(self.caption(caption)),
                    ButtonStyle::ImageButton {
                        normal,
                        hover,
                        pressed,
                    } => {
                        let Some(normal) = self.asset(pkg, normal) else {
                            return;
                        };
                        RButtonLook::Image {
                            normal,
                            hover: hover.as_ref().and_then(|h| self.asset(pkg, h)),
                            pressed: pressed.as_ref().and_then(|p| self.asset(pkg, p)),
                        }
                    }
                };
                let key = match key {
                    Some(Key::AnyKey) => Some(RKey::Any),
                    Some(Key::Key(k)) => Some(RKey::Key(k.clone())),
                    None => match &look {
                        RButtonLook::Raised(c) | RButtonLook::Flat(c) => {
                            c.key().map(|k| RKey::Key(k.to_string()))
                        }
                        _ => None,
                    },
                };
                let tip = self.text(tip);
                let label = match (&look, label.is_empty()) {
                    (_, false) => self.text(label),
                    (RButtonLook::Raised(c) | RButtonLook::Flat(c), true) => c.text.clone(),
                    _ => String::new(),
                };
                let control = self.control(Control::Button {
                    actions: actions.clone(),
                });
                RItem::Button {
                    control,
                    rect: *rect,
                    look,
                    key,
                    tip,
                    label,
                    tab: *tab,
                    icon,
                    on_hover,
                    on_press,
                    // A formless handler (the guest button) takes nothing from
                    // the form, so the terminal must not ask for its fields.
                    submit: actions.iter().any(
                        |a| matches!(a, Action::Submit { to } if !crate::FORMLESS.contains(&to.as_str())),
                    ),
                    leaves: may_sign_out(actions),
                }
            }
            Item::Field {
                id,
                rect,
                kind,
                label,
                required,
                pattern,
                hint,
                value,
                tab,
                ..
            } => {
                let value = if matches!(kind, FieldKind::Password) {
                    String::new()
                } else {
                    self.text(value)
                };
                let control = self.control(Control::Field {
                    id: id.clone(),
                    secret: matches!(kind, FieldKind::Password),
                });
                RItem::Field {
                    control,
                    rect: *rect,
                    kind: kind.clone(),
                    label: self.text(label),
                    required: *required,
                    pattern: pattern.clone(),
                    hint: self.text(hint),
                    value,
                    tab: *tab,
                }
            }
            Item::If {
                when,
                then,
                otherwise,
            } => {
                let branch = if self.condition(when) { then } else { otherwise };
                self.items(pkg, branch);
                return;
            }
            Item::Include(name) => {
                self.include(name);
                return;
            }
            Item::Generated { plugin, args } => {
                // Add-on items are checked by the server before they get here
                // (only Callback and, with screens.navigate, Goto/Back/Home).
                let generated = self.facts.generate(plugin, args);
                self.generating += 1;
                self.items(pkg, &generated);
                self.generating -= 1;
                return;
            }
        };
        self.push(id, r);
    }

    fn condition(&mut self, when: &str) -> bool {
        let (holds, error) = decide_with(when, self.facts, self.facts.schema());
        self.warnings.extend(error);
        holds
    }

    fn include(&mut self, name: &str) {
        if self.includes.iter().any(|n| n == name) {
            self.warnings
                .push(format!("Include cycle: {} -> {name}", self.includes.join(" -> ")));
            return;
        }
        if self.includes.len() > MAX_INCLUDE_DEPTH {
            self.warnings
                .push(format!("Includes nested deeper than {MAX_INCLUDE_DEPTH}"));
            return;
        }
        let Some(other) = self.library.screen(name) else {
            self.warnings.push(format!("included screen {name:?} not found"));
            return;
        };
        // Included items use the included screen's own package for assets.
        self.includes.push(name.to_string());
        self.items(&other, &other.screen.items);
        self.includes.pop();
    }

    fn menu_bar(&mut self, entries: &[MenuBarEntry], out: &mut Vec<RMenu>) {
        for e in entries {
            match e {
                MenuBarEntry::Menu { title, items } => {
                    let title = self.caption(title);
                    let mut list = Vec::new();
                    self.menu_entries(items, &mut list);
                    out.push(RMenu { title, items: list });
                }
                MenuBarEntry::If {
                    when,
                    then,
                    otherwise,
                } => {
                    let branch = if self.condition(when) { then } else { otherwise };
                    self.menu_bar(branch, out);
                }
            }
        }
    }

    fn menu_entries(&mut self, entries: &[MenuEntry], out: &mut Vec<RMenuEntry>) {
        for e in entries {
            match e {
                MenuEntry::Item { text, tip, actions } => {
                    let text = self.caption(text);
                    let tip = self.text(tip);
                    let leaves = may_sign_out(actions);
                    let control = self.control(Control::MenuItem {
                        actions: actions.clone(),
                    });
                    out.push(RMenuEntry::Item {
                        control,
                        text,
                        tip,
                        leaves,
                    });
                }
                MenuEntry::Separator => out.push(RMenuEntry::Separator),
                MenuEntry::Submenu { title, items } => {
                    let title = self.caption(title);
                    let mut list = Vec::new();
                    self.menu_entries(items, &mut list);
                    out.push(RMenuEntry::Submenu { title, items: list });
                }
                MenuEntry::If {
                    when,
                    then,
                    otherwise,
                } => {
                    let branch = if self.condition(when) { then } else { otherwise };
                    self.menu_entries(branch, out);
                }
            }
        }
    }
}

/// The sounds `PlaySound` steps name, in any branch.
fn sound_steps(actions: &[Action], out: &mut Vec<String>) {
    for a in actions {
        match a {
            Action::PlaySound(src) => out.push(src.clone()),
            Action::If { then, otherwise, .. } => {
                sound_steps(then, out);
                sound_steps(otherwise, out);
            }
            Action::Confirm { yes, no, .. } => {
                sound_steps(yes, out);
                sound_steps(no, out);
            }
            Action::Purchase { then, .. } => sound_steps(then, out),
            _ => {}
        }
    }
}

/// Whether any branch of these actions signs out.
fn may_sign_out(actions: &[Action]) -> bool {
    actions.iter().any(|a| match a {
        Action::SignOut => true,
        Action::If { then, otherwise, .. } => may_sign_out(then) || may_sign_out(otherwise),
        _ => false,
    })
}
