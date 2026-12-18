//! Add-on windows for one session (M7 step 7.2, addons.md §4): opening
//! one with `Plugin`, showing what the add-on draws, handing clicks back to
//! it, and telling it when the window closes.
//!
//! One instance of each add-on serves every member, so what one member
//! does can show in another's window: the add-on draws in any session's
//! window, and that arrives here as a live event.

use super::Session;
use crate::facts::{Table, call_key};
use crate::form::Form;
use std::collections::BTreeSet;
use std::sync::Arc;
use thea_addon::{Capability, Error, Hook, Input, Member, Out, Reply, Visitor};
use thea_expr::Expression;
use thea_proto::msg::{self, CONTROL, SCREEN, ScreenHash, SlotKind, ToTerminal};
use thea_screen::package::Package;
use thea_screen::resolve::{AssetHash, Control, RItem, RKey, Resolution, resolve};
use thea_screen::types::{Action, Screen};
use tracing::{debug, warn};

/// How many of an add-on window's earlier screens still take input.
const EARLIER: usize = 4;

/// The most add-on values, function calls and generated items one screen
/// asks for; past this the rest stay blank.
const MAX_ASKS: usize = 64;
/// How deep includes are followed to find what a screen uses.
const MAX_DEPTH: usize = 8;

/// An add-on's value as expressions hold it.
fn to_expr(v: thea_addon::Value) -> thea_expr::Value {
    match v {
        // One line, no direction marks: an add-on's text can't spill over
        // the items below it or turn the line around (A25).
        thea_addon::Value::Text(t) => thea_expr::Value::Text(thea_addon::manifest::plain(&t, 2000)),
        thea_addon::Value::Number(n) => thea_expr::Value::Int(n),
        thea_addon::Value::YesNo(b) => thea_expr::Value::Bool(b),
    }
}

fn from_expr(v: &thea_expr::Value) -> Option<thea_addon::Value> {
    Some(match v {
        thea_expr::Value::Text(t) => thea_addon::Value::Text(t.clone()),
        thea_expr::Value::Int(n) => thea_addon::Value::Number(*n),
        thea_expr::Value::Bool(b) => thea_addon::Value::YesNo(*b),
        _ => return None,
    })
}

/// Whether a value is of the type declared for it.
fn fits(v: &thea_expr::Value, t: &thea_expr::Type) -> bool {
    matches!(
        (v, t),
        (thea_expr::Value::Text(_), thea_expr::Type::Text)
            | (thea_expr::Value::Int(_), thea_expr::Type::Int)
            | (thea_expr::Value::Bool(_), thea_expr::Type::Bool)
    )
}

/// The first protocol minor version with add-on windows.
const MINOR: u16 = 1;
const TOO_OLD: &str = "This terminal is too old for add-ons. Please update it.";

/// How many screens add-ons may move a member through before the
/// member does something themselves.
const MAX_HOPS: u8 = 3;

/// What an add-on window shows now.
#[derive(Debug)]
pub(super) struct Drawn {
    pub hash: ScreenHash,
    pub res: Resolution,
}

impl Session {
    /// The add-on's session number for this call: its connection.
    fn addon_session(&self) -> Option<u64> {
        self.connection().map(u64::from)
    }

    /// Who asks an add-on for values: before signing in, nobody (session 0).
    fn asker(&self) -> Visitor {
        self.addon_visitor().unwrap_or(Visitor {
            session: 0,
            member: None,
        })
    }

    /// The member as add-ons know members; none for a guest.
    pub(super) fn me_member(&self) -> Option<Member> {
        self.user().filter(|_| !self.guest).map(|u| Member {
            id: u.id,
            username: u.username.clone(),
            admin: u.admin,
        })
    }

    /// Tells the add-ons that listen (M7 step 7.4).
    pub(super) fn happened(&self, e: thea_addon::Event) {
        self.board.addons.event(&self.board, e);
    }

    fn addon_visitor(&self) -> Option<Visitor> {
        let session = self.addon_session()?;
        let member = self.user().filter(|_| !self.guest).map(|u| Member {
            id: u.id,
            username: u.username.clone(),
            admin: u.admin,
        });
        Some(Visitor { session, member })
    }

    /// The channel of this member's window on `addon`, if open.
    fn addon_channel(&self, addon: &str) -> Option<u32> {
        self.slots
            .iter()
            .find(|(_, s)| s.addon.as_deref() == Some(addon))
            .map(|(c, _)| *c)
    }

    /// `Plugin(name, args)`: opens the add-on's window, or brings it
    /// forward when open already (one window per add-on per member).
    pub(super) async fn open_addon(&mut self, name: &str, args: &str) {
        if self.visitor.minor < MINOR {
            return self.message(TOO_OLD);
        }
        if let Some(channel) = self.addon_channel(name) {
            self.out.push((CONTROL, ToTerminal::FocusSlot { channel }));
            return;
        }
        self.start_addon(name, args, false).await;
    }

    /// The add-on boxes of the screen just shown (D-119): a box the new
    /// screen hasn't closes; a window the member has open on an add-on
    /// with a box here moves into it when the member has just `arrived`;
    /// the others open in theirs. An add-on that isn't running leaves its
    /// box empty, without a word.
    pub(super) async fn place_boxes(&mut self, boxes: &[(String, String)], arrived: bool) {
        let gone: Vec<u32> = self
            .slots
            .iter()
            .filter(|(_, s)| s.boxed && !boxes.iter().any(|(n, _)| s.addon.as_deref() == Some(n)))
            .map(|(c, _)| *c)
            .collect();
        for channel in gone {
            self.close_slot(channel);
        }
        for (name, args) in boxes {
            match self.addon_channel(name) {
                Some(channel) => {
                    if arrived
                        && let Some(slot) = self.slots.get_mut(&channel)
                        && !slot.boxed
                    {
                        slot.boxed = true;
                        let place = Some(name.clone());
                        self.out.push((CONTROL, ToTerminal::PlaceSlot { channel, place }));
                    }
                }
                None => self.start_addon(name, args, true).await,
            }
        }
    }

    /// The member takes a boxed add-on out into its own window (D-119): it
    /// stays open when they leave the screen.
    pub(super) fn pop_out(&mut self, channel: u32) {
        if let Some(slot) = self.slots.get_mut(&channel)
            && slot.boxed
        {
            slot.boxed = false;
            self.out
                .push((CONTROL, ToTerminal::PlaceSlot { channel, place: None }));
        }
    }

    /// Opens an add-on's window: in its box on the screen when `boxed`.
    async fn start_addon(&mut self, name: &str, args: &str, boxed: bool) {
        let Some(visitor) = self.addon_visitor() else {
            return;
        };
        let Some(title) = self.board.addons.window_title(name) else {
            if boxed {
                debug!(
                    addon = name,
                    "an add-on box for an add-on that is not running or has no window"
                );
                return;
            }
            warn!(
                addon = name,
                "a Plugin action for an add-on that is not running or has no window"
            );
            return self.message("That is not running on this board just now.");
        };
        let place = boxed.then(|| name.to_string());
        let Some(channel) = self.open_slot_at(SlotKind::AddOn, &title, place) else {
            return;
        };
        if let Some(slot) = self.slots.get_mut(&channel) {
            slot.addon = Some(name.to_string());
        }
        self.board.addons.window(name, visitor.session, true);
        let args = args.to_string();
        let r = self
            .board
            .addons
            .act(&self.board, name, move |i| i.open(&visitor, &args))
            .await;
        let said = match r {
            Some(Ok(())) => return,
            // Signed with its title, so it can't pass for the board (S21).
            Some(Err(Error::Said(why))) => format!("{title}: {}", thea_store::text::plain(&why)),
            // It stopped working on the way: its notice has said so
            // already, and one message is enough (S21).
            _ if self.board.addons.is_broken(name) => {
                self.close_slot(channel);
                return;
            }
            _ => format!("{title} is not working just now. Please try again later."),
        };
        self.close_slot(channel);
        self.message(&said);
    }

    /// The member (or the board) closed an add-on's window: the add-on
    /// hears of it. Also called when the session goes, so it never waits.
    pub(super) fn leave_addon(&self, addon: &str) {
        let Some(session) = self.addon_session() else {
            return;
        };
        self.board.addons.window(addon, session, false);
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let (board, addon) = (self.board.clone(), addon.to_string());
        runtime.spawn(async move {
            let _ = board.addons.act(&board, &addon, move |i| i.close(session)).await;
        });
    }

    /// What add-ons asked for this member's windows (from `deliver`).
    pub(super) async fn addon_news(&mut self) {
        for (addon, out) in std::mem::take(&mut self.addon_news) {
            if let Out::Goto { screen, .. } = &out {
                // screens.navigate: with or without the add-on's window.
                self.addon_goto(&addon, screen).await;
                continue;
            }
            let Some(channel) = self.addon_channel(&addon) else {
                // Closed meanwhile.
                continue;
            };
            match out {
                Out::Show { screen, .. } => self.draw_addon(channel, &addon, screen).await,
                Out::PlaySound { name, .. } => self.addon_sound(&addon, &name),
                Out::Close { .. } => {
                    // The add-on closed it: it knows, so it is not told.
                    if let Some(session) = self.addon_session() {
                        self.board.addons.window(&addon, session, false);
                    }
                    if let Some(slot) = self.slots.get_mut(&channel) {
                        slot.addon = None;
                    }
                    self.close_slot(channel);
                }
                _ => {}
            }
        }
    }

    /// Sends the member to a screen for an add-on (`screens.navigate`):
    /// only once they are signed in and have time left, and never to the
    /// screens of signing in or of running out of time, to a shared part
    /// (`parts/`), or to one that is not there; and at most
    /// [`MAX_HOPS`] times before the member does something themselves, so
    /// a screen whose add-on sends the member to it again cannot trap
    /// them. Refused, it is only logged.
    async fn addon_goto(&mut self, addon: &str, screen: &str) {
        let screen = thea_screen::names::modern_screen(screen);
        let refused = if self.addon_hops >= MAX_HOPS {
            Some("an add-on has moved the member too often without the member doing anything")
        } else if self.user().is_none() {
            Some("the member has not signed in")
        } else if self.clock.out {
            Some("the member is out of time")
        } else if super::OPEN.contains(&screen)
            || screen == super::clock::OUT_OF_TIME
            || screen.starts_with("parts/")
        {
            Some("add-ons may not send members there")
        } else if self.board.screens.load(screen).is_err() {
            Some("there is no such screen")
        } else {
            None
        };
        match refused {
            Some(why) => warn!(addon, screen, "not sent to the screen: {why}"),
            None => {
                self.addon_hops += 1;
                self.goto(screen).await
            }
        }
    }

    /// Shows an add-on's screen (checked when it was drawn) in its window,
    /// resolved for this member like any screen.
    async fn draw_addon(&mut self, channel: u32, addon: &str, source: String) {
        let screen = match thea_screen::package::parse(std::path::Path::new("add-on screen"), &source) {
            Ok(s) => s,
            Err(e) => return warn!(addon, "{e}"),
        };
        // Its own pictures the screen shows (interface 1.1): checked by
        // the item rule, so each is one of its files.
        let mut assets = std::collections::BTreeMap::new();
        if let Some(files) = self.board.addons.files(addon) {
            for src in thea_addon::items::pictures(&screen) {
                if let Some(data) = files.get(src) {
                    assets.insert(src.to_string(), data.to_vec());
                }
            }
        }
        let package = Arc::new(Package {
            screen,
            source,
            assets,
            builder: None,
        });
        let mut table = self.table().await;
        self.addon_facts(&mut table, &package.screen).await;
        let res = resolve(&format!("add-on {addon}"), &package, &table, &self.board.screens);
        let hash = match msg::screen_hash(&res.screen) {
            Ok(h) => h,
            Err(e) => return warn!(addon, "{e}"),
        };
        let Some(slot) = self.slots.get_mut(&channel) else {
            return;
        };
        if slot.drawn.as_ref().is_some_and(|d| d.hash == hash) {
            return;
        }
        let screen = Box::new(res.screen.clone());
        let pictures: Vec<_> = res.assets.iter().map(|(h, d)| (*h, d.clone())).collect();
        if let Some(before) = slot.drawn.replace(Arc::new(Drawn { hash, res })) {
            slot.earlier.push_front(before);
            slot.earlier.truncate(EARLIER);
        }
        self.remember_assets(pictures);
        self.out.push((channel, ToTerminal::ShowScreen { hash, screen }));
    }

    /// Plays one of an add-on's sounds for this member (interface 1.1).
    /// A terminal before protocol 1.2 plays none.
    fn addon_sound(&mut self, addon: &str, name: &str) {
        let Some(data) = self.board.addons.files(addon).and_then(|f| f.get(name).cloned()) else {
            return debug!(addon, name, "PlaySound: no such sound");
        };
        if self.visitor.minor < 2 {
            return;
        }
        let hash = AssetHash::of(&data);
        self.remember_assets(vec![(hash, data)]);
        self.out.push((SCREEN, ToTerminal::PlaySound { hash }));
    }

    /// Sends an add-on window's screen again (a resumed session).
    pub(super) fn redraw_addon(&mut self, channel: u32) {
        if let Some(d) = self.slots.get(&channel).and_then(|s| s.drawn.clone()) {
            let screen = Box::new(d.res.screen.clone());
            self.out
                .push((channel, ToTerminal::ShowScreen { hash: d.hash, screen }));
        }
    }

    /// A button pressed in an add-on's window.
    pub(super) async fn addon_pressed(&mut self, channel: u32, hash: ScreenHash, control: u32) {
        let Some((addon, drawn)) = self.addon_window(channel, hash) else {
            return self.not_on_show(channel, "a press");
        };
        let actions = match drawn.res.controls.get(control as usize) {
            Some(Control::Button { actions }) => actions.clone(),
            _ => {
                return self.hostile(&format!(
                    "press of control {control}, not a button in the add-on's window"
                ));
            }
        };
        self.addon_actions(&addon, actions).await;
    }

    /// A key pressed in an add-on's window: its button's hot key, else
    /// handed to the add-on when it has an `AnyKey` button.
    pub(super) async fn addon_key(&mut self, channel: u32, hash: ScreenHash, key: &str) {
        let Some((addon, drawn)) = self.addon_window(channel, hash) else {
            return self.not_on_show(channel, "a key");
        };
        let mut any = false;
        for item in &drawn.res.screen.items {
            if let RItem::Button {
                control,
                key: Some(k),
                ..
            } = item
            {
                match k {
                    RKey::Key(name) if name.eq_ignore_ascii_case(key) => {
                        if let Some(Control::Button { actions }) = drawn.res.controls.get(*control as usize) {
                            return self.addon_actions(&addon, actions.clone()).await;
                        }
                    }
                    RKey::Any => any = true,
                    _ => {}
                }
            }
        }
        if any {
            self.addon_input(&addon, Input::Key(key.chars().take(32).collect()))
                .await;
        }
    }

    /// The add-on window on `channel` and the screen `hash` names: the
    /// one on show or one just before it.
    fn addon_window(&self, channel: u32, hash: ScreenHash) -> Option<(String, Arc<Drawn>)> {
        let slot = self.slots.get(&channel)?;
        let drawn = slot
            .drawn
            .iter()
            .chain(slot.earlier.iter())
            .find(|d| d.hash == hash)
            .cloned()?;
        Some((slot.addon.clone()?, drawn))
    }

    /// Input for a screen no longer kept: for an add-on window, a click
    /// made long before the window changed (a slow line), so it is let
    /// go; for no add-on window at all, it made no sense.
    fn not_on_show(&mut self, channel: u32, what: &str) {
        if self.slots.get(&channel).is_some_and(|s| s.addon.is_some()) {
            debug!(channel, "{what} on an add-on's screen no longer on show: let go");
        } else {
            self.hostile(&format!("{what} on channel {channel}, not an add-on window"));
        }
    }

    /// A button's actions: only those the add-on item rule lets through
    /// (thea_addon::items) are there to run.
    async fn addon_actions(&mut self, addon: &str, actions: Vec<Action>) {
        for a in actions {
            match a {
                Action::Callback(name) => self.addon_input(addon, Input::Callback(name)).await,
                Action::Goto(name) => return self.addon_goto(addon, &name).await,
                Action::Back => return self.back().await,
                Action::Home => return self.home().await,
                _ => {}
            }
        }
    }

    pub(super) async fn addon_input(&mut self, addon: &str, input: Input) {
        let Some(session) = self.addon_session() else {
            return;
        };
        let r = self
            .board
            .addons
            .act(&self.board, addon, move |i| i.input(session, &input))
            .await;
        if r.is_none() {
            self.message("That is not working just now. Please try again later.");
        }
    }

    // ----- values, generated items and forms (M7 step 7.3) -------------

    /// Asks the add-ons for what `screen` (and the screens it includes)
    /// uses, so resolving it finds the answers in `table`.
    pub(super) async fn addon_facts(&self, table: &mut Table, screen: &Screen) {
        let mut found = thea_screen::uses::uses(screen);
        let mut seen = BTreeSet::new();
        let mut next = std::mem::take(&mut found.includes);
        for _ in 0..MAX_DEPTH {
            let mut deeper = Vec::new();
            for name in next {
                if !seen.insert(name.clone()) {
                    continue;
                }
                if let Ok(p) = self.board.screens.load(&name) {
                    let u = thea_screen::uses::uses(&p.screen);
                    found.conditions.extend(u.conditions);
                    found.placeholders.extend(u.placeholders);
                    found.generated.extend(u.generated);
                    deeper.extend(u.includes);
                }
            }
            next = deeper;
        }
        let mut asks = 0;
        self.addon_answers(table, &found.conditions, &found.placeholders, &mut asks)
            .await;
        for (plugin, args) in found.generated {
            if plugin == crate::facts::QR || table.made.contains_key(&(plugin.clone(), args.clone())) {
                continue;
            }
            let Some(manifest) = self.board.addons.with_hook(&plugin, Hook::Generator) else {
                continue;
            };
            asks += 1;
            if asks > MAX_ASKS {
                break;
            }
            let navigate = manifest.capabilities.contains(&Capability::ScreensNavigate);
            let (visitor, a) = (self.asker(), args.clone());
            let made = self
                .board
                .addons
                .act(&self.board, &plugin, move |i| i.generate(&visitor, &a))
                .await;
            match made {
                Some(Ok(text)) => match thea_addon::items::check_generated(&text, &plugin, navigate) {
                    Ok(items) => {
                        table.made.insert((plugin, args), items);
                    }
                    Err(e) => warn!(addon = %plugin, "its generated items were refused: {e}"),
                },
                Some(Err(e)) => warn!(addon = %plugin, "generating items: {e}"),
                None => {}
            }
        }
    }

    /// Asks the add-ons for the values and function answers these
    /// conditions and placeholders use.
    pub(super) async fn addon_answers(
        &self,
        table: &mut Table,
        conditions: &[String],
        placeholders: &[String],
        asks: &mut usize,
    ) {
        let schema = table.schema.clone();
        if schema.names.is_empty() && schema.functions.is_empty() {
            return;
        }
        let parsed: Vec<Expression> = conditions
            .iter()
            .filter_map(|w| Expression::condition(w, &*schema).ok())
            .collect();
        // Values: one call to each add-on, for all of its names.
        let mut wanted: Vec<String> = placeholders.to_vec();
        wanted.extend(parsed.iter().flat_map(|e| e.names()));
        let mut by_addon: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        for name in wanted {
            if schema.names.contains_key(&name) && !table.values.contains_key(&name) {
                let (root, short) = name.split_once('.').unwrap_or_default();
                let list = by_addon.entry(root.to_string()).or_default();
                if !list.iter().any(|s| s == short) {
                    list.push(short.to_string());
                }
            }
        }
        for (addon, names) in by_addon {
            *asks += names.len();
            if *asks > MAX_ASKS {
                return;
            }
            let visitor = self.asker();
            let got = self
                .board
                .addons
                .act(&self.board, &addon, move |i| {
                    names
                        .into_iter()
                        .map(|n| {
                            let v = i.value(&visitor, &n).ok().flatten();
                            (n, v)
                        })
                        .collect::<Vec<_>>()
                })
                .await
                .unwrap_or_default();
            for (short, v) in got {
                let name = format!("{addon}.{short}");
                let Some(v) = v.map(to_expr) else { continue };
                match schema.names.get(&name) {
                    Some(t) if fits(&v, t) => {
                        table.values.insert(name, v);
                    }
                    _ => warn!(%addon, "{name} gave {v:?}, not the kind its manifest declares"),
                }
            }
        }
        // Functions: arguments first, innermost calls first.
        for e in &parsed {
            for (name, args) in e.calls() {
                let Some((_, returns)) = schema.functions.get(&name) else {
                    continue;
                };
                let Ok(values) = args
                    .iter()
                    .map(|a| thea_expr::eval::eval(a, &*table))
                    .collect::<Result<Vec<_>, _>>()
                else {
                    continue;
                };
                let key = call_key(&name, &values);
                let Some(sent) = values.iter().map(from_expr).collect::<Option<Vec<_>>>() else {
                    continue;
                };
                if table.calls.contains_key(&key) {
                    continue;
                }
                *asks += 1;
                if *asks > MAX_ASKS {
                    return;
                }
                let (addon, short) = name.split_once('.').unwrap_or_default();
                let (visitor, short) = (self.asker(), short.to_string());
                let got = self
                    .board
                    .addons
                    .act(&self.board, addon, move |i| i.function(&visitor, &short, &sent))
                    .await;
                match got.map(|r| r.map(to_expr)) {
                    Some(Ok(v)) if fits(&v, returns) => {
                        table.calls.insert(key, v);
                    }
                    Some(Ok(v)) => warn!(%addon, "{name}() gave {v:?}, not the kind its manifest declares"),
                    Some(Err(e)) => warn!(%addon, "{name}(): {e}"),
                    None => {}
                }
            }
        }
    }

    /// A form sent with `Submit(to: "<add-on>")`.
    pub(super) async fn addon_form(&mut self, addon: &str, form: Form) {
        let mut fields: Vec<(String, String)> =
            form.text.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        fields.extend(
            form.on
                .iter()
                .map(|(k, on)| (k.clone(), if *on { "yes" } else { "no" }.to_string())),
        );
        let visitor = self.asker();
        let r = self
            .board
            .addons
            .act(&self.board, addon, move |i| i.submit(&visitor, &fields))
            .await;
        match r {
            Some(Ok(Reply::Goto(screen))) => self.addon_goto(addon, &screen).await,
            // Shown again first: what the add-on makes for it may have
            // changed (a poll's results, say).
            Some(Ok(Reply::Say(text))) => {
                self.reshow().await;
                // Signed with its title, so it can't pass for the board (S21).
                let title = self
                    .board
                    .addons
                    .title(addon)
                    .unwrap_or_else(|| addon.to_string());
                self.message(&format!("{title}: {}", thea_store::text::plain(&text)));
            }
            // A refusal is shown on the form, with what was typed kept.
            Some(Err(Error::Said(why))) => self.again(&why, &form).await,
            _ => self.message("That is not working just now. Please try again later."),
        }
    }
}
