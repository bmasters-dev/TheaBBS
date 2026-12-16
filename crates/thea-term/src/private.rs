//! Private chat windows (M4 step 4.9, e2e.md §5): one member to one
//! other, sealed end to end. The board only passes the sealed lines along;
//! the history is kept on this computer, sealed to the member's own keys.

use crate::chat::SpellLine;
use crate::editor::Env;
use crate::gtk_ui::Here;
use crate::keys::Keys;
use gtk::prelude::*;
use gtk4 as gtk;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::PathBuf;
use thea_e2e::PublicKeys;
use thea_e2e::private::{Answerer, Talk, Wire};
use thea_proto::chat::{ChatLine, LineKind, PrivateAsk, PrivateNews};

/// Lines kept, on screen and in the history file.
const KEEP: usize = 1000;

/// What one sealed line says.
#[derive(Debug, Serialize, Deserialize)]
struct Said {
    action: bool,
    text: String,
}

/// Where the handshake is.
#[derive(Debug, Default)]
enum Step {
    /// Waiting for the board's `Start`, or for the member's own keys.
    #[default]
    Starting,
    /// The pager, waiting for the other member's offer.
    WaitingOffer(PublicKeys),
    /// The answerer, waiting for the pager to open the chat.
    Offered(Box<Answerer>, PublicKeys),
    Talking(Box<Talk>),
    Failed(String),
}

#[derive(Debug, Default)]
pub struct PrivateWin {
    peer: String,
    step: Step,
    /// News not yet acted on (it waits while the member's keys are locked).
    inbox: VecDeque<PrivateNews>,
    lines: Vec<ChatLine>,
    history: Option<PathBuf>,
    left: bool,
    input: SpellLine,
    stick: bool,
    /// The member pressed Send or Enter: sealed at the next tick, which
    /// has the keys.
    send_now: bool,
    /// What the window asks the board, sent after drawing.
    pub outbox: Vec<PrivateAsk>,
}

fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

fn note(text: impl Into<String>) -> ChatLine {
    ChatLine {
        at: now(),
        from: String::new(),
        kind: LineKind::Board,
        text: text.into(),
    }
}

impl PrivateWin {
    pub fn news(&mut self, n: PrivateNews) {
        self.inbox.push_back(n);
    }

    /// Acts on waiting news, now that keys may be open.
    fn work(&mut self, keys: Option<&mut Keys>) {
        let Some(keys) = keys else { return };
        if keys.id.is_none() {
            return;
        }
        while let Some(n) = self.inbox.pop_front() {
            match n {
                PrivateNews::Start {
                    peer,
                    requester,
                    peer_keys,
                } => self.start(keys, peer, requester, peer_keys),
                PrivateNews::Relay(bytes) => self.relayed(keys, &bytes),
                PrivateNews::Left => {
                    self.left = true;
                    self.lines.push(note(format!("{} left the chat.", self.peer)));
                }
            }
            self.stick = true;
        }
    }

    fn start(
        &mut self,
        keys: &mut Keys,
        peer: String,
        requester: bool,
        board_keys: Option<thea_proto::keys::PublicKeys>,
    ) {
        self.peer = peer.clone();
        let file = keys.history_file(&peer);
        if let (Ok(sealed), Some(me)) = (std::fs::read(&file), &keys.id)
            && let Ok(plain) = thea_e2e::open_own(&sealed, me)
            && let Ok(old) = ciborium::from_reader::<Vec<ChatLine>, _>(plain.as_slice())
            // A chat that never got going is kept with no lines: nothing
            // to show above.
            && !old.is_empty()
            && self.lines.is_empty()
        {
            self.lines = old;
            self.lines
                .push(note("Earlier lines are above, kept only on this computer."));
        }
        self.history = Some(file);
        if keys.contact(&peer).is_none() {
            keys.keys(vec![(peer.clone(), board_keys)]);
        }
        if keys.is_changed(&peer) {
            return self.fail(format!(
                "{peer}'s keys have changed since you last talked. Compare safety numbers \
                 in the Keys window before chatting."
            ));
        }
        let Some(their) = keys.contact(&peer) else {
            return self.fail(format!("{peer} has no keys for private messages yet."));
        };
        let Some(me) = &keys.id else { return };
        if requester {
            self.step = Step::WaitingOffer(their);
        } else {
            let (answerer, offer) = Answerer::new(me);
            self.step = Step::Offered(Box::new(answerer), their);
            self.send(&Wire::Offer(offer));
        }
        self.lines.push(note(format!("Connecting to {peer}…")));
    }

    fn relayed(&mut self, keys: &Keys, bytes: &[u8]) {
        let Some(me) = &keys.id else { return };
        let Ok(wire) = Wire::from_bytes(bytes) else {
            return self.fail("Something unreadable came from the board.".into());
        };
        let broken = || {
            "The secure connection could not be made. Someone may be in the middle; \
             compare safety numbers in the Keys window."
                .to_string()
        };
        match (std::mem::take(&mut self.step), wire) {
            (Step::WaitingOffer(their), Wire::Offer(offer)) => {
                match thea_e2e::private::start(me, &offer, &their) {
                    Ok((talk, open)) => {
                        self.step = Step::Talking(Box::new(talk));
                        self.send(&Wire::Open(open));
                        self.connected();
                    }
                    Err(_) => self.fail(broken()),
                }
            }
            (Step::Offered(answerer, their), Wire::Open(open)) => match answerer.accept(&open, &their) {
                Ok(talk) => {
                    self.step = Step::Talking(Box::new(talk));
                    self.connected();
                }
                Err(_) => self.fail(broken()),
            },
            (Step::Talking(mut talk), Wire::Line(sealed)) => {
                let said = talk
                    .open(&sealed)
                    .ok()
                    .and_then(|p| ciborium::from_reader::<Said, _>(p.as_slice()).ok());
                self.step = Step::Talking(talk);
                match said {
                    Some(s) => {
                        let from = self.peer.clone();
                        self.add(from, s);
                    }
                    None => self
                        .lines
                        .push(note("A line could not be opened and was dropped.")),
                }
            }
            (Step::Failed(why), _) => self.step = Step::Failed(why),
            (_, Wire::GaveUp) => {
                let why = format!(
                    "{}'s terminal could not make a secure connection. Compare safety numbers \
                     in the Keys window, then page again.",
                    self.peer
                );
                self.lines.push(note(why.clone()));
                self.step = Step::Failed(why);
            }
            _ => self.fail(broken()),
        }
    }

    fn connected(&mut self) {
        self.lines.push(note(format!(
            "Connected. Only you and {} can read this chat; the board just passes it along.",
            self.peer
        )));
    }

    fn fail(&mut self, why: String) {
        // Tell the other side, or it waits on "Connecting…" for good
        // (#49). Only once, and never in answer to its own "gave up".
        if !matches!(self.step, Step::Failed(_)) && !self.peer.is_empty() {
            self.send(&Wire::GaveUp);
        }
        self.lines.push(note(why.clone()));
        self.step = Step::Failed(why);
    }

    fn send(&mut self, w: &Wire) {
        if let Ok(b) = w.to_bytes() {
            self.outbox.push(PrivateAsk::Relay(b));
        }
    }

    /// A line said by `from`: shown and kept.
    fn add(&mut self, from: String, s: Said) {
        self.lines.push(ChatLine {
            at: now(),
            from,
            kind: if s.action {
                LineKind::Action
            } else {
                LineKind::Said
            },
            text: s.text,
        });
        if self.lines.len() > KEEP {
            self.lines.drain(..self.lines.len() - KEEP);
        }
        self.stick = true;
    }

    /// Seals the history to the member's own keys and saves it.
    fn keep(&self, keys: &Keys) {
        let (Some(file), Some(me)) = (&self.history, &keys.id) else {
            return;
        };
        let kept: Vec<&ChatLine> = self.lines.iter().filter(|l| l.kind != LineKind::Board).collect();
        let mut plain = Vec::new();
        if ciborium::into_writer(&kept, &mut plain).is_ok()
            && let Ok(sealed) = thea_e2e::seal_to_self(&plain, me)
        {
            let _ = crate::keys::save(file, &sealed);
        }
    }

    fn say(&mut self, keys: &Keys, typed: String) {
        let Step::Talking(talk) = &mut self.step else {
            return;
        };
        let (action, text) = match typed.strip_prefix("/me ") {
            Some(rest) => (true, rest.trim().to_string()),
            None => (false, typed.trim().to_string()),
        };
        let said = Said { action, text };
        let mut plain = Vec::new();
        if ciborium::into_writer(&said, &mut plain).is_err() {
            return;
        }
        let Ok(sealed) = talk.seal(&plain) else { return };
        self.send(&Wire::Line(sealed));
        self.add(keys.username().to_string(), said);
    }

    /// Acts on news and what was typed, with the keys; keeps the history.
    /// The update pass calls this whether or not the window is drawn.
    pub fn tick(&mut self, env: &mut Env, mut keys: Option<&mut Keys>) {
        let before = self.lines.len();
        self.work(keys.as_deref_mut());
        if std::mem::take(&mut self.send_now) {
            if let Some(why) = crate::chat::not_a_command(&self.input.text) {
                self.lines.push(note(why));
                self.stick = true;
            } else if !self.input.text.trim().is_empty() && self.talking() {
                let typed = std::mem::take(&mut self.input.text);
                if let Some(k) = keys.as_deref() {
                    self.say(k, typed);
                }
                env.spell.checker.forget_ignored();
            }
        }
        if self.lines.len() != before
            && let Some(k) = keys.as_deref()
        {
            self.keep(k);
        }
    }

    fn talking(&self) -> bool {
        matches!(self.step, Step::Talking(_)) && !self.left
    }
}

// ----- the window (GTK4) -------------------------------------------------------

#[derive(Debug)]
pub struct View {
    title: gtk::Label,
    state: gtk::Label,
    waiting: gtk::Label,
    lines: crate::chat::Lines,
    bottom: gtk::Box,
    input: crate::chat::SpellEntry,
}

impl View {
    pub fn new(here: Here<PrivateWin>) -> (View, gtk::Widget) {
        use crate::gtk_ui::{column, label, line, pad, row, tool};
        let root = column(6);
        pad(&root, 10);
        let top = row(8);
        let title = line("", &["heading"]);
        title.set_hexpand(true);
        let state = label("", &["dim-label"]);
        top.append(&title);
        top.append(&state);
        root.append(&top);
        root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let waiting = label("", &[]);
        root.append(&waiting);
        let lines = crate::chat::Lines::new();
        root.append(&lines.scroll);
        let bottom = row(8);
        let send = {
            let here = here.clone();
            tool("mail-send-symbolic", "Send", "Or press Enter", move || {
                here.run(|p| p.send_now = true)
            })
        };
        bottom.append(&send);
        let input = {
            let (h1, h2) = (here.clone(), here.clone());
            crate::chat::SpellEntry::new(
                "Type here; /me for an action",
                move |t| h1.run(|p| p.input.text = t),
                move || h2.run(|p| p.send_now = true),
            )
        };
        bottom.append(&input.entry);
        root.append(&bottom);
        input.entry.grab_focus();
        let v = View {
            title,
            state,
            waiting,
            lines,
            bottom,
            input,
        };
        (v, root.upcast())
    }

    pub fn refresh(&mut self, p: &mut PrivateWin, env: &mut Env, keys: Option<&Keys>) {
        use crate::gtk_ui::set_label;
        set_label(&self.title, &format!("Private chat with {}", p.peer));
        let (state, bad) = match &p.step {
            _ if p.left => ("Ended", false),
            Step::Talking(_) => ("End-to-end encrypted", false),
            Step::Failed(_) => ("Not secure: closed", true),
            _ => ("Connecting\u{2026}", false),
        };
        set_label(&self.state, state);
        if bad {
            self.state.add_css_class("error");
        } else {
            self.state.remove_css_class("error");
        }
        let waiting = matches!(p.step, Step::Starting) && !p.inbox.is_empty();
        if waiting {
            let status = keys.map_or("Keys are not ready", |k| k.status());
            set_label(
                &self.waiting,
                &format!("Waiting for your keys ({status}). Open the Keys window to unlock them."),
            );
        }
        self.waiting.set_visible(waiting);
        self.lines.refresh(&p.lines, std::mem::take(&mut p.stick));
        self.bottom.set_sensitive(p.talking());
        self.input.refresh(&p.input.text, env.spell);
    }
}
