//! A resolved screen on a canvas: drawing, transitions, the mouse, hot
//! keys and typing into fields. Shared by `thea-view` and `thea-term`.
//! The core here knows no toolkit; `gtk_view` (feature `gtk`) is the GTK4
//! widget.
//!
//! The view knows nothing about where screens come from. Field edits,
//! focus, hover and pressed looks stay local (terminal.md §3: no round
//! trip); presses of buttons and hot keys come back as [`Input`] for the
//! member to act on.

#[cfg(feature = "gtk")]
pub mod gtk_view;
pub mod transition;
pub mod video;

pub use video::{VideoClick, VideoFrame, VideoLook};

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;
use thea_proto::msg::FieldValue;
pub use thea_render::Cursor;
use thea_render::{Frame, Renderer, UiState};
use thea_screen::resolve::{AssetHash, RItem, RKey, RMenu, ResolvedScreen};
use thea_screen::types::{Animate, FieldKind, Transition};
use tiny_skia::Pixmap;

/// A key, as the toolkit reported it. Key names are those buttons use
/// (`screen-format.md` §7.1): `"A"`, `"7"`, `"F1"`, `"Enter"`, `"Space"`,
/// `"Backspace"`, `"Delete"`, `"Tab"`, `"Escape"`, `"ArrowLeft"`, `"Home"`…
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyEvent {
    Press {
        key: String,
        shift: bool,
        alt: bool,
        /// Ctrl (Cmd on a Mac).
        command: bool,
    },
    /// Text typed (a letter's key comes with its text).
    Text(String),
    Paste(String),
}

/// What the member pressed.
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    /// A button, by click or by its hot key.
    Press(u32),
    /// A key no button has, on a screen with an `AnyKey` button (`control`).
    AnyKey { key: String, control: u32 },
    /// A click on a video's box (D-113): the terminal plays it itself.
    Video { control: u32, click: VideoClick },
}

struct Playing {
    kind: Transition,
    from: Pixmap,
    started: Instant,
    ms: u32,
}

pub struct ScreenView {
    renderer: Renderer,
    screen: Option<ResolvedScreen>,
    assets: BTreeMap<AssetHash, Arc<Vec<u8>>>,
    /// Hover, pressed, focus and field values.
    pub state: UiState,
    /// Shown instead of a screen when there is none.
    pub message: Option<String>,
    generation: u64,
    drawn_for: (u64, (u32, u32)),
    frame: Option<Frame>,
    /// The picture last put on screen: where the next transition starts.
    on_screen: Option<Pixmap>,
    transition_due: bool,
    playing: Option<Playing>,
    /// The mouse in canvas units, when it is over the canvas.
    pub mouse: Option<(f32, f32)>,
    /// Animated pictures play (else they show their first frame): off
    /// when the desktop asks for no animations.
    pub animate: bool,
    /// When the screen came up: animated pictures play from then.
    shown_at: Instant,
    /// Videos started on this screen, by control (D-113).
    videos: BTreeMap<u32, video::Shown>,
}

impl std::fmt::Debug for ScreenView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScreenView")
            .field("title", &self.screen.as_ref().map(|s| &s.title))
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

impl ScreenView {
    pub fn new(renderer: Renderer) -> ScreenView {
        ScreenView {
            renderer,
            screen: None,
            assets: BTreeMap::new(),
            state: UiState::default(),
            message: None,
            generation: 0,
            drawn_for: (u64::MAX, (0, 0)),
            frame: None,
            on_screen: None,
            transition_due: false,
            playing: None,
            mouse: None,
            animate: true,
            shown_at: Instant::now(),
            videos: BTreeMap::new(),
        }
    }

    /// Shows a screen. `moved` means another screen (fresh fields, and the
    /// screen's transition plays); otherwise the same screen is redrawn,
    /// keeping what was typed.
    pub fn set(&mut self, screen: ResolvedScreen, assets: BTreeMap<AssetHash, Arc<Vec<u8>>>, moved: bool) {
        if moved {
            self.state = UiState::default();
            self.transition_due = true;
            self.shown_at = Instant::now();
            self.videos.clear();
            // Fields that open with something in them (`value`).
            for i in &screen.items {
                if let RItem::Field {
                    control, kind, value, ..
                } = i
                    && !value.is_empty()
                    && !matches!(kind, FieldKind::Check | FieldKind::Password)
                {
                    self.state.values.insert(*control, value.clone());
                }
            }
        }
        self.screen = Some(screen);
        self.assets = assets;
        self.message = None;
        self.generation += 1;
    }

    /// How the screen's started videos look now (D-113): those not named
    /// show their poster again.
    pub fn set_videos(&mut self, looks: Vec<(u32, VideoLook)>) {
        let mut next = BTreeMap::new();
        for (control, look) in looks {
            let last = self.videos.remove(&control).and_then(|s| s.last);
            next.insert(control, video::Shown { look, last });
        }
        self.videos = next;
    }

    /// No screen: shows `message` (or nothing) instead.
    pub fn clear(&mut self, message: Option<String>) {
        self.videos.clear();
        self.screen = None;
        self.message = message;
        self.state = UiState::default();
        self.generation += 1;
    }

    /// The renderer, for other things drawn with the same fonts (documents).
    pub fn renderer(&mut self) -> &mut Renderer {
        &mut self.renderer
    }

    pub fn screen(&self) -> Option<&ResolvedScreen> {
        self.screen.as_ref()
    }

    /// An asset arrived: drawn at the next frame.
    pub fn add_asset(&mut self, hash: AssetHash, data: Arc<Vec<u8>>) {
        self.assets.insert(hash, data);
        self.generation += 1;
    }

    pub fn has_asset(&self, hash: &AssetHash) -> bool {
        self.assets.contains_key(hash)
    }

    pub fn redraw(&mut self) {
        self.generation += 1;
    }

    // ----- changes from the server (protocol.md §7.2 PatchScreen) -----

    pub fn select(&mut self, control: u32, on: bool) {
        if on {
            self.state.on.insert(control);
        } else {
            self.state.on.remove(&control);
        }
        self.generation += 1;
    }

    pub fn set_text(&mut self, item: usize, text: &str) {
        if let Some(RItem::Text { text: t, .. }) = self.screen.as_mut().and_then(|s| s.items.get_mut(item)) {
            *t = text.to_string();
            self.generation += 1;
        }
    }

    pub fn set_value(&mut self, control: u32, value: &FieldValue) {
        match (self.field_kind(control), value) {
            (Some(FieldKind::Check), FieldValue::On(on)) => self.select(control, *on),
            (Some(k), FieldValue::Text(t)) if k != FieldKind::Check => {
                self.state.values.insert(control, t.clone());
                self.generation += 1;
            }
            _ => {}
        }
    }

    /// Every field's value, for a form.
    pub fn values(&self) -> Vec<(u32, FieldValue)> {
        let Some(s) = &self.screen else { return Vec::new() };
        s.items
            .iter()
            .filter_map(|i| match i {
                RItem::Field {
                    control,
                    kind: FieldKind::Check,
                    ..
                } => Some((*control, FieldValue::On(self.state.on.contains(control)))),
                RItem::Field { control, .. } => Some((
                    *control,
                    FieldValue::Text(self.state.values.get(control).cloned().unwrap_or_default()),
                )),
                _ => None,
            })
            .collect()
    }

    /// What to say of the first required field left empty ("Please fill
    /// in …", or "Please tick …" for a box): the terminal says so before
    /// sending (the server checks again).
    pub fn missing_field(&self) -> Option<String> {
        let s = self.screen.as_ref()?;
        s.items.iter().find_map(|i| match i {
            RItem::Field {
                control,
                kind,
                label,
                required: true,
                ..
            } => {
                let empty = match kind {
                    FieldKind::Check => !self.state.on.contains(control),
                    _ => self.state.values.get(control).is_none_or(|v| v.trim().is_empty()),
                };
                empty.then(|| match kind {
                    FieldKind::Check => format!("Please tick \u{201c}{label}\u{201d}."),
                    _ => format!("Please fill in \u{201c}{label}\u{201d}."),
                })
            }
            _ => None,
        })
    }

    pub fn menus(&self) -> &[RMenu] {
        self.screen.as_ref().map(|s| s.menus.as_slice()).unwrap_or(&[])
    }

    pub fn field_kind(&self, control: u32) -> Option<FieldKind> {
        self.screen.as_ref()?.items.iter().find_map(|i| match i {
            RItem::Field { control: c, kind, .. } if *c == control => Some(kind.clone()),
            _ => None,
        })
    }

    fn tip(&self, control: u32) -> Option<String> {
        self.screen.as_ref()?.items.iter().find_map(|i| match i {
            RItem::Button { control: c, tip, .. } if *c == control && !tip.is_empty() => Some(tip.clone()),
            _ => None,
        })
    }

    /// The screen has a field to type in (not just tick boxes or choices).
    fn has_typing_fields(&self) -> bool {
        self.screen.as_ref().is_some_and(|s| {
            s.items.iter().any(|i| {
                matches!(
                    i,
                    RItem::Field {
                        kind: FieldKind::Text { .. }
                            | FieldKind::MultiLine { .. }
                            | FieldKind::Password
                            | FieldKind::Number { .. },
                        ..
                    }
                )
            })
        })
    }

    /// The button a key presses, and whether it is the `AnyKey` one.
    pub fn key_target(&self, key: &str) -> Option<(u32, bool)> {
        let mut any = None;
        for item in &self.screen.as_ref()?.items {
            if let RItem::Button {
                control,
                key: Some(k),
                ..
            } = item
            {
                match k {
                    RKey::Key(name) if name.eq_ignore_ascii_case(key) => return Some((*control, false)),
                    RKey::Any if any.is_none() => any = Some((*control, true)),
                    _ => {}
                }
            }
        }
        any
    }

    /// Plays a transition from black to the picture on display (`thea-view`'s preview).
    pub fn preview(&mut self, kind: Transition, ms: u32) {
        if let Some(f) = &self.frame
            && let Some(mut from) = Pixmap::new(f.pixmap.width(), f.pixmap.height())
        {
            from.fill(tiny_skia::Color::BLACK);
            self.playing = Some(Playing {
                kind,
                from,
                started: Instant::now(),
                ms,
            });
        }
    }

    // ----- drawing and the mouse ---------------------------------------

    fn draw(&mut self, size: (u32, u32)) {
        let key = (self.generation, size);
        let clock = self.clock();
        let frame_due = self
            .frame
            .as_ref()
            .and_then(|f| f.next_change)
            .is_some_and(|n| clock.is_some_and(|c| c >= n));
        if self.drawn_for == key && !frame_due {
            return;
        }
        self.drawn_for = key;
        let Some(screen) = &self.screen else {
            self.frame = None;
            return;
        };
        self.renderer.set_clock(clock);
        self.frame = self.renderer.render(screen, &self.assets, size, &self.state);
        if std::mem::take(&mut self.transition_due)
            && let Some(from) = self.on_screen.take()
        {
            self.playing = Some(Playing {
                kind: screen.transition,
                from,
                started: Instant::now(),
                ms: screen.transition_ms.unwrap_or(transition::DEFAULT_MS).max(1),
            });
        }
    }

    fn picture(&mut self) -> Option<Pixmap> {
        let frame = self.frame.as_ref()?;
        let Some(p) = &mut self.playing else {
            let mut out = frame.pixmap.clone();
            // Started videos over their posters (D-113).
            for (control, shown) in &mut self.videos {
                if let Some(hit) = frame.hits.iter().find(|h| h.control == *control) {
                    video::draw(&mut out, hit.rect, shown);
                }
            }
            return Some(out);
        };
        // The window changed size mid-way: stretch the old screen to the
        // new size and carry on (#7).
        let (w, h) = (frame.pixmap.width(), frame.pixmap.height());
        if (p.from.width(), p.from.height()) != (w, h)
            && let Some(s) = transition::scaled(&p.from, w, h)
        {
            p.from = s;
        }
        let t = p.started.elapsed().as_secs_f32() * 1000.0 / p.ms as f32;
        if t >= 1.0 {
            self.playing = None;
            return Some(frame.pixmap.clone());
        }
        let mut out = frame.pixmap.clone();
        transition::frame(p.kind, &p.from, &frame.pixmap, t, &mut out);
        Some(out)
    }

    /// The picture for a drawing area of `size` device pixels: drawn again
    /// only when something changed, mid-transition when one plays. `None`
    /// when there is no screen (show [`ScreenView::message`] instead).
    pub fn picture_for(&mut self, size: (u32, u32)) -> Option<Pixmap> {
        self.draw(size);
        self.screen.as_ref()?;
        let pic = self.picture()?;
        if self.playing.is_none() {
            self.on_screen = Some(pic.clone());
        }
        Some(pic)
    }

    /// The clock animated pictures play by: ms since the screen came up,
    /// when they play.
    fn clock(&self) -> Option<u64> {
        self.animate.then(|| self.shown_at.elapsed().as_millis() as u64)
    }

    /// How long until an animated picture on screen shows its next frame:
    /// draw again then.
    pub fn next_frame_in(&self) -> Option<std::time::Duration> {
        let next = self.frame.as_ref()?.next_change?;
        let now = self.clock()?;
        Some(std::time::Duration::from_millis(next.saturating_sub(now)))
    }

    /// A transition or a video is playing, or a paused video has a new
    /// picture: draw again at the next frame.
    pub fn animating(&self) -> bool {
        self.playing.is_some()
            || self
                .videos
                .values()
                .any(|s| s.look.playing || s.look.frame.lock().is_ok_and(|f| f.is_some()))
    }

    /// The pointer moved, or a button went down or up: `at` in device
    /// pixels of the drawing area (`None` when it left). Updates hover and
    /// pressed looks; the pointer shape to show, if over a control.
    pub fn pointer(&mut self, at: Option<(f32, f32)>, down: bool) -> Option<Cursor> {
        let frame = self.frame.as_ref()?;
        self.mouse = at.and_then(|(x, y)| {
            let c = frame.canvas;
            let inside = x >= c.left() && x < c.right() && y >= c.top() && y < c.bottom();
            inside.then(|| ((x - c.left()) / frame.scale, (y - c.top()) / frame.scale))
        });
        // A picture that plays only under the pointer: the top one there.
        let over = self.mouse.and_then(|(x, y)| {
            let items = &self.screen.as_ref()?.items;
            items.iter().enumerate().rev().find_map(|(i, item)| match item {
                RItem::Image {
                    rect,
                    animate: Animate::Hover,
                    ..
                } if x >= rect.0 as f32
                    && y >= rect.1 as f32
                    && x < (rect.0 + rect.2) as f32
                    && y < (rect.1 + rect.3) as f32 =>
                {
                    Some(i)
                }
                _ => None,
            })
        });
        if self.state.hover_picture.map(|(i, _)| i) != over {
            let now = self.clock().unwrap_or(0);
            self.state.hover_picture = over.map(|i| (i, now));
            self.generation += 1;
        }
        let hit = at.and_then(|(x, y)| frame.hit_at(x, y).copied());
        let (hover, pressed) = (hit.map(|h| h.control), hit.filter(|_| down).map(|h| h.control));
        if self.state.hover != hover || self.state.pressed != pressed {
            self.state.hover = hover;
            self.state.pressed = pressed;
            self.generation += 1;
        }
        hit.map(|h| h.cursor)
    }

    /// A click at `at` (device pixels): a button press, a field focused or
    /// changed, or (off every control) the focus dropped.
    pub fn click_at(&mut self, at: (f32, f32)) -> Vec<Input> {
        let hit = self.frame.as_ref().and_then(|f| f.hit_at(at.0, at.1).copied());
        match hit {
            Some(h) if h.control >= thea_screen::resolve::VIDEO_CONTROLS => vec![Input::Video {
                control: h.control,
                click: video::click(h.rect, at, self.videos.get(&h.control)),
            }],
            Some(h) => self.click(h.control).into_iter().collect(),
            None => {
                if self.state.focus.take().is_some() {
                    self.generation += 1;
                }
                Vec::new()
            }
        }
    }

    /// The tip of the control under `at` (device pixels), if it has one.
    pub fn tip_at(&self, at: (f32, f32)) -> Option<String> {
        let hit = self.frame.as_ref()?.hit_at(at.0, at.1)?;
        self.tip(hit.control)
    }

    /// A click on a control: fields change here, buttons go to the member.
    fn click(&mut self, control: u32) -> Option<Input> {
        match self.field_kind(control) {
            Some(FieldKind::Check) => {
                if !self.state.on.remove(&control) {
                    self.state.on.insert(control);
                }
                self.state.focus = Some(control);
                self.generation += 1;
                None
            }
            Some(FieldKind::Choice(options)) if !options.is_empty() => {
                let now = self.state.values.get(&control).cloned().unwrap_or_default();
                let next = options
                    .iter()
                    .position(|o| *o == now)
                    .map_or(0, |i| (i + 1) % options.len());
                self.state.values.insert(control, options[next].clone());
                self.state.focus = Some(control);
                self.generation += 1;
                None
            }
            Some(_) => {
                self.state.focus = Some(control);
                self.state.selected_all = None;
                self.generation += 1;
                None
            }
            None => Some(Input::Press(control)),
        }
    }

    // ----- the keyboard ------------------------------------------------

    /// Keys for the screen: typing into the focused field, Tab and Escape,
    /// and hot keys. Keys with Alt or Ctrl/Cmd are left to the member
    /// (except Ctrl+A in a field). Call after the click of the same moment,
    /// so a click that focuses a field comes before the typing.
    pub fn key_events(&mut self, events: &[KeyEvent]) -> Vec<Input> {
        let mut out = Vec::new();
        let focused_field = self.state.focus.filter(|c| self.field_kind(*c).is_some());
        // On a screen with boxes to type in, a letter missed by the box
        // must not press a button (T15): there a caption's letter is
        // Alt+letter, as in a dialog.
        let typing_screen = self.has_typing_fields();
        for e in events {
            let KeyEvent::Press {
                key,
                shift,
                alt,
                command,
            } = e
            else {
                continue;
            };
            let letter = key.chars().count() == 1;
            if *command {
                continue;
            }
            if *alt {
                if typing_screen
                    && letter
                    && let Some((c, false)) = self.key_target(key)
                {
                    out.extend(self.click(c));
                }
                continue;
            }
            if typing_screen && letter && focused_field.is_none() {
                continue;
            }
            match key.as_str() {
                "Escape" => {
                    self.state.focus = None;
                    self.generation += 1;
                }
                "Tab" => self.next_control(*shift),
                "Space" | "Enter" if focused_field.is_none() && self.state.focus.is_some() => {
                    if let Some(c) = self.state.focus {
                        out.extend(self.click(c));
                    }
                }
                "Space"
                    if matches!(
                        focused_field.and_then(|c| self.field_kind(c)),
                        Some(FieldKind::Check)
                    ) =>
                {
                    if let Some(c) = focused_field {
                        self.click(c);
                    }
                }
                // Enter in a one-line field sends the form, as if its first
                // submit button were pressed (Sign in on the sign-in screen).
                "Enter"
                    if focused_field.is_some_and(|c| {
                        !matches!(
                            self.field_kind(c),
                            Some(FieldKind::MultiLine { .. } | FieldKind::Check)
                        )
                    }) =>
                {
                    if let Some(c) = self.first_submit() {
                        out.extend(self.click(c));
                    }
                }
                _ if focused_field.is_some() => {}
                name => match self.key_target(name) {
                    Some((c, false)) => out.extend(self.click(c)),
                    Some((control, true)) => out.push(Input::AnyKey {
                        key: name.to_string(),
                        control,
                    }),
                    None => {}
                },
            }
        }
        if let Some(c) = focused_field {
            self.type_into(c, events);
        }
        out
    }

    fn type_into(&mut self, control: u32, events: &[KeyEvent]) {
        let kind = self.field_kind(control);
        let max = match &kind {
            Some(FieldKind::Text { max } | FieldKind::MultiLine { max }) => *max as usize,
            Some(FieldKind::Password) => 1024,
            Some(FieldKind::Number { .. }) => 20,
            _ => return,
        };
        let multi = matches!(kind, Some(FieldKind::MultiLine { .. }));
        let was_all = self.state.selected_all == Some(control);
        let mut all = was_all;
        let value = self.state.values.entry(control).or_default();
        let before = value.clone();
        for e in events {
            let press = match e {
                KeyEvent::Press { key, command, .. } => Some((key.as_str(), *command)),
                _ => None,
            };
            // With the whole text selected (Ctrl+A), what is typed or
            // pasted replaces it and Backspace or Delete clears it.
            let replaces = matches!(e, KeyEvent::Text(_) | KeyEvent::Paste(_))
                || matches!(press, Some(("Backspace" | "Delete", _)));
            if all && replaces {
                value.clear();
                all = false;
                if !matches!(e, KeyEvent::Text(_) | KeyEvent::Paste(_)) {
                    continue;
                }
            }
            match press {
                Some(("A", true)) => all = !value.is_empty(),
                // Moving (there is no caret to move) drops the selection;
                // a letter's key comes with its text, which replaces it.
                Some((
                    "ArrowLeft" | "ArrowRight" | "ArrowUp" | "ArrowDown" | "Home" | "End" | "Escape" | "Tab",
                    _,
                )) => all = false,
                _ => {}
            }
            match e {
                KeyEvent::Text(t) => {
                    for ch in t.chars().filter(|c| !c.is_control()) {
                        if value.chars().count() < max {
                            value.push(ch);
                        }
                    }
                }
                KeyEvent::Paste(t) => {
                    for ch in t.chars().filter(|c| !c.is_control() || (multi && *c == '\n')) {
                        if value.chars().count() < max {
                            value.push(ch);
                        }
                    }
                }
                KeyEvent::Press {
                    key, command: false, ..
                } if key == "Backspace" => {
                    value.pop();
                }
                KeyEvent::Press {
                    key, command: false, ..
                } if key == "Enter" && multi && value.chars().count() < max => value.push('\n'),
                _ => {}
            }
        }
        let changed = *value != before;
        self.state.selected_all = all.then_some(control);
        if changed || all != was_all {
            self.generation += 1;
        }
    }

    /// Tab or Shift+Tab, taken by the program before the toolkit's own
    /// focus moving sees it (which would leave the screen).
    pub fn tab(&mut self, backwards: bool) {
        self.next_control(backwards);
    }

    /// The first button that sends the form, in screen order.
    fn first_submit(&self) -> Option<u32> {
        let s = self.screen.as_ref()?;
        s.items
            .iter()
            .filter_map(|i| match i {
                RItem::Button {
                    control,
                    submit: true,
                    ..
                } => Some(*control),
                _ => None,
            })
            .min()
    }

    /// Tab moves between fields and buttons: those the screen gives a
    /// place in the Tab order first, by it (D-95), then the rest in screen
    /// order.
    fn next_control(&mut self, backwards: bool) {
        let Some(s) = &self.screen else { return };
        let mut order: Vec<(u32, u32)> = s
            .items
            .iter()
            .filter_map(|i| match i {
                RItem::Button { control, tab, .. } | RItem::Field { control, tab, .. } => {
                    Some((tab.unwrap_or(u32::MAX), *control))
                }
                _ => None,
            })
            .collect();
        order.sort_unstable();
        let controls: Vec<u32> = order.into_iter().map(|(_, c)| c).collect();
        if controls.is_empty() {
            return;
        }
        let n = controls.len();
        let at = self
            .state
            .focus
            .and_then(|f| controls.iter().position(|c| *c == f));
        let next = match (at, backwards) {
            (None, false) => 0,
            (None, true) => n - 1,
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
        };
        self.state.focus = Some(controls[next]);
        self.state.selected_all = None;
        self.generation += 1;
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use thea_render::fonts::Fonts;
    use thea_screen::color::Rgba;
    use thea_screen::resolve::RBackground;

    fn view_with_a_field() -> ScreenView {
        let mut v = ScreenView::new(Renderer::new(Fonts::bundled().unwrap()));
        let screen = ResolvedScreen {
            title: String::new(),
            canvas: (640, 480),
            background: RBackground::Solid(Rgba(0, 0, 0, 255)),
            margin: None,
            cache: Default::default(),
            transition: Default::default(),
            transition_ms: None,
            menus: Vec::new(),
            items: vec![RItem::Field {
                control: 0,
                rect: (0, 0, 200, 30),
                kind: FieldKind::Text { max: 40 },
                label: "Username".into(),
                required: false,
                pattern: None,
                hint: String::new(),
                value: String::new(),
                tab: None,
            }],
        };
        v.set(screen, BTreeMap::new(), true);
        v.state.focus = Some(0);
        v
    }

    fn key(key: &str, command: bool) -> KeyEvent {
        KeyEvent::Press {
            key: key.into(),
            shift: false,
            alt: false,
            command,
        }
    }

    fn text(t: &str) -> KeyEvent {
        KeyEvent::Text(t.into())
    }

    fn typed(v: &ScreenView) -> String {
        v.state.values.get(&0).cloned().unwrap_or_default()
    }

    #[test]
    fn tab_follows_the_screens_tab_order_then_the_list() {
        let mut v = view_with_a_field();
        let field = |control, tab| RItem::Field {
            control,
            rect: (0, 0, 200, 30),
            kind: FieldKind::Text { max: 40 },
            label: String::new(),
            required: false,
            pattern: None,
            hint: String::new(),
            value: String::new(),
            tab,
        };
        let mut screen = v.screen.clone().unwrap();
        // In the list: 0, 1, 2; in the Tab order: 2, then 0, then 1 (no place).
        screen.items = vec![field(0, Some(5)), field(1, None), field(2, Some(1))];
        v.set(screen, BTreeMap::new(), true);
        v.state.focus = None;
        let mut seen = Vec::new();
        for _ in 0..4 {
            v.next_control(false);
            seen.push(v.state.focus.unwrap());
        }
        assert_eq!(seen, [2, 0, 1, 2]);
        v.next_control(true);
        assert_eq!(v.state.focus, Some(1));
    }

    #[test]
    fn a_letter_missed_by_the_field_presses_no_button() {
        let mut v = view_with_a_field();
        let mut screen = v.screen.clone().unwrap();
        screen.items.push(RItem::Button {
            control: 1,
            rect: (0, 100, 200, 30),
            look: thea_screen::resolve::RButtonLook::Flat(thea_screen::placeholder::Caption {
                text: "New member".into(),
                underline: Some(0),
            }),
            key: Some(thea_screen::resolve::RKey::Key("N".into())),
            tip: String::new(),
            label: String::new(),
            tab: None,
            icon: None,
            on_hover: None,
            on_press: None,
            submit: false,
            leaves: false,
        });
        v.set(screen, BTreeMap::new(), true);
        v.state.focus = None;
        assert!(v.key_events(&[key("n", false)]).is_empty());
        let alt = KeyEvent::Press {
            key: "n".into(),
            shift: false,
            alt: true,
            command: false,
        };
        assert!(matches!(v.key_events(&[alt])[..], [Input::Press(1)]));
    }

    #[test]
    fn ctrl_a_selects_the_field_so_typing_replaces_it() {
        let mut v = view_with_a_field();
        v.type_into(0, &[text("Sam")]);
        assert_eq!(typed(&v), "Sam");
        v.type_into(0, &[key("A", true)]);
        assert_eq!(v.state.selected_all, Some(0));
        // A letter comes as its key and its text: the text replaces all.
        v.type_into(0, &[key("P", false), text("P")]);
        assert_eq!(typed(&v), "P");
        assert_eq!(v.state.selected_all, None);
        v.type_into(0, &[text("at")]);
        assert_eq!(typed(&v), "Pat");

        // Backspace clears a selected field; an arrow key drops the selection.
        v.type_into(0, &[key("A", true), key("Backspace", false)]);
        assert_eq!(typed(&v), "");
        v.type_into(0, &[text("Ann")]);
        v.type_into(0, &[key("A", true), key("ArrowRight", false)]);
        assert_eq!(v.state.selected_all, None);
        v.type_into(0, &[text("e")]);
        assert_eq!(typed(&v), "Anne");
        // An empty field has nothing to select.
        let mut empty = view_with_a_field();
        empty.type_into(0, &[key("A", true)]);
        assert_eq!(empty.state.selected_all, None);
    }
}
