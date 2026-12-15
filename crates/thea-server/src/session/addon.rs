//! Add-on windows for one session (M7 step 7.2, addons.md §4): opening
//! one with `Plugin`, showing what the add-on draws, handing clicks back to
//! it, and telling it when the window closes.
//!
//! One instance of each add-on serves every caller, so what one caller
//! does can show in another's window: the add-on draws in any session's
//! window, and that arrives here as a live event.

use super::Session;
use std::sync::Arc;
use thea_addon::{Caller, Error, Input, Member, Out};
use thea_proto::msg::{self, CONTROL, ScreenHash, SlotKind, ToTerminal};
use thea_screen::package::Package;
use thea_screen::resolve::{Control, RItem, RKey, Resolution, resolve};
use thea_screen::types::Action;
use tracing::warn;

/// The first protocol minor version with add-on windows.
const MINOR: u16 = 1;
const TOO_OLD: &str = "This terminal is too old for add-ons. Please update it.";

/// What an add-on window shows now.
#[derive(Debug)]
pub(super) struct Drawn {
    pub hash: ScreenHash,
    pub res: Resolution,
}

impl Session {
    /// The add-on's session number for this call: its node.
    fn addon_session(&self) -> Option<u64> {
        self.node().map(u64::from)
    }

    fn addon_caller(&self) -> Option<Caller> {
        let session = self.addon_session()?;
        let member = self.user().filter(|_| !self.guest).map(|u| Member {
            id: u.id,
            handle: u.handle.clone(),
            sysop: u.sysop,
        });
        Some(Caller { session, member })
    }

    /// The channel of this caller's window on `addon`, if open.
    fn addon_channel(&self, addon: &str) -> Option<u32> {
        self.slots
            .iter()
            .find(|(_, s)| s.addon.as_deref() == Some(addon))
            .map(|(c, _)| *c)
    }

    /// `Plugin(name, args)`: opens the add-on's window, or brings it
    /// forward when open already (one window per add-on per caller).
    pub(super) async fn open_addon(&mut self, name: &str, args: &str) {
        if self.caller.minor < MINOR {
            return self.message(TOO_OLD);
        }
        if let Some(channel) = self.addon_channel(name) {
            self.out.push((CONTROL, ToTerminal::FocusSlot { channel }));
            return;
        }
        let Some(caller) = self.addon_caller() else { return };
        let Some(title) = self.board.addons.window_title(name) else {
            warn!(
                addon = name,
                "a Plugin action for an add-on that is not running or has no window"
            );
            return self.message("That is not running on this board just now.");
        };
        let Some(channel) = self.open_slot(SlotKind::AddOn, &title) else {
            return;
        };
        if let Some(slot) = self.slots.get_mut(&channel) {
            slot.addon = Some(name.to_string());
        }
        self.board.addons.window(name, caller.session, true);
        let args = args.to_string();
        let r = self
            .board
            .addons
            .act(&self.board, name, move |i| i.open(&caller, &args))
            .await;
        let said = match r {
            Some(Ok(())) => return,
            Some(Err(Error::Said(why))) => why,
            _ => format!("{title} is not working just now. Please try again later."),
        };
        self.close_slot(channel);
        self.message(&said);
    }

    /// The caller (or the board) closed an add-on's window: the add-on
    /// hears of it. Also called when the session goes, so it never waits.
    pub(super) fn leave_addon(&self, addon: &str) {
        let Some(session) = self.addon_session() else {
            return;
        };
        self.board.addons.window(addon, session, false);
        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let (board, addon) = (self.board.clone(), addon.to_string());
        handle.spawn(async move {
            let _ = board.addons.act(&board, &addon, move |i| i.close(session)).await;
        });
    }

    /// What add-ons asked for this caller's windows (from `deliver`).
    pub(super) async fn addon_news(&mut self) {
        for (addon, out) in std::mem::take(&mut self.addon_news) {
            let Some(channel) = self.addon_channel(&addon) else {
                // Closed meanwhile.
                continue;
            };
            match out {
                Out::Show { screen, .. } => self.draw_addon(channel, &addon, screen).await,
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
                Out::Goto { screen, .. } => self.goto(&screen).await,
                _ => {}
            }
        }
    }

    /// Shows an add-on's screen (checked when it was drawn) in its window,
    /// resolved for this caller like any screen.
    async fn draw_addon(&mut self, channel: u32, addon: &str, source: String) {
        let screen = match thea_screen::package::parse(std::path::Path::new("add-on screen"), &source) {
            Ok(s) => s,
            Err(e) => return warn!(addon, "{e}"),
        };
        let package = Arc::new(Package {
            screen,
            source,
            assets: Default::default(),
        });
        let table = self.table().await;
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
        slot.drawn = Some(Arc::new(Drawn { hash, res }));
        self.out.push((channel, ToTerminal::ShowScreen { hash, screen }));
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
            return self.hostile(&format!("a press on channel {channel}, not a window on show"));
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
            return self.hostile(&format!("a key on channel {channel}, not a window on show"));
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

    fn addon_window(&self, channel: u32, hash: ScreenHash) -> Option<(String, Arc<Drawn>)> {
        let slot = self.slots.get(&channel)?;
        let drawn = slot.drawn.clone().filter(|d| d.hash == hash)?;
        Some((slot.addon.clone()?, drawn))
    }

    /// A button's actions: only those the add-on item rule lets through
    /// (thea_addon::items) are there to run.
    async fn addon_actions(&mut self, addon: &str, actions: Vec<Action>) {
        for a in actions {
            match a {
                Action::Callback(name) => self.addon_input(addon, Input::Callback(name)).await,
                Action::Goto(name) => return self.goto(&name).await,
                Action::Back => return self.back().await,
                Action::Home => return self.home().await,
                _ => {}
            }
        }
    }

    async fn addon_input(&mut self, addon: &str, input: Input) {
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
}
