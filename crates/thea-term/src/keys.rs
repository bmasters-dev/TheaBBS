//! Keys for private messages in the terminal (M4 step 4.7, e2e.md §3,
//! D-37, D-48).
//!
//! For each board and handle the private keys are kept in one file under
//! `keys/`, locked with the terminal's master key from the system keyring,
//! or, where there is no keyring, with the key passphrase. The board keeps
//! the public keys and a backup locked with the key passphrase (and a
//! recovery code). Other members' public keys are remembered per board,
//! and a change is shown as a warning.

use crate::boards::write_private;
use crate::gtk_ui::Here;
use gtk::prelude::*;
use gtk4 as gtk;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use thea_e2e::{
    Contacts, Identity, Lock, Opened, PublicKeys, Seen, Work, locked_with_master, make_backup, open_backup,
    passphrase_problem, recovery_code, safety_number, unlock_local,
};
use thea_proto::keys::{MyKeys, PublicKeys as WireKeys};
use thea_proto::msg::ToServer;

// ----- the system keyring ------------------------------------------------------

const SERVICE: &str = "thea-term";
/// The terminal's name before the project was renamed (D-70): a master key
/// stored under it is copied to [`SERVICE`] the first time.
const OLD_SERVICE: &str = "retroterm";
const MASTER: &str = "master key";

static MASTER_KEY: OnceLock<Option<String>> = OnceLock::new();

/// Starts asking the system keyring for the master key, made the first
/// time, on its own thread: the keyring may ask the person to unlock it,
/// and the terminal must keep drawing meanwhile. Called once at start.
pub fn ask_keyring() {
    std::thread::spawn(|| {
        MASTER_KEY.get_or_init(|| {
            if std::env::var_os("THEA_TERM_NO_KEYRING").is_some() {
                return None;
            }
            keyring_master()
        });
    });
}

/// Whether the keyring has answered (with a key or with nothing).
fn keyring_answered() -> bool {
    MASTER_KEY.get().is_some()
}

/// The terminal's master key; `None` where there is no keyring (or
/// `THEA_TERM_NO_KEYRING` is set), or while it has not answered yet.
fn master() -> Option<&'static str> {
    MASTER_KEY.get().and_then(|m| m.as_deref())
}

/// Linux and BSD: one item in the Secret Service's default collection.
#[cfg(all(unix, not(target_os = "macos")))]
fn keyring_master() -> Option<String> {
    use secret_service::EncryptionType;
    use secret_service::blocking::SecretService;
    use std::collections::HashMap;
    let ss = SecretService::connect(EncryptionType::Dh).ok()?;
    let collection = ss.get_default_collection().ok()?;
    if collection.is_locked().ok()? {
        collection.unlock().ok()?;
    }
    let attributes = || HashMap::from([("application", SERVICE), ("purpose", MASTER)]);
    if let Some(item) = collection.search_items(attributes()).ok()?.into_iter().next() {
        item.ensure_unlocked().ok()?;
        return String::from_utf8(item.get_secret().ok()?).ok();
    }
    let old = HashMap::from([("application", OLD_SERVICE), ("purpose", MASTER)]);
    let kept = match collection.search_items(old).ok()?.into_iter().next() {
        Some(item) => {
            item.ensure_unlocked().ok()?;
            Some(String::from_utf8(item.get_secret().ok()?).ok()?)
        }
        None => None,
    };
    let m = kept.unwrap_or_else(|| thea_e2e::master_key().to_string());
    collection
        .create_item(
            "thea-term master key",
            attributes(),
            m.as_bytes(),
            true,
            "text/plain",
        )
        .ok()?;
    Some(m)
}

/// Windows: one credential in the Credential Manager.
#[cfg(target_os = "windows")]
fn keyring_master() -> Option<String> {
    let store = windows_native_keyring_store::Store::new().ok()?;
    let store: std::sync::Arc<keyring_core::CredentialStore> = store;
    let entry = keyring_core::Entry::new_in_store(&store, SERVICE, MASTER).ok()?;
    match entry.get_password() {
        Ok(m) => Some(m),
        Err(keyring_core::Error::NoEntry) => {
            let m = thea_e2e::master_key();
            entry.set_password(&m).ok()?;
            Some(m.to_string())
        }
        Err(_) => None,
    }
}

#[cfg(not(any(all(unix, not(target_os = "macos")), target_os = "windows")))]
fn keyring_master() -> Option<String> {
    None
}

// ----- what to do after the board says what it has -----------------------------

/// What the computer has for this board and handle.
#[derive(Debug, PartialEq, Eq)]
pub enum Local {
    /// Nothing usable (missing, damaged, or locked with a master key the
    /// keyring no longer has).
    Nothing,
    /// Opened: these are the public keys.
    Open(PublicKeys),
    /// Locked with the key passphrase.
    Locked,
}

/// The next step after `MyKeys`.
#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    /// Guests and the like: no keys.
    Off,
    /// All is well.
    Ready,
    /// All is well, but there is no backup on the board yet.
    ReadyNoBackup,
    /// The board has no keys: send ours.
    Send,
    /// Ask for the key passphrase to open this computer's copy.
    Unlock,
    /// Keys exist elsewhere with a backup: bring them here.
    Restore,
    /// Keys exist elsewhere and there is no backup.
    NoBackup,
    /// The board has keys other than this computer's.
    Replaced,
    /// Nothing anywhere: make keys.
    Make,
    /// This computer has keys for the handle but the board has none for
    /// the account, as when a handle is used again by a new account (the
    /// guide test's A26): ask before using them.
    Leftover,
}

pub fn next(local: &Local, board: &MyKeys) -> Next {
    if !board.allowed {
        return Next::Off;
    }
    let theirs = board.keys.as_ref().map(|k| PublicKeys {
        enc: k.enc.clone(),
        sign: k.sign.clone(),
    });
    match (local, theirs) {
        (Local::Locked | Local::Open(_), None) if board.backup.is_none() => Next::Leftover,
        (Local::Locked, _) => Next::Unlock,
        (Local::Open(_), None) => Next::Send,
        (Local::Open(mine), Some(t)) if *mine == t => {
            if board.backup.is_some() {
                Next::Ready
            } else {
                Next::ReadyNoBackup
            }
        }
        (Local::Open(_), Some(_)) => Next::Replaced,
        (Local::Nothing, None) => Next::Make,
        (Local::Nothing, Some(_)) if board.backup.is_some() => Next::Restore,
        (Local::Nothing, Some(_)) => Next::NoBackup,
    }
}

// ----- the per-call state --------------------------------------------------------

#[derive(Debug, Default, PartialEq, Eq)]
enum Step {
    #[default]
    Off,
    /// `GetMyKeys` sent.
    Waiting,
    /// The board answered; the system keyring has not yet.
    Keyring,
    Ready,
    Unlock,
    Restore,
    NoBackup,
    Replaced,
    /// Keys from before on this computer, none on the board: ask.
    Leftover,
    /// Set the key passphrase (and make the backup).
    Protect,
    /// Show the recovery code once.
    ShowCode(String),
    /// The member chose "Later": no private messages this call.
    Later,
}

/// What the member types into the key dialogs.
#[derive(Debug, Default)]
struct Form {
    a: String,
    b: String,
    /// The key passphrase now, when changing it.
    current: String,
    code_too: bool,
    /// Shown above the fields.
    note: Option<String>,
    error: Option<String>,
}

/// The safety-number compare in the "Keys" window.
#[derive(Debug)]
enum Compared {
    Asking(String),
    Number(String, String),
    /// No such member, or they have no keys yet.
    NoKeys(String),
}

#[derive(Debug, Default)]
pub struct Keys {
    username: String,
    file: PathBuf,
    contacts_file: PathBuf,
    contacts: Contacts,
    step: Step,
    form: Form,
    pub id: Option<Identity>,
    /// New keys not saved yet (no keyring: they wait for the passphrase).
    pending: Option<Identity>,
    board: Option<MyKeys>,
    /// Contacts whose keys changed: handle and the new keys.
    changed: Vec<(String, PublicKeys)>,
    /// The "Keys" window.
    pub window: bool,
    compare: String,
    compared: Option<Compared>,
    /// A line for the "Keys" window after a change was saved.
    done: Option<String>,
    /// Goes up whenever the remembered contacts change, so windows that
    /// judged signatures judge them again.
    pub contacts_version: u64,
    /// Messages for the board, sent after drawing.
    pub outbox: Vec<ToServer>,
    /// Slow work with a passphrase (scrypt) on its own thread, and what
    /// the dialog says meanwhile (#28).
    job: Option<(&'static str, std::sync::mpsc::Receiver<Done>)>,
}

/// What a key job found.
enum Done {
    Unlocked(Option<Identity>),
    /// The backup opened (and with the passphrase, this computer's copy
    /// was saved), or `None`: nothing opened it.
    Restored(Option<(Identity, Opened, Result<(), String>)>, String),
    Protected {
        /// The new keys that waited for the passphrase, if those were it.
        pending: Option<Identity>,
        kept: Result<(), String>,
        backup: Result<Vec<u8>, String>,
        code: Option<String>,
    },
}

/// Opens this computer's copy with the key passphrase. If that fails but
/// the board's backup opens with it, the passphrase was changed on another
/// computer (or chosen there after a recovery code): this computer's copy
/// is locked with it from now on, so one passphrase works everywhere.
fn unlock_here_or_from_backup(file: &Path, backup: Option<&[u8]>, typed: &str) -> Option<Identity> {
    if let Some(id) = std::fs::read(file)
        .ok()
        .and_then(|b| unlock_local(&b, Lock::Passphrase(typed)).ok())
    {
        return Some(id);
    }
    match open_backup(backup?, typed) {
        Ok((id, Opened::Passphrase)) => keep_at(file, &id, Some(typed)).ok().map(|()| id),
        _ => None,
    }
}

fn wire(k: &PublicKeys) -> WireKeys {
    WireKeys {
        enc: k.enc.clone(),
        sign: k.sign.clone(),
    }
}

/// Keeps keys in `file`, locked with the master key or `pass`. Slow with
/// a passphrase: run it on a job's thread.
fn keep_at(file: &Path, id: &Identity, pass: Option<&str>) -> Result<(), String> {
    let lock = match (master(), pass) {
        (Some(m), _) => Lock::Master(m),
        (None, Some(p)) => Lock::Passphrase(p),
        (None, None) => return Err("There is no keyring and no passphrase to lock the keys with.".into()),
    };
    let data = thea_e2e::lock_local(id, lock, Work::STANDARD).map_err(|e| e.to_string())?;
    save(file, &data).map_err(|e| format!("The keys could not be saved: {e}"))
}

/// Renames `<old>.key`, `<old>.contacts` and `<old>.chat-…` in `dir` to
/// the `new` name, unless a key file under the new name exists already.
fn move_files(dir: &Path, old: &str, new: &str) {
    if dir.join(format!("{new}.key")).exists() {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let prefix = format!("{old}.");
    for e in entries.flatten() {
        let name = e.file_name();
        let Some(rest) = name.to_str().and_then(|n| n.strip_prefix(&prefix)) else {
            continue;
        };
        let _ = std::fs::rename(e.path(), dir.join(format!("{new}.{rest}")));
    }
}

/// Writes through a temporary file, so a crash never leaves half a key.
pub(crate) fn save(path: &Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("new");
    write_private(&tmp, data)?;
    std::fs::rename(&tmp, path)
}

impl Keys {
    /// Where the private chat history with `peer` is kept, sealed.
    pub fn history_file(&self, peer: &str) -> PathBuf {
        let tag = blake3::hash(peer.to_lowercase().as_bytes()).to_hex();
        self.file.with_extension(format!("chat-{}", &tag[..16]))
    }

    /// The member's handle on this board.
    pub fn username(&self) -> &str {
        &self.username
    }

    /// The keys remembered for a contact.
    pub fn contact(&self, username: &str) -> Option<thea_e2e::PublicKeys> {
        self.contacts.get(username).cloned()
    }

    /// Whether a contact's keys changed and the member has not yet
    /// accepted the new ones.
    pub fn is_changed(&self, username: &str) -> bool {
        self.changed.iter().any(|(h, _)| h.eq_ignore_ascii_case(username))
    }

    /// Starts after signing in: asks the board what it has. The files are
    /// named for `board`, the board's key, so the same board under two
    /// addresses (`localhost`, `127.0.0.1`) is one board (#60). Files kept
    /// under `old`, the address they were filed under before, move across.
    pub fn start(config: &Path, board: &str, old: Option<&str>, username: &str) -> Keys {
        let file_name = |b: &str| {
            blake3::hash(format!("{}\n{}", b.to_lowercase(), username.to_lowercase()).as_bytes()).to_hex()
                [..32]
                .to_string()
        };
        let name = file_name(board);
        let dir = config.join("keys");
        if let Some(old) = old.map(file_name).filter(|o| *o != name) {
            move_files(&dir, &old, &name);
        }
        let contacts_file = dir.join(format!("{name}.contacts"));
        let contacts = std::fs::read(&contacts_file)
            .ok()
            .and_then(|b| ciborium::from_reader(b.as_slice()).ok())
            .unwrap_or_default();
        Keys {
            username: username.to_string(),
            file: dir.join(format!("{name}.key")),
            contacts_file,
            contacts,
            step: Step::Waiting,
            outbox: vec![ToServer::GetMyKeys],
            ..Keys::default()
        }
    }

    fn local(&mut self) -> Local {
        let Ok(bytes) = std::fs::read(&self.file) else {
            return Local::Nothing;
        };
        match locked_with_master(&bytes) {
            Ok(false) => Local::Locked,
            Ok(true) => match master().map(|m| unlock_local(&bytes, Lock::Master(m))) {
                Some(Ok(id)) => {
                    let p = id.public();
                    self.id = Some(id);
                    Local::Open(p)
                }
                _ => Local::Nothing,
            },
            Err(_) => Local::Nothing,
        }
    }

    /// Keeps keys on this computer, locked with the master key or `pass`.
    fn keep(&mut self, id: &Identity, pass: Option<&str>) -> Result<(), String> {
        keep_at(&self.file, id, pass)
    }

    /// Runs `work` on its own thread; the dialog shows `doing` until it is
    /// done.
    fn run(&mut self, doing: &'static str, work: impl FnOnce() -> Done + Send + 'static) {
        // The update pass looks for the result a few times a second.
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(work());
        });
        self.form.error = None;
        self.job = Some((doing, rx));
    }

    /// A finished job's result, applied.
    fn finish(&mut self) {
        let Some((_, rx)) = &self.job else { return };
        let done = match rx.try_recv() {
            Ok(d) => d,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.job = None;
                self.form.error = Some("That stopped half way: try again.".into());
                return;
            }
        };
        self.job = None;
        match done {
            Done::Unlocked(Some(id)) => {
                self.id = Some(id);
                self.form = Form::default();
                self.step = Step::Waiting;
                if let Some(m) = self.board.clone() {
                    self.after_unlock(m);
                }
            }
            Done::Unlocked(None) => self.form.error = Some("That is not the key passphrase.".into()),
            Done::Restored(Some((id, Opened::Passphrase, kept)), _) => match kept {
                Ok(()) => {
                    self.send_if_new(&id);
                    self.id = Some(id);
                    self.form = Form::default();
                    self.step = Step::Ready;
                }
                Err(e) => self.form.error = Some(e),
            },
            // The passphrase is forgotten: choose a new one, which locks
            // this computer's copy (without a keyring) and a new backup, so
            // the old passphrase and code retire.
            Done::Restored(Some((id, Opened::Code, _)), _) => {
                self.send_if_new(&id);
                self.form = Form {
                    code_too: true,
                    note: Some("The recovery code worked. Now choose a new key passphrase: the old one and the old code stop working.".into()),
                    ..Form::default()
                };
                if master().is_some() {
                    match self.keep(&id, None) {
                        Ok(()) => self.id = Some(id),
                        Err(e) => self.form.error = Some(e),
                    }
                } else {
                    self.pending = Some(id);
                }
                self.step = Step::Protect;
            }
            Done::Restored(None, typed) => {
                self.form.a = typed;
                self.form.error =
                    Some("That opens nothing: check the key passphrase or the recovery code.".into());
            }
            Done::Protected {
                pending,
                kept,
                backup,
                code,
            } => {
                if let Err(e) = kept {
                    self.pending = pending;
                    self.form.error = Some(e);
                    return;
                }
                if let Some(id) = pending {
                    self.outbox.push(ToServer::PutKeys(wire(&id.public())));
                    self.id = Some(id);
                }
                let changing = self.board.as_ref().is_some_and(|m| m.backup.is_some());
                match backup {
                    Ok(blob) => {
                        self.outbox.push(ToServer::PutKeyBackup(blob));
                        self.form = Form::default();
                        self.done = Some(if changing {
                            "The key passphrase is changed, here and in the backup on the board.".into()
                        } else {
                            "Your keys are backed up on the board.".into()
                        });
                        self.step = match code {
                            Some(c) => Step::ShowCode(c),
                            None => Step::Ready,
                        };
                    }
                    Err(e) => self.form.error = Some(e),
                }
            }
        }
    }

    /// The board's answer to `GetMyKeys`, `PutKeys` or `PutKeyBackup`.
    pub fn my_keys(&mut self, m: MyKeys) {
        let first = matches!(self.step, Step::Waiting | Step::Keyring);
        self.board = Some(m.clone());
        if !first {
            return;
        }
        if !keyring_answered() {
            self.step = Step::Keyring;
            return;
        }
        let local = self.local();
        self.form = Form {
            code_too: true,
            ..Form::default()
        };
        self.step = match next(&local, &m) {
            Next::Off => Step::Off,
            Next::Ready => Step::Ready,
            Next::ReadyNoBackup => Step::Protect,
            Next::Send => {
                if let Local::Open(p) = &local {
                    self.outbox.push(ToServer::PutKeys(wire(p)));
                }
                if m.backup.is_some() {
                    Step::Ready
                } else {
                    Step::Protect
                }
            }
            Next::Unlock => Step::Unlock,
            Next::Restore => Step::Restore,
            Next::NoBackup => Step::NoBackup,
            Next::Replaced => Step::Replaced,
            Next::Leftover => Step::Leftover,
            Next::Make => self.make(),
        };
    }

    /// New keys: kept and sent at once with a keyring, else after the
    /// passphrase is set.
    fn make(&mut self) -> Step {
        let id = match Identity::generate() {
            Ok(id) => id,
            Err(e) => {
                self.form.error = Some(e.to_string());
                return Step::Later;
            }
        };
        if master().is_some() {
            if let Err(e) = self.keep(&id, None) {
                self.form.error = Some(e);
                return Step::Later;
            }
            self.outbox.push(ToServer::PutKeys(wire(&id.public())));
            self.id = Some(id);
        } else {
            self.pending = Some(id);
        }
        Step::Protect
    }

    /// The board's answer to `GetKeys`: remembered, and changes noticed.
    pub fn keys(&mut self, keys: Vec<(String, Option<WireKeys>)>) {
        for (username, k) in keys {
            let asked =
                matches!(&self.compared, Some(Compared::Asking(h)) if h.eq_ignore_ascii_case(&username));
            let Some(k) = k else {
                if asked {
                    self.compared = Some(Compared::NoKeys(username));
                }
                continue;
            };
            let k = PublicKeys {
                enc: k.enc,
                sign: k.sign,
            };
            // Our own keys: the ones open on this computer are the truth,
            // so a change the member made themselves is no warning.
            let own = username.eq_ignore_ascii_case(&self.username)
                && self.id.as_ref().is_some_and(|id| id.public() == k);
            if own {
                self.contacts.accept(&username, &k);
                self.changed.retain(|(h, _)| !h.eq_ignore_ascii_case(&username));
            } else if let Seen::Changed { .. } = self.contacts.see(&username, &k) {
                self.changed.retain(|(h, _)| !h.eq_ignore_ascii_case(&username));
                self.changed.push((username.clone(), k.clone()));
            }
            if asked && let Some(id) = &self.id {
                self.compared = Some(Compared::Number(
                    username.clone(),
                    safety_number(&id.public(), &k),
                ));
            }
        }
        self.save_contacts();
    }

    /// Whether `sign` is a signing key ever accepted for `username`: their
    /// keys now, or keys they had before a change the member accepted.
    pub fn ever_signed_by(&self, username: &str, sign: &[u8]) -> bool {
        self.contacts.ever(username, |k| k.sign == sign)
    }

    fn save_contacts(&mut self) {
        self.contacts_version += 1;
        let mut out = Vec::new();
        if ciborium::into_writer(&self.contacts, &mut out).is_ok() {
            let _ = save(&self.contacts_file, &out);
        }
    }

    /// A short line for the status of private messages.
    pub fn status(&self) -> &'static str {
        match self.step {
            Step::Ready | Step::ShowCode(_) if self.id.is_some() => "Private messages ready",
            Step::Protect if self.id.is_some() && self.board.as_ref().is_some_and(|m| m.backup.is_some()) => {
                "Private messages ready"
            }
            Step::Protect if self.id.is_some() => "Keys not backed up",
            Step::Unlock => "Keys locked",
            Step::Leftover => "Keys from before",
            Step::Later if self.file.exists() => "Keys locked",
            Step::Off | Step::Waiting => "",
            Step::Keyring => "Waiting for the system keyring",
            _ => "No keys on this computer",
        }
    }

    // ----- what the windows ask for ---------------------------------------------

    /// Looks for a finished key job and the system keyring's answer; the
    /// update pass calls this.
    pub fn tick(&mut self) {
        self.finish();
        if self.step == Step::Keyring
            && keyring_answered()
            && let Some(m) = self.board.clone()
        {
            self.my_keys(m);
        }
    }

    /// The dialog's title, while a key dialog is up.
    fn dialog_title(&self) -> Option<&'static str> {
        Some(match &self.step {
            Step::Unlock => "Unlock your keys",
            Step::Restore => "Bring your keys to this computer",
            Step::NoBackup => "Your keys are on another computer",
            Step::Replaced => "The board has other keys for you",
            Step::Leftover => "Keys from before on this computer",
            Step::Protect if self.id.is_some() && self.board.as_ref().is_some_and(|m| m.backup.is_some()) => {
                "Change the key passphrase"
            }
            Step::Protect => "Protect your keys",
            Step::ShowCode(_) => "Your recovery code",
            _ => return None,
        })
    }

    /// Unlock with the passphrase typed.
    fn unlock(&mut self) {
        let file = self.file.clone();
        let typed = self.form.a.clone();
        let backup = self.board.as_ref().and_then(|m| m.backup.clone());
        self.run("Unlocking your keys\u{2026}", move || {
            Done::Unlocked(unlock_here_or_from_backup(&file, backup.as_deref(), &typed))
        });
    }

    /// Tells the board these keys, unless it has them already.
    fn send_if_new(&mut self, id: &Identity) {
        let mine = id.public();
        if self.board.as_ref().and_then(|m| m.keys.clone()) != Some(wire(&mine)) {
            self.outbox.push(ToServer::PutKeys(wire(&mine)));
        }
    }

    /// Once this computer's copy is open, check it against the board.
    fn after_unlock(&mut self, m: MyKeys) {
        let Some(id) = &self.id else { return };
        let p = id.public();
        self.step = match next(&Local::Open(p.clone()), &m) {
            Next::Send | Next::Leftover => {
                self.outbox.push(ToServer::PutKeys(wire(&p)));
                Step::Ready
            }
            Next::Replaced => Step::Replaced,
            Next::ReadyNoBackup => Step::Protect,
            _ => Step::Ready,
        };
    }

    /// "I forgot it".
    fn forgot(&mut self) {
        self.form = Form::default();
        let m = self.board.clone().unwrap_or(MyKeys {
            allowed: true,
            keys: None,
            backup: None,
        });
        self.step = match next(&Local::Nothing, &m) {
            Next::Restore => {
                self.form.note = Some(
                    "Type your recovery code to open the backup on the board. Then you choose a new key passphrase."
                        .into(),
                );
                Step::Restore
            }
            Next::NoBackup | Next::Replaced => Step::NoBackup,
            _ => {
                self.form.code_too = true;
                self.make()
            }
        };
    }

    fn later(&mut self) {
        self.step = Step::Later;
    }

    /// Open the board's backup with what was typed.
    fn restore(&mut self) {
        let blob = self
            .board
            .as_ref()
            .and_then(|m| m.backup.clone())
            .unwrap_or_default();
        let typed = std::mem::take(&mut self.form.a);
        let file = self.file.clone();
        self.run("Opening the backup\u{2026}", move || {
            let opened = open_backup(&blob, &typed).ok().map(|(id, how)| {
                let kept = match how {
                    Opened::Passphrase => keep_at(&file, &id, Some(&typed)),
                    Opened::Code => Ok(()),
                };
                (id, how, kept)
            });
            Done::Restored(opened, typed)
        });
    }

    /// "Make new keys".
    fn make_new(&mut self) {
        self.form = Form {
            code_too: true,
            ..Form::default()
        };
        self.step = self.make();
    }

    /// "Use them": the keys from before are this account's after all.
    fn use_leftover(&mut self) {
        self.form = Form {
            code_too: true,
            ..Form::default()
        };
        self.step = match &self.id {
            Some(id) => {
                self.outbox.push(ToServer::PutKeys(wire(&id.public())));
                Step::Protect
            }
            None => Step::Unlock,
        };
    }

    /// "Make new keys": the old file is kept beside the new one, renamed,
    /// in case it was wanted after all.
    fn retire_leftover(&mut self) {
        let old = self.file.with_extension(format!(
            "old-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs())
        ));
        if let Err(e) = std::fs::rename(&self.file, &old) {
            self.form.error = Some(format!("Could not put the old keys aside: {e}"));
            return;
        }
        self.id = None;
        self.make_new();
    }

    /// "Restore from the backup" (the board has other keys).
    fn go_restore(&mut self) {
        self.form = Form::default();
        self.step = Step::Restore;
    }

    /// "Keep this computer's keys".
    fn keep_these(&mut self) {
        if let Some(id) = &self.id {
            self.outbox.push(ToServer::PutKeys(wire(&id.public())));
        }
        self.step = Step::Protect;
    }

    /// The protect dialog's Save.
    fn save_passphrase(&mut self) {
        self.form.error = None;
        if self.changing() && self.form.current.is_empty() {
            self.form.error = Some("Type the key passphrase you have now first.".into());
        } else if let Some(p) = passphrase_problem(&self.form.a) {
            self.form.error = Some(p.into());
        } else if self.form.a != self.form.b {
            self.form.error = Some("The two passphrases are not the same.".into());
        } else {
            self.protect();
        }
    }

    /// The protect dialog's "Later" (or "Not now").
    fn protect_later(&mut self) {
        self.pending = None;
        self.form = Form::default();
        self.step = if self.id.is_some() {
            Step::Ready
        } else {
            Step::Later
        };
    }

    /// The Keys window's way back into the dialogs after "Later".
    fn set_up_again(&mut self) {
        if let Some(m) = self.board.clone() {
            self.form = Form::default();
            self.step = Step::Waiting;
            self.my_keys(m);
        }
    }

    /// The Keys window's "Back up my keys" or "Change the key passphrase".
    fn change_passphrase(&mut self) {
        self.form = Form {
            code_too: true,
            ..Form::default()
        };
        self.done = None;
        self.step = Step::Protect;
    }

    /// The Keys window's "Show": ask for the other person's keys.
    fn show_number(&mut self) {
        let h = self.compare.trim().to_string();
        if self.id.is_none() || h.is_empty() {
            return;
        }
        self.outbox.push(ToServer::GetKeys {
            usernames: vec![h.clone()],
        });
        self.compared = Some(Compared::Asking(h));
    }

    /// A contact's changed keys: accept them, or not now.
    fn answer_changed(&mut self, accept: bool) {
        if self.changed.is_empty() {
            return;
        }
        let (username, keys) = self.changed.remove(0);
        if accept {
            self.contacts.accept(&username, &keys);
            self.save_contacts();
        }
    }

    /// Changing the passphrase of open keys that have a backup (not
    /// choosing a new one after the recovery code).
    fn changing(&self) -> bool {
        self.pending.is_none() && self.id.is_some() && self.board.as_ref().is_some_and(|m| m.backup.is_some())
    }

    fn protect(&mut self) {
        // When changing, the passphrase now must open the backup first, so
        // nobody at an unattended terminal can change it (#58).
        let check = self
            .changing()
            .then(|| {
                let blob = self.board.as_ref().and_then(|m| m.backup.clone())?;
                Some((blob, std::mem::take(&mut self.form.current)))
            })
            .flatten();
        let pass = std::mem::take(&mut self.form.a);
        self.form.b.clear();
        let code = if self.form.code_too {
            recovery_code().ok()
        } else {
            None
        };
        // New keys waiting for the passphrase are saved here first. Without
        // a keyring this computer's copy is locked with the passphrase too:
        // lock it with the new one, or the next call's Unlock would still
        // want the old one. The job works on its own copy of the keys, so
        // the open ones stay in use meanwhile.
        let pending = self.pending.take();
        let (id, lock_here) = match (&pending, &self.id) {
            (Some(p), _) => (p.duplicate(), true),
            (None, Some(id)) => (id.duplicate(), master().is_none()),
            (None, None) => return,
        };
        let id = match id {
            Ok(id) => id,
            Err(e) => {
                self.pending = pending;
                self.form.error = Some(e.to_string());
                return;
            }
        };
        let file = self.file.clone();
        self.run("Locking your keys\u{2026}", move || {
            if let Some((blob, current)) = check
                && !matches!(open_backup(&blob, &current), Ok((_, Opened::Passphrase)))
            {
                let no = "That is not the key passphrase you have now.".to_string();
                return Done::Protected {
                    pending,
                    kept: Err(no.clone()),
                    backup: Err(no),
                    code: None,
                };
            }
            let kept = if lock_here {
                keep_at(&file, &id, Some(&pass))
            } else {
                Ok(())
            };
            let backup = match &kept {
                Ok(()) => make_backup(&id, &pass, code.as_deref(), Work::STANDARD).map_err(|e| e.to_string()),
                Err(e) => Err(e.clone()),
            };
            Done::Protected {
                pending,
                kept,
                backup,
                code,
            }
        });
    }
}

/// The step's kind without borrowing it (the dialog changes the step).
enum Kind {
    None,
    Unlock,
    Restore,
    NoBackup,
    Replaced,
    Leftover,
    Protect,
    ShowCode(String),
}

impl Step {
    fn clone_kind(&self) -> Kind {
        match self {
            Step::Unlock => Kind::Unlock,
            Step::Restore => Kind::Restore,
            Step::NoBackup => Kind::NoBackup,
            Step::Replaced => Kind::Replaced,
            Step::Leftover => Kind::Leftover,
            Step::Protect => Kind::Protect,
            Step::ShowCode(c) => Kind::ShowCode(c.clone()),
            _ => Kind::None,
        }
    }
}

// ----- the windows (GTK4) --------------------------------------------------------

/// The key dialogs, the "keys changed" warning and the Keys window, over
/// the main window.
#[derive(Debug, Default)]
pub struct KeysUi {
    dialog: Option<Dialog>,
    warning: Option<(String, gtk::Window)>,
    window: Option<KeysWindow>,
}

/// The key dialog now up: what it shows, and the parts that change.
#[derive(Debug)]
struct Dialog {
    shape: String,
    window: gtk::Window,
    error: gtk::Label,
    /// The protect dialog's line about what saving does.
    saving: Option<gtk::Label>,
}

#[derive(Debug)]
struct KeysWindow {
    window: gtk::Window,
    body: gtk::Box,
    show: gtk::Button,
    compare: gtk::Entry,
    shape: String,
}

fn here() -> Here<Keys> {
    Here::new(|a: &mut crate::App| a.online.as_mut()?.keys.as_mut())
}

impl KeysUi {
    /// Brings the windows up to date (`keys` is `None` once signed out).
    pub fn refresh(&mut self, keys: Option<&mut Keys>, board: &str, parent: &gtk::Window) {
        let Some(k) = keys else {
            *self = KeysUi::default();
            return;
        };
        self.dialog(k, board, parent);
        self.warning(k, parent);
        self.keys_window(k, parent);
    }

    fn dialog(&mut self, k: &Keys, board: &str, parent: &gtk::Window) {
        let Some(title) = k.dialog_title() else {
            if let Some(d) = self.dialog.take() {
                d.window.destroy();
            }
            return;
        };
        let shape = format!(
            "{title} {:?} {} {:?} {}",
            k.step,
            k.job.is_some(),
            k.form.note,
            k.changing()
        );
        if self.dialog.as_ref().is_none_or(|d| d.shape != shape) {
            if let Some(d) = self.dialog.take() {
                d.window.destroy();
            }
            self.dialog = Some(Dialog::build(k, title, board, parent, shape));
        }
        if let Some(d) = &self.dialog {
            let e = k.form.error.as_deref().unwrap_or("");
            if d.error.text() != e {
                d.error.set_text(e);
            }
            d.error.set_visible(!e.is_empty());
            if let Some(l) = &d.saving {
                l.set_text(if k.form.code_too {
                    "When you save, the old key passphrase and the old recovery code stop working."
                } else {
                    "When you save, the old key passphrase and the old recovery code stop working, and there will be no recovery code at all."
                });
            }
        }
    }

    fn warning(&mut self, k: &Keys, parent: &gtk::Window) {
        use crate::gtk_ui::{OK_ICON, buttons, column, label, modal, pad, worded};
        let Some((username, _)) = k.changed.first() else {
            if let Some((_, w)) = self.warning.take() {
                w.destroy();
            }
            return;
        };
        if self.warning.as_ref().is_some_and(|(h, _)| h == username) {
            return;
        }
        if let Some((_, w)) = self.warning.take() {
            w.destroy();
        }
        let body = column(8);
        pad(&body, 18);
        body.set_width_request(440);
        body.append(&label(&format!(
            "{username}'s keys are not the ones this computer saw before. Usually {username} made new keys on a new computer. It could also mean someone is trying to read your private messages to {username}."
        ), &[]));
        body.append(&label(&format!(
            "Ask {username} by voice or in person, and compare your safety number in Window, Keys, before sending anything private."
        ), &[]));
        let accept = worded(OK_ICON, &format!("Accept {username}'s new keys"), "", || {
            here().run(|k| k.answer_changed(true))
        });
        let not_now = worded(LATER, "Not now", "", || here().run(|k| k.answer_changed(false)));
        body.append(&buttons(vec![accept, not_now.clone()]));
        let w = modal(Some(parent), "A contact's keys changed", &body, || {
            here().run(|k| k.answer_changed(false))
        });
        w.set_modal(false);
        not_now.grab_focus();
        self.warning = Some((username.clone(), w));
    }

    fn keys_window(&mut self, k: &mut Keys, parent: &gtk::Window) {
        if !k.window {
            if let Some(w) = self.window.take() {
                w.window.destroy();
            }
            return;
        }
        let w = self.window.get_or_insert_with(|| KeysWindow::build(parent));
        let shape = format!(
            "{} {} {:?} {:?} {:?} {:?} {:?}",
            k.id.is_some(),
            k.file.exists(),
            k.step,
            k.board
                .as_ref()
                .map(|m| (m.allowed, m.keys.is_some(), m.backup.is_some())),
            k.done,
            k.compared,
            k.id.as_ref().map(|i| i.public().enc.len()),
        );
        if shape != w.shape {
            w.fill(k);
            w.shape = shape;
        }
        crate::gtk_ui::set_text(&w.compare, &k.compare);
        w.show
            .set_sensitive(k.id.is_some() && !k.compare.trim().is_empty());
    }
}

impl Dialog {
    fn build(k: &Keys, title: &str, board: &str, parent: &gtk::Window, shape: String) -> Dialog {
        use crate::gtk_ui::{OK_ICON, buttons, column, label, modal, pad, row, worded};
        let body = column(8);
        pad(&body, 18);
        body.set_width_request(460);
        let error = label("", &["error"]);
        let mut saving = None;
        let mut first: Option<gtk::Widget> = None;
        // A secret field that keeps the form up to date; Enter runs `enter`.
        let secret = |hint: &str, now: &str, set: fn(&mut Form, String), enter: Option<fn(&mut Keys)>| {
            let e = gtk::PasswordEntry::builder()
                .text(now)
                .placeholder_text(hint)
                .show_peek_icon(true)
                .hexpand(true)
                .build();
            e.connect_changed(move |e| {
                let t = e.text().to_string();
                here().run(|k| set(&mut k.form, t));
            });
            if let Some(f) = enter {
                e.connect_activate(move |_| here().run(f));
            }
            e
        };
        let cancel: fn(&mut Keys);
        if let Some((doing, _)) = &k.job {
            let r = row(8);
            r.append(&gtk::Spinner::builder().spinning(true).build());
            r.append(&label(doing, &[]));
            body.append(&r);
            cancel = |_| {};
        } else {
            match k.step.clone_kind() {
                Kind::Unlock => {
                    body.append(&label(&format!(
                        "Your keys for {board} are locked with your key passphrase (this computer has no system keyring). Type it to read and send private messages this visit."
                    ), &[]));
                    let e = secret("key passphrase", &k.form.a, |f, t| f.a = t, Some(Keys::unlock));
                    body.append(&e);
                    first = Some(e.upcast());
                    body.append(&buttons(vec![
                        worded(LATER, "Later", "", || here().run(Keys::later)),
                        worded("dialog-question-symbolic", "I forgot it", "", || {
                            here().run(Keys::forgot)
                        }),
                        suggested(worded(UNLOCK, "Unlock", "", || here().run(Keys::unlock))),
                    ]));
                    cancel = Keys::later;
                }
                Kind::Restore => {
                    let text = k.form.note.clone().unwrap_or_else(|| format!(
                        "You have keys for {board} on another computer. Type your key passphrase, or your recovery code, to bring them here."
                    ));
                    body.append(&label(&text, &[]));
                    let e = secret(
                        "key passphrase or recovery code",
                        &k.form.a,
                        |f, t| f.a = t,
                        Some(Keys::restore),
                    );
                    body.append(&e);
                    first = Some(e.upcast());
                    body.append(&buttons(vec![
                        worded(LATER, "Later", "", || here().run(Keys::later)),
                        worded(
                            NEW_KEYS,
                            "Make new keys",
                            "Private mail sent to your old keys can't be read with new ones",
                            || here().run(Keys::make_new),
                        ),
                        suggested(worded(RESTORE, "Restore", "", || here().run(Keys::restore))),
                    ]));
                    cancel = Keys::later;
                }
                Kind::NoBackup => {
                    body.append(&label(
                        "Your keys were made on another computer and never backed up to the board. Sign in from that computer and choose Window, Keys to back them up. Or make new keys here: private mail sent to the old keys can't be read with them.",
                        &[],
                    ));
                    body.append(&buttons(vec![
                        worded(LATER, "Later", "", || here().run(Keys::later)),
                        worded(NEW_KEYS, "Make new keys", "", || here().run(Keys::make_new)),
                    ]));
                    cancel = Keys::later;
                }
                Kind::Replaced => {
                    body.append(&label(
                        "The board has different keys for you, made on another computer. You can bring those here from their backup, or keep this computer's keys (the other computer's then stop working for new mail).",
                        &[],
                    ));
                    let restore = worded(RESTORE, "Restore from the backup", "", || {
                        here().run(Keys::go_restore)
                    });
                    restore.set_sensitive(k.board.as_ref().is_some_and(|m| m.backup.is_some()));
                    body.append(&buttons(vec![
                        worded(LATER, "Later", "", || here().run(Keys::later)),
                        worded("computer-symbolic", "Keep this computer's keys", "", || {
                            here().run(Keys::keep_these)
                        }),
                        restore,
                    ]));
                    cancel = Keys::later;
                }
                Kind::Leftover => {
                    body.append(&label(&format!(
                        "This computer has keys for {} on {board} from before, but the board has none for your account. That happens when a username is used again by a new account. Make new keys for this account (the old ones are kept beside them, renamed), or use the old ones if they really are this account's.",
                        k.username
                    ), &[]));
                    body.append(&buttons(vec![
                        worded(LATER, "Later", "", || here().run(Keys::later)),
                        worded(RESTORE, "Use the old keys", "", || here().run(Keys::use_leftover)),
                        worded(NEW_KEYS, "Make new keys", "", || {
                            here().run(Keys::retire_leftover)
                        }),
                    ]));
                    cancel = Keys::later;
                }
                Kind::Protect => {
                    body.append(&label(&format!(
                        "Choose a key passphrase. It locks the copy of your keys kept on {board}, so you can read your private mail on another computer. The board never sees it, and nobody can reset it."
                    ), &[]));
                    if let Some(n) = &k.form.note {
                        body.append(&label(n, &["heading"]));
                    }
                    if master().is_none() {
                        body.append(&label(
                            "This computer has no system keyring, so the passphrase also unlocks your keys here, once per visit.",
                            &[],
                        ));
                    }
                    let changing = k.changing();
                    if changing {
                        let e = secret(
                            "the key passphrase you have now",
                            &k.form.current,
                            |f, t| f.current = t,
                            None,
                        );
                        body.append(&e);
                        first = Some(e.upcast());
                    }
                    let e = secret(
                        if changing {
                            "the new key passphrase (a few words)"
                        } else {
                            "key passphrase (a few words)"
                        },
                        &k.form.a,
                        |f, t| f.a = t,
                        None,
                    );
                    body.append(&e);
                    if first.is_none() {
                        first = Some(e.upcast());
                    }
                    body.append(&secret(
                        "the same again",
                        &k.form.b,
                        |f, t| f.b = t,
                        Some(Keys::save_passphrase),
                    ));
                    let code = gtk::CheckButton::builder()
                        .label("Also make a recovery code, in case I forget the passphrase")
                        .active(k.form.code_too)
                        .build();
                    code.connect_toggled(|c| {
                        let on = c.is_active();
                        here().run(|k| k.form.code_too = on);
                    });
                    body.append(&code);
                    if k.id.is_some() && k.board.as_ref().is_some_and(|m| m.backup.is_some()) {
                        let l = label("", &[]);
                        body.append(&l);
                        saving = Some(l);
                    }
                    let later = if k.pending.is_some() {
                        "Not now (no keys yet)"
                    } else {
                        "Later"
                    };
                    body.append(&buttons(vec![
                        worded(LATER, later, "", || here().run(Keys::protect_later)),
                        suggested(worded("document-save-symbolic", "Save", "", || {
                            here().run(Keys::save_passphrase)
                        })),
                    ]));
                    cancel = Keys::protect_later;
                }
                Kind::ShowCode(code) => {
                    body.append(&label(
                        "This code opens your key backup if you forget the passphrase. Write it down or print it, and keep it somewhere safe. It is shown only now.",
                        &[],
                    ));
                    let c = label(&code, &["monospace", "title-2"]);
                    c.set_selectable(true);
                    c.set_margin_top(6);
                    c.set_margin_bottom(6);
                    body.append(&c);
                    let copy = {
                        let code = code.clone();
                        let c = c.clone();
                        worded("edit-copy-symbolic", "Copy", "", move || {
                            c.clipboard().set_text(&code)
                        })
                    };
                    body.append(&buttons(vec![
                        copy,
                        suggested(worded(OK_ICON, "I have written it down", "", || {
                            here().run(|k| k.step = Step::Ready)
                        })),
                    ]));
                    cancel = |_| {};
                }
                Kind::None => cancel = |_| {},
            }
        }
        error.set_visible(false);
        body.append(&error);
        let window = modal(Some(parent), title, &body, move || here().run(cancel));
        if let Some(f) = first {
            f.grab_focus();
        }
        Dialog {
            shape,
            window,
            error,
            saving,
        }
    }
}

/// The icon of "Later" and "Not now".
const LATER: &str = "document-open-recent-symbolic";
/// The icon of unlocking keys.
const UNLOCK: &str = "changes-allow-symbolic";
/// The icon of bringing keys back from a backup, or using older ones.
const RESTORE: &str = "document-revert-symbolic";
/// The icon of making new keys.
const NEW_KEYS: &str = "thea-key-new-symbolic";

fn suggested(b: gtk::Button) -> gtk::Button {
    b.add_css_class("suggested-action");
    b
}

impl KeysWindow {
    fn build(parent: &gtk::Window) -> KeysWindow {
        use crate::gtk_ui::{column, label, pad, row, tool};
        let root = column(8);
        pad(&root, 16);
        root.set_width_request(480);
        let body = column(8);
        root.append(&body);
        root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        root.append(&label(
            "Safety number: compare it with the other person by voice or in person. If both of you see the same number, nobody is in the middle.",
            &[],
        ));
        let r = row(8);
        let compare = gtk::Entry::builder()
            .placeholder_text("their username")
            .hexpand(true)
            .build();
        compare.connect_changed(|e| {
            let t = e.text().to_string();
            here().run(|k| k.compare = t);
        });
        compare.connect_activate(|_| here().run(Keys::show_number));
        r.append(&compare);
        let show = tool(
            "system-search-symbolic",
            "Show",
            "Shows your safety number with them (Enter)",
            || here().run(Keys::show_number),
        );
        r.append(&show);
        root.append(&r);
        let window = gtk::Window::builder()
            .title("Keys")
            .transient_for(parent)
            .destroy_with_parent(true)
            .resizable(false)
            .child(&root)
            .build();
        window.connect_close_request(|_| {
            here().run(|k| k.window = false);
            gtk::glib::Propagation::Stop
        });
        window.present();
        KeysWindow {
            window,
            body,
            show,
            compare,
            shape: String::new(),
        }
    }

    /// The parts that change: the keys here, the backup, the last compare.
    fn fill(&self, k: &Keys) {
        use crate::gtk_ui::{empty, label, tool};
        empty(&self.body);
        match &k.id {
            Some(id) => {
                self.body.append(&label(
                    "Your keys for private messages are on this computer.",
                    &[],
                ));
                let enc = &id.public().enc;
                self.body.append(&label(
                    &format!("Your key: {}\u{2026}", &enc[..24.min(enc.len())]),
                    &["dim-label"],
                ));
            }
            None if k.file.exists() => self
                .body
                .append(&label("Your keys on this computer are locked.", &[])),
            None => self.body.append(&label(
                "There are no keys on this computer for this board yet.",
                &[],
            )),
        }
        // After "Later" or "Not now": the way back into the dialogs.
        if k.id.is_none()
            && matches!(k.step, Step::Later)
            && let Some(m) = &k.board
            && m.allowed
        {
            let (icon, text) = if k.file.exists() {
                (UNLOCK, "Unlock my keys")
            } else if m.keys.is_some() {
                (RESTORE, "Bring my keys here")
            } else {
                (NEW_KEYS, "Set up my keys")
            };
            let b = tool(icon, text, "", || here().run(Keys::set_up_again));
            b.set_halign(gtk::Align::Start);
            self.body.append(&b);
        }
        if let Some(d) = &k.done {
            self.body.append(&label(d, &["success"]));
        }
        let backed_up = k.board.as_ref().is_some_and(|m| m.backup.is_some());
        self.body.append(&label(
            if backed_up {
                "A locked backup is on the board."
            } else {
                "There is no backup on the board."
            },
            &[],
        ));
        if k.id.is_some() {
            let (icon, text) = if backed_up {
                ("dialog-password-symbolic", "Change the key passphrase")
            } else {
                ("document-save-symbolic", "Back up my keys")
            };
            let b = tool(icon, text, "", || here().run(Keys::change_passphrase));
            b.set_halign(gtk::Align::Start);
            self.body.append(&b);
        }
        match &k.compared {
            Some(Compared::Asking(h)) => self.body.append(&label(
                &format!("Asking the board for {h}'s keys\u{2026}"),
                &["dim-label"],
            )),
            Some(Compared::Number(h, n)) => {
                self.body.append(&label(&format!("With {h}:"), &[]));
                let l = label(n, &["monospace", "title-3"]);
                l.set_selectable(true);
                // Large digits: fewer of them to a line.
                l.set_max_width_chars(30);
                self.body.append(&l);
            }
            Some(Compared::NoKeys(h)) => self.body.append(&label(
                &format!("{h} has no keys on this board (or there is no member by that name)."),
                &[],
            )),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn board(keys: Option<&PublicKeys>, backup: bool) -> MyKeys {
        MyKeys {
            allowed: true,
            keys: keys.map(wire),
            backup: backup.then(|| vec![1]),
        }
    }

    #[test]
    fn what_happens_after_logging_in() {
        let mine = Identity::generate().unwrap().public();
        let other = Identity::generate().unwrap().public();
        let open = Local::Open(mine.clone());
        assert_eq!(
            next(
                &Local::Nothing,
                &MyKeys {
                    allowed: false,
                    keys: None,
                    backup: None
                }
            ),
            Next::Off
        );
        assert_eq!(next(&Local::Nothing, &board(None, false)), Next::Make);
        assert_eq!(next(&Local::Nothing, &board(Some(&other), true)), Next::Restore);
        assert_eq!(next(&Local::Nothing, &board(Some(&other), false)), Next::NoBackup);
        assert_eq!(next(&Local::Locked, &board(Some(&mine), true)), Next::Unlock);
        assert_eq!(next(&open, &board(None, false)), Next::Leftover);
        assert_eq!(next(&Local::Locked, &board(None, false)), Next::Leftover);
        assert_eq!(next(&open, &board(Some(&mine), true)), Next::Ready);
        assert_eq!(next(&open, &board(Some(&mine), false)), Next::ReadyNoBackup);
        assert_eq!(next(&open, &board(Some(&other), true)), Next::Replaced);
    }

    #[test]
    fn a_passphrase_chosen_elsewhere_unlocks_here_too() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("keys").join("x.key");
        let id = Identity::generate().unwrap();
        // This computer: the old passphrase. The board: a backup under the
        // new one, chosen on another computer after the recovery code.
        keep_at(&file, &id, Some("old harbor words")).unwrap();
        let backup = make_backup(&id, "new harbor words", None, Work::LIGHT).unwrap();
        assert!(unlock_here_or_from_backup(&file, Some(&backup), "wrong words").is_none());
        let opened = unlock_here_or_from_backup(&file, Some(&backup), "new harbor words").unwrap();
        assert_eq!(opened.public(), id.public());
        // From now on this computer's copy opens with the new one.
        let here = std::fs::read(&file).unwrap();
        assert!(unlock_local(&here, Lock::Passphrase("new harbor words")).is_ok());
        assert!(unlock_local(&here, Lock::Passphrase("old harbor words")).is_err());
    }

    #[test]
    fn key_files_are_replaced_whole() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("keys").join("x.key");
        save(&p, b"one").unwrap();
        save(&p, b"two").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"two");
        assert!(!p.with_extension("new").exists());
    }

    #[test]
    fn keys_filed_under_an_address_move_to_the_board_key() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("keys");
        // Filed under the address, as before #60.
        let before = Keys::start(d.path(), "localhost:28800", None, "Ann");
        save(&before.file, b"keys").unwrap();
        save(&before.contacts_file, b"contacts").unwrap();
        save(&before.history_file("Bob"), b"chat").unwrap();
        save(&dir.join("someone-else.key"), b"other").unwrap();

        let after = Keys::start(d.path(), "0a59:0092", Some("localhost:28800"), "Ann");
        assert_ne!(after.file, before.file);
        assert_eq!(std::fs::read(&after.file).unwrap(), b"keys");
        assert_eq!(std::fs::read(&after.contacts_file).unwrap(), b"contacts");
        assert_eq!(std::fs::read(after.history_file("Bob")).unwrap(), b"chat");
        assert!(!before.file.exists());
        assert!(dir.join("someone-else.key").exists(), "other files stay");

        // The same board under another address finds them by its key.
        let other = Keys::start(d.path(), "0a59:0092", Some("127.0.0.1:28800"), "Ann");
        assert_eq!(other.file, after.file);
        assert_eq!(std::fs::read(&other.file).unwrap(), b"keys");
    }
}
