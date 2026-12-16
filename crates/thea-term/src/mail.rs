//! The Mail window (content.md §4, e2e.md §4, M4 step 4.8): folders on the
//! left, the open letter on the right, and the rich-text editor for
//! writing. Letters are opened and sealed here, with the member's keys;
//! the board only ever sees envelopes. Search runs over what this window
//! has opened.

use crate::editor::{EditorView, Env, RichEditor};
use crate::files::size_words;
use crate::gtk_ui::{self, Here, buttons, column, label, line, modal, pad, row, tool, worded};
use crate::keys::Keys;
use crate::reader::{DocArea, next_id, shows_board_pictures};
use crate::transfers::{Transfers, UpState, UploadRequest};
use gtk::gio;
use gtk::prelude::*;
use gtk4 as gtk;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, TryRecvError};
use thea_e2e::E2eError;
use thea_e2e::attachment::{Sealed, seal_file};
use thea_e2e::letter::{Attachment, Letter, Signer, open, seal};
use thea_proto::keys::PublicKeys as WireKeys;
use thea_proto::mail::{AttachmentRef, MailAsk, MailFolder, MailItem, MailNews, Recipient};
use thea_render::rich::Theme;
use thea_rtext::{Block, Doc, Run};
use thea_screen::AssetHash;

/// Whose words a letter is, as far as this terminal can tell.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Trust {
    /// Signed with the keys remembered for the sender.
    Theirs,
    /// The member's own letter.
    Mine,
    /// Written by the board.
    System,
    /// The sender's keys are being fetched to check.
    Checking,
    /// Not signed with the keys remembered for who it claims to be from.
    NotTheirs,
    /// The sender has no keys on the board now: nothing to check against.
    Unknown,
    /// The letter claims another sender than the board delivered it from.
    WrongSender(String),
    /// The sender's account was erased: the board names them only as a
    /// former member, and their keys are gone.
    Erased,
}

struct Opened {
    letter: Letter,
    /// New for each letter opened, so its view knows to lay it out.
    id: u64,
    doc: Doc,
    /// The board's pictures by name, once listed (a letter may show them).
    pictures: BTreeMap<String, AssetHash>,
    plain: String,
    signer: Signer,
    trust: Trust,
}

struct Entry {
    item: MailItem,
    /// `None` until opened; `Err` when it can't be.
    opened: Option<Result<Opened, String>>,
}

struct Compose {
    to: String,
    subject: String,
    editor: RichEditor,
    /// Waiting for the recipients' keys, then for the board.
    sending: bool,
    /// Files to send with it (M5 step 5.7), and a path being typed.
    files: Vec<PathBuf>,
    path: String,
    stage: Stage,
    /// New for each letter started, so the view makes a new editor.
    seq: u64,
}

/// A file sealed for this letter: its name, the sealed copy, and its
/// place in the upload queue.
struct Ready {
    name: String,
    path: PathBuf,
    sealed: Sealed,
    upload: Option<u64>,
}

/// How far a letter with attachments has got.
enum Stage {
    Writing,
    /// Files being sealed, away from the window.
    Sealing(Receiver<Result<(PathBuf, Vec<Ready>), String>>),
    /// Sealed copies going up; the folder they are in.
    Uploading(PathBuf, Vec<Ready>),
    /// All up: the recipients' keys asked for, to seal the letter.
    Asking(PathBuf, Vec<Ready>),
}

impl Stage {
    /// The folder of sealed copies, gone once the letter is sent or not.
    fn folder(&self) -> Option<&PathBuf> {
        match self {
            Stage::Uploading(f, _) | Stage::Asking(f, _) => Some(f),
            _ => None,
        }
    }
}

impl Drop for Compose {
    fn drop(&mut self) {
        if let Some(f) = self.stage.folder() {
            let _ = std::fs::remove_dir_all(f);
        }
    }
}

/// Seals `files` into a new folder of their own; their names and sealed
/// copies.
fn seal_all(files: &[PathBuf]) -> Result<(PathBuf, Vec<Ready>), String> {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let folder = std::env::temp_dir().join(format!(
        "thea-term-{}-letter-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let mut out = Vec::new();
    for (n, f) in files.iter().enumerate() {
        let name = f
            .file_name()
            .map_or_else(|| format!("file {}", n + 1), |s| s.to_string_lossy().into_owned());
        let path = folder.join(format!("{n}-{name}.sealed"));
        match seal_file(f, &path) {
            Ok(sealed) => out.push(Ready {
                name,
                path,
                sealed,
                upload: None,
            }),
            Err(e) => {
                let _ = std::fs::remove_dir_all(&folder);
                return Err(format!("{name} could not be sealed: {e}"));
            }
        }
    }
    Ok((folder, out))
}

pub struct MailWin {
    folder: MailFolder,
    entries: Vec<Entry>,
    more: bool,
    chosen: Option<i64>,
    search: String,
    compose: Option<Compose>,
    notice: Option<(String, bool)>,
    notice_since: crate::notice::Since,
    /// Handles asked about to check a sender's signature.
    checking: Vec<String>,
    /// A letter a screen asked to start, opened on the next update.
    write_to: Option<String>,
    /// The contacts the verdicts were judged against (`Keys::contacts_version`).
    judged: u64,
    /// Files a letter may bring, and their bytes together (`MailNews::Limits`).
    limits: (u32, u64),
    pub outbox: Vec<MailAsk>,
    /// The member's handle, and whether their keys are open here.
    me: Option<String>,
    /// Attachments to save: (board id, name, size, hash, key).
    saves: Vec<(i64, String, u64, Vec<u8>, String)>,
}

impl std::fmt::Debug for MailWin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MailWin")
            .field("folder", &self.folder)
            .field("letters", &self.entries.len())
            .finish_non_exhaustive()
    }
}

/// A folder's icon (D-106).
fn folder_icon(f: MailFolder) -> &'static str {
    match f {
        MailFolder::Inbox => "thea-inbox-symbolic",
        MailFolder::Sent => "thea-sent-symbolic",
        MailFolder::Archive => "thea-archive-symbolic",
    }
}

fn folder_name(f: MailFolder) -> &'static str {
    match f {
        MailFolder::Inbox => "Inbox",
        MailFolder::Sent => "Sent",
        MailFolder::Archive => "Archive",
    }
}

/// "Re: x" once, not "Re: Re: x".
fn prefixed(prefix: &str, subject: &str) -> String {
    if subject.to_lowercase().starts_with(&prefix.to_lowercase()) {
        subject.to_string()
    } else {
        format!("{prefix}{subject}")
    }
}

fn usernames(list: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for h in list.split([',', ';']).map(str::trim).filter(|h| !h.is_empty()) {
        if !out.iter().any(|o| o.eq_ignore_ascii_case(h)) {
            out.push(h.to_string());
        }
    }
    out
}

impl MailWin {
    pub fn new() -> MailWin {
        MailWin {
            folder: MailFolder::Inbox,
            entries: Vec::new(),
            more: false,
            chosen: None,
            search: String::new(),
            compose: None,
            notice: None,
            notice_since: Default::default(),
            checking: Vec::new(),
            write_to: None,
            judged: u64::MAX,
            limits: (10, 25 * 1024 * 1024),
            outbox: Vec::new(),
            me: None,
            saves: Vec::new(),
        }
    }

    fn ask(&mut self, a: MailAsk) {
        self.outbox.push(a);
    }

    fn say(&mut self, text: impl Into<String>, bad: bool) {
        self.notice = Some((text.into(), bad));
    }

    /// Takes in what the board sent.
    pub fn news(&mut self, n: MailNews, keys: Option<&mut Keys>) {
        match n {
            MailNews::Folder { folder, items, more } => {
                // Letters already opened stay opened.
                let mut old: BTreeMap<i64, Entry> = std::mem::take(&mut self.entries)
                    .into_iter()
                    .map(|e| (e.item.copy, e))
                    .collect();
                self.entries = items
                    .into_iter()
                    .map(|item| match old.remove(&item.copy) {
                        Some(mut e) => {
                            e.item = item;
                            e
                        }
                        None => Entry { item, opened: None },
                    })
                    .collect();
                if folder != self.folder {
                    self.chosen = None;
                }
                self.folder = folder;
                self.more = more;
            }
            MailNews::Recipients(found) => self.recipients(found, keys),
            MailNews::Write { to } => self.write_to = Some(to),
            MailNews::Limits { files, bytes } => self.limits = (files, bytes),
            MailNews::Sent => {
                self.compose = None;
                self.say("Sent.", false);
                self.ask(MailAsk::Folder(self.folder));
            }
            MailNews::Refused(why) => {
                if let Some(c) = &mut self.compose {
                    c.sending = false;
                    // Sealed again, with new keys, if sent again.
                    if let Some(f) = c.stage.folder() {
                        let _ = std::fs::remove_dir_all(f);
                    }
                    c.stage = Stage::Writing;
                }
                self.say(why, true);
                self.ask(MailAsk::Folder(self.folder));
            }
            MailNews::Arrived => {
                if self.folder == MailFolder::Inbox {
                    self.ask(MailAsk::Folder(MailFolder::Inbox));
                }
            }
        }
    }

    /// The board's answer about handles: either a sender to check, or the
    /// people a letter is about to be sealed to.
    fn recipients(&mut self, found: Vec<(String, Option<String>, Recipient)>, keys: Option<&mut Keys>) {
        let Some(keys) = keys else {
            // No keys to check with: nothing stays "Checking" (A19).
            self.checking.clear();
            for e in &mut self.entries {
                if let Some(Ok(o)) = &mut e.opened
                    && o.trust == Trust::Checking
                {
                    o.trust = Trust::Unknown;
                }
            }
            return;
        };
        // Remember (and check) every key the board handed out.
        let wire: Vec<(String, Option<WireKeys>)> = found
            .iter()
            .filter_map(|(_, name, r)| match (name, r) {
                (Some(n), Recipient::Keys(k)) => Some((n.clone(), Some(k.clone()))),
                _ => None,
            })
            .collect();
        keys.keys(wire);
        let mut checked: Vec<String> = found
            .iter()
            .filter(|(asked, _, _)| self.checking.iter().any(|c| c.eq_ignore_ascii_case(asked)))
            .map(|(asked, _, _)| asked.clone())
            .collect();
        // Not an answer for a letter being sent: it answers the senders
        // asked about, even those the board no longer knows and left out
        // (a removed member's letter, A19).
        if !self.compose.as_ref().is_some_and(|c| c.sending) {
            checked.extend(self.checking.iter().cloned());
        }
        if !checked.is_empty() {
            self.checking
                .retain(|c| !checked.iter().any(|x| x.eq_ignore_ascii_case(c)));
            for e in &mut self.entries {
                if let Some(Ok(o)) = &mut e.opened
                    && o.trust == Trust::Checking
                {
                    o.trust = match trust(&e.item, &o.letter, &o.signer, keys) {
                        // Asked, and the board has no keys for them now.
                        Trust::Checking => Trust::Unknown,
                        t => t,
                    };
                }
            }
            return;
        }
        let Some(c) = &mut self.compose else { return };
        if !c.sending {
            return;
        }
        let mut problems = Vec::new();
        let mut to_keys = Vec::new();
        let mut names = Vec::new();
        for (asked, name, r) in &found {
            match (name, r) {
                (None, _) | (_, Recipient::Unknown) => {
                    problems.push(format!("There is no member called {asked}."))
                }
                (Some(n), Recipient::NoKeys) => problems.push(format!(
                    "{n} has not set up private mail yet. They will at their next visit."
                )),
                (Some(n), Recipient::Keys(_)) => {
                    if keys.is_changed(n) {
                        problems.push(format!(
                            "{n}'s keys have changed. Check your safety number with them (Window, Keys and safety numbers) before writing."
                        ));
                    } else if let Some(k) = keys.contact(n) {
                        to_keys.push(k);
                        names.push(n.clone());
                    }
                }
            }
        }
        if !problems.is_empty() {
            c.sending = false;
            let text = problems.join(" ");
            return self.say(text, true);
        }
        let Some(me) = &keys.id else {
            c.sending = false;
            return self.say("Your keys are not open on this computer.", true);
        };
        let ready: &[Ready] = match &c.stage {
            Stage::Asking(_, r) => r,
            _ => &[],
        };
        let letter = Letter {
            from: keys.username().to_string(),
            to: names.clone(),
            subject: c.subject.trim().to_string(),
            body: c.editor.ed.to_doc().to_cbor(),
            at: jiff::Timestamp::now().as_second(),
            attachments: ready
                .iter()
                .map(|r| Attachment {
                    name: r.name.clone(),
                    size: r.sealed.size,
                    hash: r.sealed.hash.to_vec(),
                    key: r.sealed.key.to_string(),
                })
                .collect(),
        };
        let attachments: Vec<AttachmentRef> = ready
            .iter()
            .map(|r| AttachmentRef {
                size: r.sealed.sealed_size,
                hash: r.sealed.hash.to_vec(),
            })
            .collect();
        match seal(&letter, me, &to_keys) {
            Ok(envelope) => self.ask(MailAsk::Send {
                to: names,
                envelope,
                attachments,
            }),
            Err(e) => {
                c.sending = false;
                self.say(format!("The letter could not be sealed: {e}"), true);
            }
        }
    }

    /// What each update does before the window is shown: letters opened
    /// and judged, attachments moved along, good news let go.
    pub fn tick(&mut self, env: &mut Env, keys: Option<&mut Keys>, mut transfers: Option<&mut Transfers>) {
        crate::notice::tick(&mut self.notice, &mut self.notice_since);
        self.advance(transfers.as_deref_mut());
        if !self.saves.is_empty() {
            match transfers {
                Some(t) => {
                    for (id, name, size, hash, key) in std::mem::take(&mut self.saves) {
                        t.add_attachment(id, &name, size, hash, &key);
                        self.say(format!("{name} is in your transfers."), false);
                    }
                }
                None => {
                    self.saves.clear();
                    self.say("Sign in to save attachments.", true);
                }
            }
        }
        let Some(keys) = keys.filter(|k| k.id.is_some()) else {
            self.me = None;
            return;
        };
        self.me = Some(keys.username().to_string());
        self.open_all(keys);
        // Contacts changed (new keys accepted): judge the signatures again,
        // or a letter keeps the verdict it had before (#50).
        if self.judged != keys.contacts_version {
            self.judged = keys.contacts_version;
            for e in &mut self.entries {
                if let Some(Ok(o)) = &mut e.opened {
                    o.trust = trust(&e.item, &o.letter, &o.signer, keys);
                }
            }
        }
        // A letter a screen started; one already being written is kept.
        if let Some(to) = self.write_to.take()
            && self.compose.is_none()
        {
            self.start(to, String::new(), None);
        }
        // The open letter shows the board's pictures: their names come
        // from the board's list.
        if let Some(Ok(o)) = self.chosen_entry().and_then(|e| e.opened.as_mut())
            && o.pictures.is_empty()
            && shows_board_pictures(&o.doc)
        {
            match env.pictures {
                Some(p) => {
                    o.pictures = p.iter().cloned().collect();
                    o.id = next_id();
                }
                None => *env.want_pictures = true,
            }
        }
    }

    fn chosen_entry(&mut self) -> Option<&mut Entry> {
        let c = self.chosen?;
        self.entries.iter_mut().find(|e| e.item.copy == c)
    }

    /// Opens what has not been opened, and asks for senders' keys it has
    /// not seen yet.
    fn open_all(&mut self, keys: &mut Keys) {
        let Some(me) = &keys.id else { return };
        let mut ask = Vec::new();
        for e in &mut self.entries {
            if e.opened.is_some() {
                continue;
            }
            e.opened = Some(match open(&e.item.envelope, me) {
                Ok(o) => {
                    let doc = Doc::from_cbor(&o.letter.body).unwrap_or_else(|_| {
                        Doc::new(vec![Block::Para {
                            align: Default::default(),
                            runs: vec![Run::plain("(This letter's text cannot be shown.)")],
                        }])
                    });
                    let plain = thea_rtext::plain(&doc);
                    let t = trust(&e.item, &o.letter, &o.signer, keys);
                    if t == Trust::Checking
                        && !self.checking.iter().any(|c| c.eq_ignore_ascii_case(&e.item.from))
                    {
                        ask.push(e.item.from.clone());
                    }
                    Ok(Opened {
                        id: next_id(),
                        doc,
                        pictures: BTreeMap::new(),
                        plain,
                        letter: o.letter,
                        signer: o.signer,
                        trust: t,
                    })
                }
                Err(E2eError::BadSignature) => {
                    Err("This letter's signature is forged: it is not shown.".into())
                }
                Err(E2eError::NotForYou) => {
                    Err("This letter was sealed for other keys than yours on this computer.".into())
                }
                Err(e) => Err(format!("This letter cannot be opened: {e}.")),
            });
        }
        ask.sort_by_key(|h| h.to_lowercase());
        ask.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        if !ask.is_empty() {
            self.checking.extend(ask.iter().cloned());
            self.ask(MailAsk::Recipients { usernames: ask });
        }
    }

    // ----- what the window's buttons do ------------------------------------

    fn choose_folder(&mut self, f: MailFolder) {
        if self.folder != f {
            self.notice = None;
            self.ask(MailAsk::Folder(f));
        }
    }

    fn write(&mut self) {
        if self.compose.is_none() {
            self.start(String::new(), String::new(), None);
        }
    }

    fn refresh_folder(&mut self) {
        self.ask(MailAsk::Folder(self.folder));
    }

    /// The letters the search shows, by index.
    fn shown(&self) -> Vec<usize> {
        let words: Vec<String> = self
            .search
            .to_lowercase()
            .split_whitespace()
            .map(String::from)
            .collect();
        (0..self.entries.len())
            .filter(|i| {
                let e = &self.entries[*i];
                words.is_empty() || {
                    let mut hay = format!("{} {}", e.item.from, e.item.to.join(" "));
                    if let Some(Ok(o)) = &e.opened {
                        hay.push(' ');
                        hay.push_str(&o.letter.subject);
                        hay.push(' ');
                        hay.push_str(&o.plain);
                    }
                    let hay = hay.to_lowercase();
                    words.iter().all(|w| hay.contains(w.as_str()))
                }
            })
            .collect()
    }

    fn pick(&mut self, copy: i64) {
        if self.chosen == Some(copy) && self.compose.is_none() {
            return;
        }
        self.compose = None;
        self.chosen = Some(copy);
        if let Some(e) = self.entries.iter_mut().find(|e| e.item.copy == copy)
            && !e.item.read
        {
            e.item.read = true;
            self.outbox.push(MailAsk::Read { copy });
        }
    }

    /// The open letter, if it opened.
    fn opened(&self) -> Option<(&MailItem, &Opened)> {
        let c = self.chosen?;
        let e = self.entries.iter().find(|e| e.item.copy == c)?;
        match &e.opened {
            Some(Ok(o)) => Some((&e.item, o)),
            _ => None,
        }
    }

    fn reply(&mut self, all: bool) {
        let me = self.me.clone().unwrap_or_default();
        let Some((item, o)) = self.opened() else { return };
        if item.from_system {
            return;
        }
        let to = if all {
            let mut all = vec![item.from.clone()];
            all.extend(item.to.iter().filter(|h| !h.eq_ignore_ascii_case(&me)).cloned());
            usernames(&all.join(", ")).join(", ")
        } else {
            item.from.clone()
        };
        let (subject, doc) = (prefixed("Re: ", &o.letter.subject), o.doc.clone());
        self.start(to, subject, Some(doc));
    }

    fn forward(&mut self) {
        let Some((item, o)) = self.opened() else { return };
        let mut doc = Doc::new(vec![Block::Para {
            align: Default::default(),
            runs: vec![Run::plain(format!(
                "From {} to {}:",
                item.from,
                item.to.join(", ")
            ))],
        }]);
        doc.blocks.extend(o.doc.blocks.clone());
        let subject = prefixed("Fwd: ", &o.letter.subject);
        self.start(String::new(), subject, Some(doc));
    }

    /// Archive, or back to Inbox or Sent.
    fn file_away(&mut self, to: MailFolder) {
        let Some(copy) = self.chosen else { return };
        self.chosen = None;
        self.ask(MailAsk::Move { copy, to });
        self.ask(MailAsk::Folder(self.folder));
    }

    fn delete(&mut self, copy: i64) {
        if self.chosen == Some(copy) {
            self.chosen = None;
        }
        self.ask(MailAsk::Delete { copy });
        self.ask(MailAsk::Folder(self.folder));
    }

    fn save(&mut self, n: usize) {
        let Some((item, o)) = self.opened() else { return };
        let Some(a) = o.letter.attachments.get(n) else {
            return;
        };
        // The board's copy, matched by the hash the letter vouches for.
        if let Some(i) = item.attachments.iter().find(|i| i.hash == a.hash) {
            let save = (i.id, a.name.clone(), i.size, i.hash.clone(), a.key.clone());
            self.saves.push(save);
        }
    }

    /// A letter is being written and would be lost (#59).
    pub fn unsent(&self) -> bool {
        self.compose.as_ref().is_some_and(|c| c.editor.changed())
    }

    fn start(&mut self, to: String, subject: String, quote: Option<Doc>) {
        let mut editor = RichEditor::new(&Doc::default());
        if let Some(q) = quote {
            editor.ed.insert_quote(&q);
        }
        self.notice = None;
        self.compose = Some(Compose {
            to,
            subject,
            editor,
            sending: false,
            files: Vec::new(),
            path: String::new(),
            stage: Stage::Writing,
            seq: next_id(),
        });
    }

    /// Moves a letter with attachments along: sealed, then up, then to
    /// the recipients' keys (and on as a letter without them does).
    fn advance(&mut self, transfers: Option<&mut Transfers>) {
        let Some(c) = &mut self.compose else { return };
        let stage = std::mem::replace(&mut c.stage, Stage::Writing);
        let mut failed: Option<String> = None;
        c.stage = match stage {
            Stage::Sealing(rx) => match rx.try_recv() {
                Ok(Ok((folder, mut ready))) => match transfers {
                    Some(t) => {
                        for r in &mut ready {
                            r.upload = Some(t.add_upload(UploadRequest {
                                library: 0,
                                library_title: "Mail".into(),
                                path: r.path.clone(),
                                title: String::new(),
                                description: Vec::new(),
                                attachment: true,
                                strip: false,
                            }));
                        }
                        Stage::Uploading(folder, ready)
                    }
                    None => {
                        let _ = std::fs::remove_dir_all(&folder);
                        failed = Some("Attachments need the Transfers window: sign in again.".into());
                        Stage::Writing
                    }
                },
                Ok(Err(why)) => {
                    failed = Some(why);
                    Stage::Writing
                }
                Err(TryRecvError::Empty) => Stage::Sealing(rx),
                Err(TryRecvError::Disconnected) => {
                    failed = Some("The attachments could not be sealed.".into());
                    Stage::Writing
                }
            },
            Stage::Uploading(folder, ready) => {
                let mut up = 0;
                for r in &ready {
                    let state = transfers
                        .as_ref()
                        .and_then(|t| t.uploads.iter().find(|u| Some(u.id) == r.upload))
                        .map(|u| &u.state);
                    match state {
                        Some(UpState::Done(_)) => up += 1,
                        Some(UpState::Failed(why)) => {
                            failed = Some(format!("{} could not be sent: {why}", r.name));
                        }
                        Some(_) => {}
                        None => failed = Some(format!("{} left the transfers.", r.name)),
                    }
                }
                if failed.is_some() {
                    let _ = std::fs::remove_dir_all(&folder);
                    Stage::Writing
                } else if up == ready.len() {
                    let to = usernames(&c.to);
                    self.outbox.push(MailAsk::Recipients { usernames: to });
                    Stage::Asking(folder, ready)
                } else {
                    Stage::Uploading(folder, ready)
                }
            }
            other => other,
        };
        if let Some(why) = failed {
            c.sending = false;
            self.say(why, true);
        }
    }

    /// Adds a file to the letter, within the board's limits.
    fn attach(&mut self, path: PathBuf) {
        let Some(c) = &mut self.compose else { return };
        if c.sending {
            return;
        }
        let (most, bytes) = self.limits;
        let size = match std::fs::metadata(&path) {
            Ok(m) if m.is_file() => m.len(),
            Ok(_) => return self.say(format!("{} is not a file.", path.display()), true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return self.say(format!("There is no file at {}.", path.display()), true);
            }
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                return self.say(
                    format!("{} cannot be read: it is not yours to read.", path.display()),
                    true,
                );
            }
            Err(_) => return self.say(format!("{} cannot be read.", path.display()), true),
        };
        if c.files.contains(&path) {
            return;
        }
        let together: u64 = c
            .files
            .iter()
            .filter_map(|f| std::fs::metadata(f).ok())
            .map(|m| m.len())
            .sum::<u64>()
            + size;
        if most == 0 {
            return self.say("This board does not take attachments.", true);
        }
        if c.files.len() as u32 >= most || together > bytes {
            return self.say(
                format!(
                    "A letter can bring at most {most} files, {} together.",
                    size_words(bytes)
                ),
                true,
            );
        }
        c.files.push(path);
        self.notice = None;
    }

    /// The path typed under Attach, added.
    fn add_typed(&mut self) {
        let Some(c) = &mut self.compose else { return };
        let path = c.path.trim().to_string();
        if path.is_empty() {
            return;
        }
        c.path.clear();
        self.attach(PathBuf::from(path));
    }

    fn remove_file(&mut self, i: usize) {
        if let Some(c) = &mut self.compose
            && !c.sending
            && i < c.files.len()
        {
            c.files.remove(i);
        }
    }

    fn ready(&self) -> bool {
        self.compose
            .as_ref()
            .is_some_and(|c| !c.sending && !usernames(&c.to).is_empty() && !c.editor.ed.is_empty())
    }

    fn send(&mut self) {
        if !self.ready() {
            return;
        }
        let Some(c) = &mut self.compose else { return };
        if c.editor.ed.to_doc().to_cbor().len() > thea_rtext::MAX_BYTES {
            return self.say("The letter is too long to send.", true);
        }
        c.sending = true;
        gtk_ui::act_later(|a| a.spell.checker.forget_ignored());
        self.notice = None;
        if c.files.is_empty() {
            let to = usernames(&c.to);
            self.ask(MailAsk::Recipients { usernames: to });
        } else {
            // Sealed and sent first; the letter then carries their keys.
            // The update pass looks for the answer every quarter second.
            let files = c.files.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(seal_all(&files));
            });
            c.stage = Stage::Sealing(rx);
        }
    }
}

/// What the trust line says, and whether it is a warning.
fn trust_words(t: &Trust, item: &MailItem, letter: &Letter) -> (String, bool) {
    match t {
        Trust::Theirs => (format!("Signed by {}.", item.from), false),
        Trust::Mine => ("Your letter.".to_string(), false),
        Trust::System => ("From the board itself: nobody signed it.".to_string(), false),
        Trust::Checking => (format!("Checking {}'s signature\u{2026}", item.from), false),
        Trust::Unknown => (
            format!(
                "{} has no keys on the board now, so the signature can't be checked.",
                item.from
            ),
            true,
        ),
        Trust::NotTheirs => (
            format!(
                "Careful: this is not signed with the keys you know as {}'s. It may not be from them.",
                letter.from
            ),
            true,
        ),
        Trust::Erased => (
            "From a former member whose account was erased: the signature can't be checked.".to_string(),
            false,
        ),
        Trust::WrongSender(claimed) => (
            format!(
                "Careful: the letter says it is from {claimed}, but {} sent it.",
                item.from
            ),
            true,
        ),
    }
}

// ----- the window in GTK4 --------------------------------------------------------

/// The Mail window's widgets.
pub struct View {
    here: Here<MailWin>,
    stack: gtk::Stack,
    folders: Vec<(MailFolder, gtk::ToggleButton)>,
    write: gtk::Button,
    search: gtk::SearchEntry,
    notice: gtk::Label,
    list: gtk::ListBox,
    /// Letter copies in the list's order, and what the list was made from.
    copies: Rc<RefCell<Vec<i64>>>,
    drawn_list: Option<String>,
    letter: gtk::Box,
    drawn_letter: Option<String>,
    body: Option<DocArea>,
    compose_box: gtk::Box,
    to: gtk::Entry,
    subject: gtk::Entry,
    send: gtk::Button,
    status: gtk::Label,
    attach: gtk::Button,
    path: gtk::Entry,
    add: gtk::Button,
    files: gtk::Box,
    drawn_files: Option<(Vec<PathBuf>, bool)>,
    editor: Option<(u64, EditorView)>,
}

impl std::fmt::Debug for View {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("mail::View").finish_non_exhaustive()
    }
}

/// An entry whose text goes to the letter being written.
fn compose_entry(here: &Here<MailWin>, hint: &str, set: fn(&mut Compose, String)) -> gtk::Entry {
    let e = gtk::Entry::builder().placeholder_text(hint).hexpand(true).build();
    let here = here.clone();
    e.connect_changed(move |e| {
        let t = e.text().to_string();
        here.run(|m| {
            if let Some(c) = &mut m.compose {
                set(c, t);
            }
        });
    });
    e
}

impl View {
    pub fn new(here: Here<MailWin>) -> (View, gtk::Widget) {
        let stack = gtk::Stack::new();
        let nokeys = column(8);
        pad(&nokeys, 24);
        nokeys.append(&label("Mail", &["title-2"]));
        nokeys.append(&label(
            "Your keys for private mail are not open on this computer, so letters can't be read or sealed. \
             Unlock or set them up from Window, Keys and safety numbers.",
            &[],
        ));
        stack.add_named(&nokeys, Some("nokeys"));

        let root = column(6);
        pad(&root, 10);
        let top = row(6);
        let mut folders = Vec::new();
        let group = row(0);
        group.add_css_class("linked");
        let mut first: Option<gtk::ToggleButton> = None;
        for f in [MailFolder::Inbox, MailFolder::Sent, MailFolder::Archive] {
            let b = thea_icons::toggle(folder_icon(f), folder_name(f), "");
            if let Some(g) = &first {
                b.set_group(Some(g));
            } else {
                first = Some(b.clone());
            }
            let here = here.clone();
            b.connect_toggled(move |b| {
                if b.is_active() {
                    here.run(|m| m.choose_folder(f));
                }
            });
            group.append(&b);
            folders.push((f, b));
        }
        top.append(&group);
        top.append(&gtk::Separator::new(gtk::Orientation::Vertical));
        let write = {
            let here = here.clone();
            tool(
                "mail-message-new-symbolic",
                "Write",
                "Write a new letter",
                move || here.run(MailWin::write),
            )
        };
        top.append(&write);
        let refresh = {
            let here = here.clone();
            tool(
                "view-refresh-symbolic",
                "Refresh",
                "Ask the board for this folder again",
                move || here.run(MailWin::refresh_folder),
            )
        };
        top.append(&refresh);
        top.append(&gtk::Separator::new(gtk::Orientation::Vertical));
        let search = gtk::SearchEntry::builder()
            .placeholder_text("search this folder")
            .width_request(220)
            .build();
        {
            let here = here.clone();
            search.connect_changed(move |e| {
                let t = e.text().to_string();
                here.run(|m| m.search = t);
            });
        }
        top.append(&search);
        root.append(&top);
        let notice = crate::notice::label();
        root.append(&notice);
        root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

        let list = gtk::ListBox::new();
        let copies: Rc<RefCell<Vec<i64>>> = Rc::default();
        {
            let (here, copies) = (here.clone(), copies.clone());
            list.connect_row_activated(move |_, r| {
                if let Some(c) = copies.borrow().get(r.index().max(0) as usize).copied() {
                    here.run(|m| m.pick(c));
                }
            });
        }
        let list_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&list)
            .width_request(240)
            .build();

        let letter = column(6);
        letter.set_margin_start(10);
        letter.set_hexpand(true);

        let compose_box = column(6);
        compose_box.set_margin_start(10);
        compose_box.set_hexpand(true);
        compose_box.append(&label("New letter", &["title-4"]));
        let fields = gtk::Grid::builder().row_spacing(6).column_spacing(10).build();
        let to = compose_entry(&here, "usernames, separated by commas", |c, t| c.to = t);
        let subject = compose_entry(&here, "", |c, t| c.subject = t);
        subject.set_max_length(150);
        fields.attach(&label("To", &[]), 0, 0, 1, 1);
        fields.attach(&to, 1, 0, 1, 1);
        fields.attach(&label("Subject", &[]), 0, 1, 1, 1);
        fields.attach(&subject, 1, 1, 1, 1);
        compose_box.append(&fields);
        compose_box.append(&label(
            "Sealed on this computer: only you and the people you write to can read it.",
            &["dim-label"],
        ));
        let send_row = row(8);
        let send = {
            let here = here.clone();
            tool(
                "mail-send-symbolic",
                "Send",
                "Seal the letter and send it",
                move || here.run(MailWin::send),
            )
        };
        send.add_css_class("suggested-action");
        let cancel = {
            let here = here.clone();
            tool(
                "window-close-symbolic",
                "Cancel",
                "Put the letter away unsent",
                move || here.run(|m| m.compose = None),
            )
        };
        let status = label("", &["dim-label"]);
        send_row.append(&send);
        send_row.append(&cancel);
        send_row.append(&gtk::Separator::new(gtk::Orientation::Vertical));
        // Attachments, on the same row: chosen with the system's dialog,
        // or typed.
        let attach = tool(
            "mail-attachment-symbolic",
            "Attach\u{2026}",
            "Files go sealed: the board cannot open them",
            || {},
        );
        {
            let here = here.clone();
            attach.connect_clicked(move |b| {
                let parent = b.root().and_downcast::<gtk::Window>();
                let dialog = gtk::FileDialog::builder()
                    .title("Attach files")
                    .modal(true)
                    .build();
                let here = here.clone();
                dialog.open_multiple(parent.as_ref(), None::<&gio::Cancellable>, move |r| {
                    let files = match r {
                        Ok(files) => files,
                        Err(e) if e.matches(gtk::DialogError::Dismissed) => return,
                        Err(e) => {
                            let why =
                                format!("The file chooser did not open: {e}. Type the file's path instead.");
                            return here.run(|m| m.say(why, true));
                        }
                    };
                    let paths: Vec<PathBuf> = (0..files.n_items())
                        .filter_map(|i| files.item(i).and_downcast::<gio::File>())
                        .filter_map(|f| f.path())
                        .collect();
                    here.run(|m| {
                        for p in paths {
                            m.attach(p);
                        }
                    });
                });
            });
        }
        send_row.append(&attach);
        let path = compose_entry(&here, "or type a file's path", |c, t| c.path = t);
        path.set_width_request(200);
        path.set_hexpand(false);
        {
            let here = here.clone();
            path.connect_activate(move |_| here.run(MailWin::add_typed));
        }
        send_row.append(&path);
        let add = {
            let here = here.clone();
            tool(
                "list-add-symbolic",
                "Add",
                "Attach the file whose path is typed",
                move || here.run(MailWin::add_typed),
            )
        };
        send_row.append(&add);
        send_row.append(&status);
        compose_box.append(&send_row);
        let files = column(2);
        compose_box.append(&files);

        let right = gtk::Stack::new();
        right.add_named(&letter, Some("letter"));
        right.add_named(&compose_box, Some("compose"));
        let paned = gtk::Paned::builder()
            .orientation(gtk::Orientation::Horizontal)
            .start_child(&list_scroll)
            .end_child(&right)
            .shrink_start_child(false)
            .resize_start_child(false)
            .position(320)
            .vexpand(true)
            .build();
        root.append(&paned);
        stack.add_named(&root, Some("mail"));
        let v = View {
            here,
            stack: stack.clone(),
            folders,
            write,
            search,
            notice,
            list,
            copies,
            drawn_list: None,
            letter,
            drawn_letter: None,
            body: None,
            compose_box,
            to,
            subject,
            send,
            status,
            attach,
            path,
            add,
            files,
            drawn_files: None,
            editor: None,
        };
        (v, stack.upcast())
    }

    pub fn refresh(&mut self, m: &mut MailWin, env: &mut Env) {
        if m.me.is_none() {
            self.stack.set_visible_child_name("nokeys");
            return;
        }
        self.stack.set_visible_child_name("mail");
        for (f, b) in &self.folders {
            if b.is_active() != (m.folder == *f) && m.folder == *f {
                b.set_active(true);
            }
        }
        self.write.set_sensitive(m.compose.is_none());
        gtk_ui::set_text(&self.search, &m.search);
        crate::notice::show(&self.notice, &m.notice);
        self.list(m);
        if let Some(right) = self.letter.parent().and_downcast::<gtk::Stack>() {
            right.set_visible_child_name(if m.compose.is_some() { "compose" } else { "letter" });
        }
        if m.compose.is_some() {
            self.compose(m, env);
        } else {
            if let Some((_, v)) = self.editor.take() {
                self.compose_box.remove(&v.widget);
            }
            self.letter(m, env);
        }
    }

    fn list(&mut self, m: &MailWin) {
        let shown = m.shown();
        let mut facts = format!("{:?} {} {} |", m.folder, m.more, m.entries.is_empty());
        for i in &shown {
            let e = &m.entries[*i];
            let subject = match &e.opened {
                Some(Ok(o)) => o.letter.subject.as_str(),
                Some(Err(_)) => "\u{1}",
                None => "\u{2}",
            };
            facts.push_str(&format!(
                "{} {} {} {} {}|",
                e.item.copy, e.item.read, e.item.from, subject, e.item.sent_at
            ));
        }
        if self.drawn_list.as_ref() != Some(&facts) {
            self.list.remove_all();
            let mut copies = self.copies.borrow_mut();
            copies.clear();
            if shown.is_empty() {
                let l = label(
                    if m.entries.is_empty() {
                        "No letters here."
                    } else {
                        "Nothing matches."
                    },
                    &["dim-label"],
                );
                pad(&l, 8);
                self.list.append(&l);
                if let Some(r) = self.list.row_at_index(0) {
                    r.set_activatable(false);
                    r.set_selectable(false);
                }
            }
            for i in &shown {
                let e = &m.entries[*i];
                let subject = match &e.opened {
                    Some(Ok(o)) if o.letter.subject.is_empty() => "(no subject)".to_string(),
                    Some(Ok(o)) => o.letter.subject.clone(),
                    Some(Err(_)) => "(cannot be opened)".to_string(),
                    None => "\u{2026}".to_string(),
                };
                let who = if m.folder == MailFolder::Sent {
                    format!("to {}", e.item.to.join(", "))
                } else if e.item.from_system {
                    format!("{} (the board)", e.item.from)
                } else {
                    e.item.from.clone()
                };
                let b = column(2);
                pad(&b, 6);
                b.append(&line(&subject, if e.item.read { &[] } else { &["heading"] }));
                b.append(&line(
                    &format!("{who} \u{b7} {}", crate::ago(Some(e.item.sent_at))),
                    &["dim-label", "caption"],
                ));
                self.list.append(&b);
                copies.push(e.item.copy);
            }
            if m.more {
                let l = label("Older letters are not shown.", &["dim-label"]);
                pad(&l, 8);
                self.list.append(&l);
                if let Some(r) = self.list.row_at_index(shown.len() as i32) {
                    r.set_activatable(false);
                    r.set_selectable(false);
                }
            }
            self.drawn_list = Some(facts);
        }
        let at = m
            .chosen
            .and_then(|c| self.copies.borrow().iter().position(|x| *x == c));
        let row = at.and_then(|i| self.list.row_at_index(i as i32));
        if self.list.selected_row() != row {
            self.list.select_row(row.as_ref());
        }
    }

    /// The open letter: made again when it or its standing changes.
    fn letter(&mut self, m: &MailWin, env: &mut Env) {
        let me = m.me.clone().unwrap_or_default();
        let entry = m.chosen.and_then(|c| m.entries.iter().find(|e| e.item.copy == c));
        let facts = match entry {
            None => "none".to_string(),
            Some(e) => match &e.opened {
                None => format!("{} opening", e.item.copy),
                Some(Err(why)) => format!("{} {why}", e.item.copy),
                Some(Ok(o)) => format!(
                    "{} {:?} {:?} {:?}",
                    e.item.copy, o.trust, e.item.attachments, e.item.folder
                ),
            },
        };
        if self.drawn_letter.as_ref() != Some(&facts) {
            gtk_ui::empty(&self.letter);
            self.body = None;
            match entry {
                None => self
                    .letter
                    .append(&label("Choose a letter, or press Write.", &["dim-label"])),
                Some(e) => match &e.opened {
                    None => self.letter.append(&label("Opening\u{2026}", &["dim-label"])),
                    Some(Err(why)) => {
                        self.letter.append(&label(&format!("From {}", e.item.from), &[]));
                        self.letter.append(&label(why, &["error"]));
                        let copy = e.item.copy;
                        let here = self.here.clone();
                        let parent = self.letter.downgrade();
                        self.letter.append(&buttons_left(vec![delete_tool(move || {
                            let w = parent
                                .upgrade()
                                .and_then(|p| p.root())
                                .and_downcast::<gtk::Window>();
                            delete_dialog(w.as_ref(), copy, here.clone());
                        })]));
                    }
                    Some(Ok(o)) => self.opened(&e.item, o, &me),
                },
            }
            self.drawn_letter = Some(facts);
        }
        if let (Some(area), Some(e)) = (&mut self.body, entry)
            && let Some(Ok(o)) = &e.opened
        {
            area.refresh(o.id, &o.doc, &o.pictures, env.renderer, env.assets);
        }
    }

    fn opened(&mut self, item: &MailItem, o: &Opened, me: &str) {
        let subject = if o.letter.subject.is_empty() {
            "(no subject)"
        } else {
            o.letter.subject.as_str()
        };
        self.letter.append(&label(subject, &["title-4"]));
        self.letter.append(&label(
            &format!("From {} to {}", item.from, item.to.join(", ")),
            &[],
        ));
        self.letter
            .append(&label(&crate::ago(Some(item.sent_at)), &["dim-label"]));
        let (words, bad) = trust_words(&o.trust, item, &o.letter);
        self.letter
            .append(&label(&words, if bad { &["error"] } else { &["dim-label"] }));
        let here = &self.here;
        let mut row_buttons = Vec::new();
        if !item.from_system {
            let h = here.clone();
            row_buttons.push(tool("mail-reply-sender-symbolic", "Reply", "", move || {
                h.run(|m| m.reply(false))
            }));
            if item.to.len() > 1 {
                let h = here.clone();
                row_buttons.push(tool(
                    "mail-reply-all-symbolic",
                    "Reply to all",
                    "Reply to the sender and everyone it went to",
                    move || h.run(|m| m.reply(true)),
                ));
            }
        }
        let h = here.clone();
        row_buttons.push(tool("mail-forward-symbolic", "Forward", "", move || {
            h.run(MailWin::forward)
        }));
        let (text, to) = match item.folder {
            MailFolder::Archive => {
                let back = if item.from.eq_ignore_ascii_case(me) && !item.from_system {
                    MailFolder::Sent
                } else {
                    MailFolder::Inbox
                };
                (format!("Back to {}", folder_name(back)), back)
            }
            _ => ("Archive".to_string(), MailFolder::Archive),
        };
        let h = here.clone();
        row_buttons.push(tool(folder_icon(to), &text, "", move || {
            h.run(|m| m.file_away(to))
        }));
        let (h, copy, parent) = (here.clone(), item.copy, self.letter.downgrade());
        row_buttons.push(delete_tool(move || {
            let w = parent
                .upgrade()
                .and_then(|p| p.root())
                .and_downcast::<gtk::Window>();
            delete_dialog(w.as_ref(), copy, h.clone());
        }));
        self.letter.append(&buttons_left(row_buttons));
        if !o.letter.attachments.is_empty() {
            self.letter.append(&label("Attachments", &["heading"]));
            for (n, a) in o.letter.attachments.iter().enumerate() {
                let r = row(8);
                r.append(&label(&format!("{} \u{b7} {}", a.name, size_words(a.size)), &[]));
                if item.attachments.iter().any(|i| i.hash == a.hash) {
                    let h = here.clone();
                    r.append(&tool(
                        "document-save-symbolic",
                        "Save",
                        "Adds it to your transfers, and opens it on arrival",
                        move || h.run(|m| m.save(n)),
                    ));
                } else {
                    r.append(&label("not on the board", &["dim-label"]));
                }
                self.letter.append(&r);
            }
        }
        self.letter
            .append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let area = DocArea::new(Theme {
            size: 16.0,
            ..Theme::default()
        });
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&area.widget)
            .vexpand(true)
            .build();
        self.letter.append(&scroll);
        self.body = Some(area);
    }

    fn compose(&mut self, m: &mut MailWin, env: &mut Env) {
        let ready = m.ready();
        let Some(c) = &mut m.compose else { return };
        if self.editor.as_ref().map(|e| e.0) != Some(c.seq) {
            if let Some((_, v)) = self.editor.take() {
                self.compose_box.remove(&v.widget);
            }
            let v = EditorView::new(self.here.part(|m| m.compose.as_mut().map(|c| &mut c.editor)));
            v.widget.set_vexpand(true);
            self.compose_box.append(&v.widget);
            self.editor = Some((c.seq, v));
            self.drawn_files = None;
            gtk_ui::set_text(&self.to, &c.to);
            gtk_ui::set_text(&self.subject, &c.subject);
            if let Some((_, v)) = &mut self.editor {
                v.refresh(&mut c.editor, env);
            }
            // Who it goes to first, unless a reply already says.
            if c.to.is_empty() {
                self.to.grab_focus();
            }
        }
        gtk_ui::set_text(&self.to, &c.to);
        gtk_ui::set_text(&self.subject, &c.subject);
        gtk_ui::set_text(&self.path, &c.path);
        self.send.set_sensitive(ready);
        let status = if c.sending {
            match &c.stage {
                Stage::Sealing(_) => "Sealing the attachments\u{2026}",
                Stage::Uploading(..) => "Sending the attachments (see Transfers)\u{2026}",
                _ => "Sealing and sending\u{2026}",
            }
        } else {
            ""
        };
        gtk_ui::set_label(&self.status, status);
        for w in [
            self.attach.upcast_ref::<gtk::Widget>(),
            self.path.upcast_ref(),
            self.add.upcast_ref(),
        ] {
            w.set_sensitive(!c.sending);
        }
        let facts = (c.files.clone(), c.sending);
        if self.drawn_files.as_ref() != Some(&facts) {
            gtk_ui::empty(&self.files);
            for (i, f) in c.files.iter().enumerate() {
                let r = row(8);
                let name = f
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                let size = std::fs::metadata(f).map_or(0, |m| m.len());
                r.append(&label(&format!("{name} \u{b7} {}", size_words(size)), &[]));
                if !c.sending {
                    let here = self.here.clone();
                    let b = tool(
                        "list-remove-symbolic",
                        "Remove",
                        "Take this file off the letter",
                        move || here.run(|m| m.remove_file(i)),
                    );
                    b.add_css_class("flat");
                    r.append(&b);
                }
                self.files.append(&r);
            }
            self.drawn_files = Some(facts);
        }
        if let Some((_, v)) = &mut self.editor {
            v.refresh(&mut c.editor, env);
        }
    }
}

/// The Delete button of a letter: it asks first (delete_dialog).
fn delete_tool(on: impl Fn() + 'static) -> gtk::Button {
    let b = tool(
        "user-trash-symbolic",
        "Delete",
        "Delete your copy of this letter",
        on,
    );
    b.add_css_class("destructive-action");
    b
}

/// Buttons in a row at the start of a line.
fn buttons_left(list: Vec<gtk::Button>) -> gtk::Box {
    let r = row(6);
    for b in list {
        r.append(&b);
    }
    r
}

/// "Delete this letter?"
fn delete_dialog(parent: Option<&gtk::Window>, copy: i64, here: Here<MailWin>) {
    let body = column(8);
    pad(&body, 18);
    body.append(&label("Delete this letter?", &["title-4"]));
    body.append(&label("Your copy goes for good. Other people keep theirs.", &[]));
    let holder: Rc<RefCell<Option<gtk::Window>>> = Rc::default();
    let close = {
        let holder = holder.clone();
        move || {
            if let Some(w) = holder.borrow_mut().take() {
                w.destroy();
            }
        }
    };
    let delete = {
        let close = close.clone();
        worded("user-trash-symbolic", "Delete", "", move || {
            here.run(|m| m.delete(copy));
            close();
        })
    };
    delete.add_css_class("destructive-action");
    let keep = worded("window-close-symbolic", "Keep it", "", close.clone());
    body.append(&buttons(vec![keep.clone(), delete]));
    let w = modal(parent, "Delete this letter?", &body, close);
    keep.grab_focus();
    *holder.borrow_mut() = Some(w);
}

/// What the board calls the sender of a letter whose account was erased
/// (thea-store's `FORMER_MEMBER`).
const FORMER_MEMBER: &str = "a former member";

/// What a letter's signature says, checked against remembered keys.
fn trust(item: &MailItem, letter: &Letter, signer: &Signer, keys: &Keys) -> Trust {
    match signer {
        Signer::System if item.from_system => Trust::System,
        // An unsigned letter from a member: nobody vouches for it.
        Signer::System => Trust::NotTheirs,
        Signer::Key(_) if item.from == FORMER_MEMBER && !item.from_system => Trust::Erased,
        Signer::Key(k) => {
            if !letter.from.eq_ignore_ascii_case(&item.from) {
                return Trust::WrongSender(letter.from.clone());
            }
            if item.folder == MailFolder::Sent || item.from.eq_ignore_ascii_case(keys.username()) {
                return match &keys.id {
                    Some(me) if me.public().sign == *k => Trust::Mine,
                    // Signed with keys of ours from before new ones.
                    _ if keys.ever_signed_by(keys.username(), k) => Trust::Mine,
                    _ => Trust::NotTheirs,
                };
            }
            match keys.contact(&item.from) {
                Some(known) if known.sign == *k => Trust::Theirs,
                // Their keys from before a change the member accepted.
                Some(_) if keys.ever_signed_by(&item.from, k) => Trust::Theirs,
                Some(_) => Trust::NotTheirs,
                None => Trust::Checking,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usernames_and_subjects() {
        assert_eq!(usernames(" Pat, ann;Pat ,, Bob "), vec!["Pat", "ann", "Bob"]);
        assert_eq!(prefixed("Re: ", "Lunch"), "Re: Lunch");
        assert_eq!(prefixed("Re: ", "re: Lunch"), "re: Lunch");
    }
}
