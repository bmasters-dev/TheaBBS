//! Downloads (M5 step 5.3, protocol.md §8): the queue, kept on disk per
//! board and user so it outlives the call; the file on its way, written
//! into a partial file named for the file's id and hash and renamed into
//! place when the hash matches; and the Transfers window that shows them.

use crate::gtk_ui::Here;
use gtk::prelude::*;
use gtk4 as gtk;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Instant;
use thea_proto::files::FileInfo;
use thea_proto::msg::ToServer;
use thea_proto::transfer::{CHUNK, TransferAsk, TransferNews, WINDOW};

#[derive(Debug)]
pub enum State {
    Waiting,
    Running { have: u64, since: Instant, from: u64 },
    Done(PathBuf),
    Failed(String),
}

#[derive(Debug)]
pub struct Item {
    /// The board's file; below zero a mail attachment (`-id`).
    pub file: i64,
    pub name: String,
    pub size: u64,
    pub hash: Vec<u8>,
    pub state: State,
    /// For a mail attachment: the key that opens it once here. Never kept
    /// on disk: an attachment's place in the queue lasts for the session.
    pub key: Option<zeroize::Zeroizing<String>>,
}

#[derive(Debug)]
pub enum UpState {
    /// Working out its hash.
    Hashing,
    Waiting,
    /// Offered; waiting for the board's go-ahead.
    Offered,
    Sending {
        sent: u64,
        received: u64,
        since: Instant,
        from: u64,
    },
    /// In the library; `true` while it waits for the admin.
    Done(bool),
    Failed(String),
}

/// A file going up.
#[derive(Debug)]
pub struct Upload {
    pub id: u64,
    pub library: i64,
    pub library_title: String,
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    pub hash: Vec<u8>,
    pub title: String,
    pub description: Vec<u8>,
    pub state: UpState,
    /// A sealed mail attachment, not a file for a library.
    pub attachment: bool,
}

/// A file's size and hash, worked out on a thread.
type Hashed = std::io::Result<(u64, [u8; 32])>;

/// A folder name of its own for one copy, so the file inside keeps its
/// name.
fn copy_name(id: u64) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!("{}-{id}-{nanos}", std::process::id())
}

/// What the uploads file keeps.
#[derive(Debug, Serialize, Deserialize)]
struct SavedUp {
    library: i64,
    library_title: String,
    path: PathBuf,
    name: String,
    size: u64,
    hash: Vec<u8>,
    title: String,
    description: Vec<u8>,
    /// Why the board refused it: it waits for Retry, not the next call.
    #[serde(default)]
    refused: Option<String>,
}

/// What the member chose in the Files window.
#[derive(Debug, Clone)]
pub struct UploadRequest {
    pub library: i64,
    pub library_title: String,
    pub path: PathBuf,
    pub title: String,
    pub description: Vec<u8>,
    /// A sealed mail attachment (the library and words are left out).
    pub attachment: bool,
    /// Send a copy without the camera's notes (#76).
    pub strip: bool,
}

/// What the queue file keeps of an item: those not done yet.
#[derive(Debug, Serialize, Deserialize)]
struct Saved {
    file: i64,
    name: String,
    size: u64,
    hash: Vec<u8>,
    /// Why the board refused it: it waits for Retry, not the next call.
    #[serde(default)]
    refused: Option<String>,
}

/// The file on its way.
struct Active {
    file: i64,
    out: std::fs::File,
    partial: PathBuf,
    hasher: blake3::Hasher,
    have: u64,
    size: u64,
    hash: Vec<u8>,
}

pub struct Transfers {
    pub items: Vec<Item>,
    pub uploads: Vec<Upload>,
    next_upload: u64,
    /// Hashes being worked out, by upload id.
    hashing: Vec<(u64, Receiver<Hashed>)>,
    /// The file going up, open for reading.
    sending: Option<(u64, std::fs::File)>,
    /// Libraries an upload just landed in, for Files windows to show it.
    pub landed: Vec<i64>,
    /// Files whose download the board just counted, for Files windows.
    pub counted: Vec<i64>,
    queue_file: PathBuf,
    /// Where downloads land.
    pub folder: PathBuf,
    /// The Transfers window's channel, while it is open.
    channel: Option<u32>,
    asked_window: bool,
    active: Option<Active>,
    /// Messages for the board: `OpenTransfers` on channel 0, the rest on
    /// the Transfers window's channel.
    pub outbox: Vec<(Option<u32>, ToServer)>,
}

impl std::fmt::Debug for Transfers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Transfers")
            .field("items", &self.items.len())
            .field("channel", &self.channel)
            .finish_non_exhaustive()
    }
}

/// The Downloads folder: `THEA_TERM_DOWNLOADS`, else the desktop's own
/// (`XDG_DOWNLOAD_DIR`, or `user-dirs.dirs`), else `~/Downloads`.
pub fn downloads_folder(config_home: &Path) -> PathBuf {
    if let Some(d) = std::env::var_os("THEA_TERM_DOWNLOADS") {
        return PathBuf::from(d);
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    if let Some(d) = std::env::var_os("XDG_DOWNLOAD_DIR") {
        return PathBuf::from(d);
    }
    // user-dirs.dirs lives in the desktop's config folder, beside ours.
    let dirs = config_home
        .parent()
        .map(|p| p.join("user-dirs.dirs"))
        .and_then(|p| std::fs::read_to_string(p).ok());
    if let Some(line) = dirs.as_deref().and_then(|t| {
        t.lines()
            .find(|l| l.trim_start().starts_with("XDG_DOWNLOAD_DIR="))
    }) {
        let v = line
            .split_once('=')
            .map_or("", |(_, v)| v)
            .trim()
            .trim_matches('"');
        let v = v.replace("$HOME", &home.to_string_lossy());
        if !v.is_empty() {
            return PathBuf::from(v);
        }
    }
    home.join("Downloads")
}

/// A name from the board made safe to use as a file name here.
pub fn safe_name(name: &str, file: i64) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let clean = clean.trim().trim_start_matches('.').trim().to_string();
    if clean.is_empty() {
        format!("download-{file}")
    } else {
        clean
    }
}

/// `name` in `folder`, or `name (2)`, `name (3)`… if taken: nothing is
/// ever overwritten (plan-m5 Q2).
pub fn free_path(folder: &Path, name: &str) -> PathBuf {
    let first = folder.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, format!(".{e}")),
        _ => (name, String::new()),
    };
    (2..)
        .map(|n| folder.join(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl Transfers {
    /// The queue of a user on a board (`board` is its key, or its address
    /// until the key is known), with downloads in `folder`.
    pub fn start(config: &Path, board: &str, username: &str, folder: PathBuf) -> Transfers {
        let name = blake3::hash(format!("{}\n{}", board.to_lowercase(), username.to_lowercase()).as_bytes())
            .to_hex()[..32]
            .to_string();
        let queue_file = config.join("transfers").join(format!("{name}.queue"));
        let saved: Vec<Saved> = std::fs::read(&queue_file)
            .ok()
            .and_then(|b| ciborium::from_reader(b.as_slice()).ok())
            .unwrap_or_default();
        let mut t = Transfers {
            items: saved
                .into_iter()
                .map(|s| Item {
                    file: s.file,
                    name: s.name,
                    size: s.size,
                    hash: s.hash,
                    state: s.refused.map_or(State::Waiting, State::Failed),
                    key: None,
                })
                .collect(),
            uploads: Vec::new(),
            next_upload: 1,
            hashing: Vec::new(),
            sending: None,
            landed: Vec::new(),
            counted: Vec::new(),
            queue_file,
            folder,
            channel: None,
            asked_window: false,
            active: None,
            outbox: Vec::new(),
        };
        let ups: Vec<SavedUp> = std::fs::read(t.queue_file.with_extension("uploads"))
            .ok()
            .and_then(|b| ciborium::from_reader(b.as_slice()).ok())
            .unwrap_or_default();
        for u in ups {
            let id = t.next_upload;
            t.next_upload += 1;
            t.uploads.push(Upload {
                id,
                library: u.library,
                library_title: u.library_title,
                path: u.path,
                name: u.name,
                size: u.size,
                hash: u.hash,
                title: u.title,
                description: u.description,
                state: u.refused.map_or(UpState::Waiting, UpState::Failed),
                attachment: false,
            });
        }
        t.pump();
        t
    }

    fn save_uploads(&self) {
        let saved: Vec<SavedUp> = self
            .uploads
            .iter()
            .filter(|u| !u.attachment && !matches!(u.state, UpState::Done(_) | UpState::Hashing))
            .map(|u| SavedUp {
                library: u.library,
                library_title: u.library_title.clone(),
                path: u.path.clone(),
                name: u.name.clone(),
                size: u.size,
                hash: u.hash.clone(),
                title: u.title.clone(),
                description: u.description.clone(),
                refused: match &u.state {
                    UpState::Failed(why) => Some(why.clone()),
                    _ => None,
                },
            })
            .collect();
        let mut bytes = Vec::new();
        if ciborium::into_writer(&saved, &mut bytes).is_ok() {
            if let Some(d) = self.queue_file.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(self.queue_file.with_extension("uploads"), bytes);
        }
        self.prune_copies();
    }

    /// Where copies without the camera's notes wait to be sent.
    fn copies_dir(&self) -> PathBuf {
        self.queue_file.with_extension("clean")
    }

    /// Deletes the copies no upload still needs.
    fn prune_copies(&self) {
        let dir = self.copies_dir();
        let Ok(list) = std::fs::read_dir(&dir) else { return };
        for e in list.flatten() {
            let p = e.path();
            let needed = self
                .uploads
                .iter()
                .any(|u| !matches!(u.state, UpState::Done(_)) && u.path.starts_with(&p));
            if !needed {
                let _ = std::fs::remove_dir_all(&p);
            }
        }
    }

    /// Queues a file to send: its hash is worked out first, away from the
    /// window. Returns its id in the queue.
    pub fn add_upload(&mut self, r: UploadRequest) -> u64 {
        let name = r
            .path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let id = self.next_upload;
        self.next_upload += 1;
        let (tx, rx) = std::sync::mpsc::channel();
        // Without the camera's notes (#76): a copy is made and sent, kept
        // under the queue's own folder until the upload is done.
        let copy_from = r.strip.then(|| r.path.clone());
        let path = match &copy_from {
            Some(_) => self.copies_dir().join(copy_name(id)).join(&name),
            None => r.path.clone(),
        };
        let r = UploadRequest {
            path: path.clone(),
            ..r
        };
        std::thread::spawn(move || {
            let hashed = (|| {
                if let Some(from) = &copy_from {
                    let bytes = std::fs::read(from)?;
                    let clean = crate::camera::strip(&bytes).ok_or_else(|| {
                        std::io::Error::other(
                            "the terminal could not leave out the camera's notes, so it was not sent",
                        )
                    })?;
                    if let Some(dir) = path.parent() {
                        std::fs::create_dir_all(dir)?;
                    }
                    std::fs::write(&path, clean)?;
                }
                let mut f = std::fs::File::open(&path)?;
                let mut h = blake3::Hasher::new();
                let mut buf = vec![0u8; 256 * 1024];
                let mut size = 0u64;
                loop {
                    let n = f.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    size += n as u64;
                    h.update(&buf[..n]);
                }
                Ok((size, *h.finalize().as_bytes()))
            })();
            let _ = tx.send(hashed);
        });
        self.hashing.push((id, rx));
        self.uploads.push(Upload {
            id,
            library: r.library,
            library_title: r.library_title,
            path: r.path,
            name,
            size: 0,
            hash: Vec::new(),
            title: r.title,
            description: r.description,
            state: UpState::Hashing,
            attachment: r.attachment,
        });
        id
    }

    /// Takes in finished hashes; true while some are still being worked
    /// out (draw again soon).
    pub fn poll(&mut self) -> bool {
        let mut done = Vec::new();
        self.hashing.retain(|(id, rx)| match rx.try_recv() {
            Ok(r) => {
                done.push((*id, r));
                false
            }
            Err(TryRecvError::Empty) => true,
            Err(TryRecvError::Disconnected) => {
                done.push((*id, Err(std::io::Error::other("stopped"))));
                false
            }
        });
        let any = !done.is_empty();
        for (id, r) in done {
            if let Some(u) = self.uploads.iter_mut().find(|u| u.id == id) {
                match r {
                    Ok((size, hash)) => {
                        u.size = size;
                        u.hash = hash.to_vec();
                        u.state = UpState::Waiting;
                    }
                    Err(e) => u.state = UpState::Failed(format!("It cannot be read: {e}")),
                }
            }
        }
        if any {
            self.save_uploads();
            self.pump();
        }
        !self.hashing.is_empty()
    }

    /// Offers the next waiting upload, if none is going up.
    fn pump_up(&mut self) {
        if self
            .uploads
            .iter()
            .any(|u| matches!(u.state, UpState::Offered | UpState::Sending { .. }))
        {
            return;
        }
        let Some(n) = self
            .uploads
            .iter()
            .position(|u| matches!(u.state, UpState::Waiting))
        else {
            return;
        };
        if self.channel.is_none() {
            if !self.asked_window {
                self.asked_window = true;
                self.outbox.push((None, ToServer::OpenTransfers));
            }
            return;
        }
        let u = &mut self.uploads[n];
        u.state = UpState::Offered;
        let ask = TransferAsk::Upload {
            library: u.library,
            name: u.name.clone(),
            size: u.size,
            hash: u.hash.clone(),
            title: u.title.clone(),
            description: u.description.clone(),
            attachment: u.attachment,
        };
        self.send(ask);
    }

    /// Sends chunks until [`WINDOW`] are on their way unconfirmed.
    fn send_ahead(&mut self) {
        let Some(n) = self
            .uploads
            .iter()
            .position(|u| matches!(u.state, UpState::Sending { .. }))
        else {
            return;
        };
        let id = self.uploads[n].id;
        let size = self.uploads[n].size;
        let (mut sent, received) = match self.uploads[n].state {
            UpState::Sending { sent, received, .. } => (sent, received),
            _ => return,
        };
        let mut chunks = Vec::new();
        let mut failed = None;
        if let Some((sid, f)) = &mut self.sending
            && *sid == id
        {
            while sent < size && sent < received + WINDOW * CHUNK as u64 {
                let want = usize::try_from((size - sent).min(CHUNK as u64)).unwrap_or(CHUNK);
                let mut data = vec![0u8; want];
                if let Err(e) = f.read_exact(&mut data) {
                    failed = Some(e);
                    break;
                }
                chunks.push((sent, data));
                sent += want as u64;
            }
        }
        if let Some(e) = failed {
            self.sending = None;
            self.uploads[n].state = UpState::Failed(format!("It cannot be read: {e}"));
            self.send(TransferAsk::CancelUpload);
            self.pump();
            return;
        }
        if let UpState::Sending { sent: s, .. } = &mut self.uploads[n].state {
            *s = sent;
        }
        for (offset, data) in chunks {
            self.send(TransferAsk::UploadChunk { offset, data });
        }
    }

    fn upload_news(&mut self, n: TransferNews) {
        // The admin decided on an upload that waited for them (#73).
        if let TransferNews::UploadDecided {
            name,
            library,
            approved,
        } = &n
        {
            if let Some(u) = self.uploads.iter_mut().find(|u| {
                matches!(u.state, UpState::Done(true)) && u.name == *name && u.library_title == *library
            }) {
                u.state = if *approved {
                    UpState::Done(false)
                } else {
                    UpState::Failed("The admin didn't take it.".into())
                };
                self.save_uploads();
            }
            return;
        }
        let Some(i) = self
            .uploads
            .iter()
            .position(|u| matches!(u.state, UpState::Offered | UpState::Sending { .. }))
        else {
            return;
        };
        match n {
            TransferNews::UploadFrom { from } => {
                let opened = std::fs::File::open(&self.uploads[i].path).and_then(|mut f| {
                    use std::io::Seek;
                    f.seek(std::io::SeekFrom::Start(from))?;
                    Ok(f)
                });
                match opened {
                    Ok(f) => {
                        self.sending = Some((self.uploads[i].id, f));
                        self.uploads[i].state = UpState::Sending {
                            sent: from,
                            received: from,
                            since: Instant::now(),
                            from,
                        };
                        self.send_ahead();
                    }
                    Err(e) => {
                        self.uploads[i].state = UpState::Failed(format!("It cannot be read: {e}"));
                        self.send(TransferAsk::CancelUpload);
                        self.pump();
                    }
                }
            }
            TransferNews::Received { offset } => {
                if let UpState::Sending { received, .. } = &mut self.uploads[i].state {
                    *received = offset;
                }
                self.send_ahead();
            }
            TransferNews::Uploaded { pending, .. } => {
                self.sending = None;
                self.landed.push(self.uploads[i].library);
                self.uploads[i].state = UpState::Done(pending);
                self.save_uploads();
                self.pump();
            }
            TransferNews::Attached { .. } => {
                self.sending = None;
                self.uploads[i].state = UpState::Done(false);
                self.pump();
            }
            TransferNews::UploadRefused { why } => {
                self.sending = None;
                self.uploads[i].state = UpState::Failed(why);
                self.save_uploads();
                self.pump();
            }
            _ => {}
        }
    }

    fn save(&self) {
        let saved: Vec<Saved> = self
            .items
            .iter()
            .filter(|i| i.key.is_none() && !matches!(i.state, State::Done(_)))
            .map(|i| Saved {
                file: i.file,
                name: i.name.clone(),
                size: i.size,
                hash: i.hash.clone(),
                refused: match &i.state {
                    State::Failed(why) => Some(why.clone()),
                    _ => None,
                },
            })
            .collect();
        let mut bytes = Vec::new();
        if ciborium::into_writer(&saved, &mut bytes).is_ok() {
            if let Some(d) = self.queue_file.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(&self.queue_file, bytes);
        }
    }

    fn partial(&self, file: i64, hash: &[u8]) -> PathBuf {
        let h = hex(hash);
        self.folder
            .join(format!(".{file}-{}.part", &h[..h.len().min(16)]))
    }

    /// Queues a file; it starts when the ones before it are done.
    pub fn add(&mut self, f: &FileInfo) {
        if let Some(i) = self.items.iter_mut().find(|i| i.file == f.id) {
            if matches!(i.state, State::Failed(_) | State::Done(_)) {
                i.state = State::Waiting;
            }
        } else {
            self.items.push(Item {
                file: f.id,
                name: f.name.clone(),
                size: f.size,
                hash: f.hash.clone(),
                state: State::Waiting,
                key: None,
            });
        }
        self.save();
        self.pump();
    }

    /// Queues a mail attachment: the sealed file `-id` on the board, opened
    /// with `key` when it is here and saved as `name`.
    pub fn add_attachment(&mut self, id: i64, name: &str, sealed_size: u64, hash: Vec<u8>, key: &str) {
        let file = -id;
        if let Some(i) = self.items.iter_mut().find(|i| i.file == file) {
            if matches!(i.state, State::Failed(_) | State::Done(_)) {
                i.state = State::Waiting;
            }
        } else {
            self.items.push(Item {
                file,
                name: name.to_string(),
                size: sealed_size,
                hash,
                state: State::Waiting,
                key: Some(zeroize::Zeroizing::new(key.to_string())),
            });
        }
        self.pump();
    }

    fn send(&mut self, ask: TransferAsk) {
        self.outbox.push((self.channel, ToServer::Transfer(ask)));
    }

    /// Starts what waits in either direction.
    fn pump(&mut self) {
        self.pump_down();
        self.pump_up();
    }

    /// Starts the next waiting download, if nothing is on its way.
    fn pump_down(&mut self) {
        if self.active.is_some()
            || self
                .items
                .iter()
                .any(|i| matches!(i.state, State::Running { .. }))
        {
            return;
        }
        let Some(n) = self.items.iter().position(|i| matches!(i.state, State::Waiting)) else {
            return;
        };
        if self.channel.is_none() {
            if !self.asked_window {
                self.asked_window = true;
                self.outbox.push((None, ToServer::OpenTransfers));
            }
            return;
        }
        let (file, hash) = (self.items[n].file, self.items[n].hash.clone());
        let from = std::fs::metadata(self.partial(file, &hash)).map_or(0, |m| m.len());
        let from = from.min(self.items[n].size);
        self.items[n].state = State::Running {
            have: from,
            since: Instant::now(),
            from,
        };
        self.send(TransferAsk::Download { file, from });
    }

    /// The Transfers window opened on `channel`.
    pub fn opened(&mut self, channel: u32) {
        self.channel = Some(channel);
        self.asked_window = false;
        self.pump();
    }

    /// The window closed, or the line came back after a drop: what was on
    /// its way waits, and is asked for again from what arrived.
    pub fn interrupted(&mut self, window_closed: bool) {
        if window_closed {
            self.channel = None;
        }
        self.active = None;
        self.sending = None;
        for i in &mut self.items {
            if matches!(i.state, State::Running { .. }) {
                i.state = State::Waiting;
            }
        }
        for u in &mut self.uploads {
            if matches!(u.state, UpState::Offered | UpState::Sending { .. }) {
                u.state = UpState::Waiting;
            }
        }
        if !window_closed {
            self.pump();
        }
    }

    fn fail(&mut self, file: i64, why: impl Into<String>) {
        if let Some(i) = self.items.iter_mut().find(|i| i.file == file) {
            i.state = State::Failed(why.into());
        }
        if self.active.as_ref().is_some_and(|a| a.file == file) {
            self.active = None;
        }
        self.save();
    }

    /// Takes in what the board sent.
    pub fn news(&mut self, n: TransferNews) {
        match n {
            TransferNews::Start {
                file,
                size,
                hash,
                from,
                ..
            } => {
                if let Err(e) = self.begin(file, size, hash, from) {
                    self.fail(file, format!("It cannot be written here: {e}"));
                    self.send(TransferAsk::Cancel { file });
                    self.pump();
                }
            }
            TransferNews::Chunk { file, offset, data } => {
                let Some(a) = &mut self.active else { return };
                if a.file != file || offset != a.have {
                    return;
                }
                if let Err(e) = a.out.write_all(&data) {
                    self.fail(file, format!("It cannot be written here: {e}"));
                    self.send(TransferAsk::Cancel { file });
                    self.pump();
                    return;
                }
                a.hasher.update(&data);
                a.have += data.len() as u64;
                let have = a.have;
                if let Some(i) = self.items.iter_mut().find(|i| i.file == file)
                    && let State::Running { have: h, .. } = &mut i.state
                {
                    *h = have;
                }
                if have >= a.size {
                    self.finish(file);
                } else {
                    self.send(TransferAsk::Confirm { file, offset: have });
                }
            }
            TransferNews::Done { file } => self.counted.push(file),
            n @ (TransferNews::UploadFrom { .. }
            | TransferNews::Received { .. }
            | TransferNews::Uploaded { .. }
            | TransferNews::Attached { .. }
            | TransferNews::UploadRefused { .. }
            | TransferNews::UploadDecided { .. }) => self.upload_news(n),
            TransferNews::Refused { file, why } => {
                self.fail(file, why);
                self.pump();
            }
        }
    }

    fn begin(&mut self, file: i64, size: u64, hash: Vec<u8>, from: u64) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.folder)?;
        let partial = self.partial(file, &hash);
        let mut out = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&partial)?;
        // What is there already counts toward the hash.
        out.set_len(from)?;
        let mut hasher = blake3::Hasher::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = out.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        self.active = Some(Active {
            file,
            out,
            partial,
            hasher,
            have: from,
            size,
            hash,
        });
        if from >= size {
            self.finish(file);
        }
        Ok(())
    }

    /// Every byte is here: check the hash, then move it into place and
    /// tell the board.
    fn finish(&mut self, file: i64) {
        let Some(a) = self.active.take() else { return };
        drop(a.out);
        if a.hasher.finalize().as_bytes().as_slice() != a.hash.as_slice() {
            let _ = std::fs::remove_file(&a.partial);
            self.fail(file, "It arrived damaged. Try again.");
            self.send(TransferAsk::Cancel { file });
            self.pump();
            return;
        }
        let name = self
            .items
            .iter()
            .find(|i| i.file == file)
            .map_or_else(|| format!("download-{file}"), |i| safe_name(&i.name, file));
        let to = free_path(&self.folder, &name);
        let key = self
            .items
            .iter()
            .find(|i| i.file == file)
            .and_then(|i| i.key.clone());
        if let Some(key) = key {
            // A mail attachment: opened into place, the sealed copy gone.
            let opened = thea_e2e::attachment::open_file(&a.partial, &to, &key);
            let _ = std::fs::remove_file(&a.partial);
            match opened {
                Ok(_) => {
                    if let Some(i) = self.items.iter_mut().find(|i| i.file == file) {
                        i.state = State::Done(to);
                    }
                    self.send(TransferAsk::Confirm { file, offset: a.size });
                }
                Err(e) => self.fail(file, format!("It could not be opened: {e}")),
            }
            self.pump();
            return;
        }
        match std::fs::rename(&a.partial, &to) {
            Ok(()) => {
                if let Some(i) = self.items.iter_mut().find(|i| i.file == file) {
                    i.state = State::Done(to);
                }
                self.save();
                self.send(TransferAsk::Confirm { file, offset: a.size });
            }
            Err(e) => self.fail(file, format!("It cannot be put in place: {e}")),
        }
        self.pump();
    }

    /// Takes a file out of the queue, stopping it if it is on its way. A
    /// partial file stays only for a later Retry: Cancel removes it.
    pub fn cancel(&mut self, file: i64) {
        if let Some(n) = self.items.iter().position(|i| i.file == file) {
            let item = self.items.remove(n);
            if matches!(item.state, State::Running { .. }) {
                self.active = None;
                self.send(TransferAsk::Cancel { file });
            }
            if !matches!(item.state, State::Done(_)) {
                let _ = std::fs::remove_file(self.partial(file, &item.hash));
            }
        }
        self.save();
        self.pump();
    }

    pub fn retry(&mut self, file: i64) {
        if let Some(i) = self.items.iter_mut().find(|i| i.file == file) {
            i.state = State::Waiting;
        }
        self.save();
        self.pump();
    }

    pub fn clear_finished(&mut self) {
        self.items.retain(|i| !matches!(i.state, State::Done(_)));
        self.uploads.retain(|u| !matches!(u.state, UpState::Done(_)));
    }

    /// Takes an upload out of the queue, stopping it if it is going up.
    pub fn cancel_upload(&mut self, id: u64) {
        if let Some(n) = self.uploads.iter().position(|u| u.id == id) {
            let u = self.uploads.remove(n);
            if matches!(u.state, UpState::Offered | UpState::Sending { .. }) {
                self.sending = None;
                self.send(TransferAsk::CancelUpload);
            }
            self.hashing.retain(|(h, _)| *h != id);
        }
        self.save_uploads();
        self.pump();
    }

    pub fn retry_upload(&mut self, id: u64) {
        if let Some(u) = self.uploads.iter_mut().find(|u| u.id == id)
            && !u.hash.is_empty()
        {
            u.state = UpState::Waiting;
        }
        self.save_uploads();
        self.pump();
    }

    /// Whether anything is done, for "Clear finished".
    fn finished(&self) -> bool {
        self.items.iter().any(|i| matches!(i.state, State::Done(_)))
            || self.uploads.iter().any(|u| matches!(u.state, UpState::Done(_)))
    }

    /// Each transfer as the window shows it, downloads first.
    fn lines(&self) -> Vec<Line> {
        let mut out = Vec::new();
        for i in &self.items {
            let (status, bar) = match &i.state {
                State::Waiting => (Status::Plain("Waiting".into()), None),
                State::Running { have, since, from } => (
                    Status::Plain(String::new()),
                    Some(progress(*have, *from, i.size, *since)),
                ),
                State::Done(path) => {
                    let saved = path
                        .file_name()
                        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                    (
                        Status::Tip(format!("Done, saved as {saved}"), path.display().to_string()),
                        None,
                    )
                }
                State::Failed(why) => (Status::Bad(why.clone()), None),
            };
            out.push(Line {
                key: Key::Down(i.file),
                way: "Down",
                name: i.name.clone(),
                size: i.size,
                done: matches!(i.state, State::Done(_)),
                failed: matches!(i.state, State::Failed(_)),
                status,
                bar,
            });
        }
        for u in &self.uploads {
            let (status, bar) = match &u.state {
                UpState::Hashing => (Status::Plain("Getting it ready…".into()), None),
                UpState::Waiting => (Status::Plain(format!("Waiting, for {}", u.library_title)), None),
                UpState::Offered => (Status::Plain("Asking the board…".into()), None),
                UpState::Sending {
                    received,
                    since,
                    from,
                    ..
                } => (
                    Status::Plain(String::new()),
                    Some(progress(*received, *from, u.size, *since)),
                ),
                UpState::Done(true) => (
                    Status::Plain(format!(
                        "In {}, waiting for the admin to approve it",
                        u.library_title
                    )),
                    None,
                ),
                UpState::Done(false) => (Status::Plain(format!("In {}", u.library_title)), None),
                UpState::Failed(why) => (Status::Bad(why.clone()), None),
            };
            out.push(Line {
                key: Key::Up(u.id),
                way: "Up",
                name: u.name.clone(),
                size: u.size,
                done: matches!(u.state, UpState::Done(_)),
                failed: matches!(u.state, UpState::Failed(_)),
                status,
                bar,
            });
        }
        out
    }
}

/// Which transfer a line is.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Key {
    Down(i64),
    Up(u64),
}

/// What a line under a transfer says.
#[derive(Debug, Clone, PartialEq)]
enum Status {
    Plain(String),
    /// With a tooltip (the whole path).
    Tip(String, String),
    Bad(String),
}

/// One transfer as the window shows it.
struct Line {
    key: Key,
    way: &'static str,
    name: String,
    size: u64,
    done: bool,
    failed: bool,
    status: Status,
    /// The progress bar: how far, and its words.
    bar: Option<(f64, String)>,
}

/// How far along, and "how much, of how much, and how fast".
fn progress(have: u64, from: u64, size: u64, since: Instant) -> (f64, String) {
    #[expect(clippy::cast_precision_loss, reason = "a fraction to draw")]
    let part = if size == 0 { 1.0 } else { have as f64 / size as f64 };
    let secs = since.elapsed().as_secs_f64().max(0.001);
    #[expect(clippy::cast_precision_loss, reason = "a speed to read")]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a speed to read"
    )]
    let speed = (have.saturating_sub(from) as f64 / secs) as u64;
    (
        part,
        format!(
            "{} of {} \u{b7} {}/s",
            crate::files::size_words(have),
            crate::files::size_words(size),
            crate::files::size_words(speed)
        ),
    )
}

// ----- the window (GTK4) -------------------------------------------------------

/// The Transfers window's widgets.
#[derive(Debug)]
pub struct View {
    here: Here<Transfers>,
    clear: gtk::Button,
    folder: gtk::Label,
    nothing: gtk::Label,
    list: gtk::Box,
    /// Each line's changing parts, in order.
    rows: Vec<(gtk::Label, gtk::ProgressBar)>,
    /// The lines drawn: which, and done or failed (their buttons).
    shape: Vec<(Key, bool, bool)>,
}

impl View {
    pub fn new(here: Here<Transfers>) -> (View, gtk::Widget) {
        use crate::gtk_ui::{column, line, pad, row, tool};
        let root = column(8);
        pad(&root, 12);
        let top = row(8);
        let clear = {
            let here = here.clone();
            tool(
                "edit-clear-all-symbolic",
                "Clear finished",
                "Takes the finished lines off the list",
                move || here.run(Transfers::clear_finished),
            )
        };
        top.append(&clear);
        let folder = line("", &["dim-label"]);
        folder.set_hexpand(true);
        top.append(&folder);
        root.append(&top);
        root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let nothing = crate::gtk_ui::label(
            "Nothing to transfer. Choose Download or Upload in the Files window.",
            &["dim-label"],
        );
        root.append(&nothing);
        let list = column(6);
        root.append(
            &gtk::ScrolledWindow::builder()
                .child(&list)
                .vexpand(true)
                .hscrollbar_policy(gtk::PolicyType::Never)
                .build(),
        );
        let v = View {
            here,
            clear,
            folder,
            nothing,
            list,
            rows: Vec::new(),
            shape: Vec::new(),
        };
        (v, root.upcast())
    }

    pub fn refresh(&mut self, t: &Transfers) {
        use crate::gtk_ui::{column, empty, label, line, row, tool};
        self.clear.set_visible(t.finished());
        let folder = format!("Downloads go to {}", t.folder.display());
        if self.folder.text() != folder {
            self.folder.set_text(&folder);
            self.folder
                .set_tooltip_text(Some(&t.folder.display().to_string()));
        }
        let lines = t.lines();
        self.nothing.set_visible(lines.is_empty());
        let shape: Vec<(Key, bool, bool)> = lines.iter().map(|l| (l.key, l.done, l.failed)).collect();
        if shape != self.shape {
            empty(&self.list);
            self.rows.clear();
            for l in &lines {
                let item = column(4);
                let top = row(8);
                top.append(&label(l.way, &["dim-label"]));
                let name = line(&l.name, &["heading"]);
                name.set_hexpand(true);
                top.append(&name);
                // A mail attachment travels sealed, a little bigger than
                // the file the letter names (T19).
                let sealed = matches!(l.key, Key::Down(f) if f < 0);
                let size = label(
                    &if sealed {
                        format!("{} sealed", crate::files::size_words(l.size))
                    } else {
                        crate::files::size_words(l.size)
                    },
                    &["dim-label"],
                );
                if sealed {
                    size.set_tooltip_text(Some(
                        "The sealed copy the board keeps: the file itself, once opened, is the size the letter says.",
                    ));
                }
                top.append(&size);
                if l.failed {
                    let here = self.here.clone();
                    let key = l.key;
                    top.append(&tool("view-refresh-symbolic", "Retry", "", move || {
                        here.run(|t| match key {
                            Key::Down(f) => t.retry(f),
                            Key::Up(u) => t.retry_upload(u),
                        })
                    }));
                }
                let (icon, word, tip) = if l.done || l.failed {
                    ("list-remove-symbolic", "Remove", "Takes it off the list")
                } else {
                    ("process-stop-symbolic", "Cancel", "Stops this transfer")
                };
                let here = self.here.clone();
                let key = l.key;
                top.append(&tool(icon, word, tip, move || {
                    here.run(|t| match key {
                        Key::Down(f) => t.cancel(f),
                        Key::Up(u) => t.cancel_upload(u),
                    })
                }));
                item.append(&top);
                let status = line("", &[]);
                let bar = gtk::ProgressBar::builder().show_text(true).build();
                item.append(&status);
                item.append(&bar);
                item.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
                self.list.append(&item);
                self.rows.push((status, bar));
            }
            self.shape = shape;
        }
        for (l, (status, bar)) in lines.iter().zip(&self.rows) {
            let (text, tip, bad) = match &l.status {
                Status::Plain(t) => (t.as_str(), None, false),
                Status::Tip(t, tip) => (t.as_str(), Some(tip.as_str()), false),
                Status::Bad(t) => (t.as_str(), None, true),
            };
            if status.text() != text {
                status.set_text(text);
            }
            status.set_tooltip_text(tip);
            status.set_visible(!text.is_empty());
            // A refusal says what would help: all of it, wrapped (C13).
            status.set_wrap(bad);
            status.set_ellipsize(if bad {
                gtk::pango::EllipsizeMode::None
            } else {
                gtk::pango::EllipsizeMode::End
            });
            if bad {
                status.add_css_class("error");
            } else {
                status.add_css_class("dim-label");
                status.remove_css_class("error");
            }
            match &l.bar {
                Some((part, words)) => {
                    bar.set_visible(true);
                    bar.set_fraction(part.clamp(0.0, 1.0));
                    bar.set_text(Some(words));
                }
                None => bar.set_visible(false),
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn names_from_the_board_are_made_safe() {
        assert_eq!(safe_name("game.zip", 1), "game.zip");
        assert_eq!(safe_name("../../etc/passwd", 2), "_.._etc_passwd");
        assert_eq!(safe_name("..", 3), "download-3");
        assert_eq!(safe_name("a\u{1}b", 4), "a_b");
        assert_eq!(safe_name(".hidden", 5), "hidden");
    }

    #[test]
    fn nothing_is_overwritten() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(free_path(d.path(), "a.txt"), d.path().join("a.txt"));
        std::fs::write(d.path().join("a.txt"), "x").unwrap();
        assert_eq!(free_path(d.path(), "a.txt"), d.path().join("a (2).txt"));
        std::fs::write(d.path().join("a (2).txt"), "x").unwrap();
        assert_eq!(free_path(d.path(), "a.txt"), d.path().join("a (3).txt"));
        std::fs::write(d.path().join("README"), "x").unwrap();
        assert_eq!(free_path(d.path(), "README"), d.path().join("README (2)"));
    }

    fn info(id: i64, data: &[u8]) -> FileInfo {
        FileInfo {
            id,
            library: 1,
            library_title: "Main".into(),
            name: format!("f{id}.bin"),
            title: String::new(),
            size: data.len() as u64,
            hash: blake3::hash(data).as_bytes().to_vec(),
            file_date: 0,
            uploaded_at: 0,
            uploader: None,
            downloads: 0,
            pending: false,
            missing: false,
            new: false,
            media: None,
            thumbnail: None,
            seconds: None,
            summary: String::new(),
            price: 0,
            rating: 0,
            ratings: 0,
            mine: 0,
            rateable: false,
        }
    }

    /// Plays the board: answers the queue's asks from `files`, cutting
    /// the line after `cut` chunks if asked.
    fn serve(t: &mut Transfers, files: &[(i64, Vec<u8>)], mut cut: Option<usize>) {
        while let Some((ch, m)) = (!t.outbox.is_empty()).then(|| t.outbox.remove(0)) {
            match m {
                ToServer::OpenTransfers => t.opened(7),
                ToServer::Transfer(TransferAsk::Download { file, from }) => {
                    assert_eq!(ch, Some(7));
                    let data = &files.iter().find(|f| f.0 == file).unwrap().1;
                    t.news(TransferNews::Start {
                        file,
                        name: String::new(),
                        size: data.len() as u64,
                        hash: blake3::hash(data).as_bytes().to_vec(),
                        from,
                    });
                    let from = usize::try_from(from).unwrap();
                    for (n, c) in data[from..].chunks(10).enumerate() {
                        if cut == Some(n) {
                            cut = None;
                            t.interrupted(false);
                            break;
                        }
                        t.news(TransferNews::Chunk {
                            file,
                            offset: (from + n * 10) as u64,
                            data: c.to_vec(),
                        });
                    }
                }
                _ => {}
            }
        }
    }

    #[test]
    fn a_queue_downloads_resumes_and_checks() {
        let d = tempfile::tempdir().unwrap();
        let folder = d.path().join("dl");
        let mut t = Transfers::start(d.path(), "key", "Pat", folder.clone());
        let files = vec![
            (1, b"hello world, hello world".to_vec()),
            (2, Vec::new()),
            (3, vec![7u8; 95]),
        ];
        for (id, data) in &files {
            t.add(&info(*id, data));
        }
        // An old file of the same name stays.
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("f3.bin"), "mine").unwrap();
        serve(&mut t, &files, Some(4));
        assert!(
            t.items.iter().all(|i| matches!(i.state, State::Done(_))),
            "{:?}",
            t.items
        );
        assert_eq!(std::fs::read(folder.join("f1.bin")).unwrap(), files[0].1);
        assert_eq!(std::fs::read(folder.join("f2.bin")).unwrap(), b"");
        assert_eq!(std::fs::read(folder.join("f3 (2).bin")).unwrap(), files[2].1);
        assert_eq!(std::fs::read(folder.join("f3.bin")).unwrap(), b"mine");
        // No partial files are left behind.
        let left: Vec<_> = std::fs::read_dir(&folder)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".part"))
            .collect();
        assert!(left.is_empty());

        // A queue left waiting comes back with the next start.
        t.add(&info(9, b"later"));
        let t2 = Transfers::start(d.path(), "KEY", "pat", folder);
        assert_eq!(t2.items.len(), 1);
        assert_eq!(t2.items[0].file, 9);
    }

    #[test]
    fn a_refused_download_waits_for_retry_at_the_next_call() {
        let d = tempfile::tempdir().unwrap();
        let folder = d.path().join("dl");
        let mut t = Transfers::start(d.path(), "key", "Bob", folder.clone());
        t.add(&info(4, b"movie"));
        t.opened(7);
        t.news(TransferNews::Refused {
            file: 4,
            why: "That is more than you have left.".into(),
        });
        assert!(matches!(t.items[0].state, State::Failed(_)));
        // Next call: still refused, and the window is not asked for.
        let mut t2 = Transfers::start(d.path(), "key", "Bob", folder);
        assert!(matches!(&t2.items[0].state, State::Failed(w) if w.contains("left")));
        assert!(t2.outbox.is_empty(), "{:?}", t2.outbox);
        t2.retry(4);
        assert!(matches!(t2.outbox[..], [(None, ToServer::OpenTransfers)]));
    }

    #[test]
    fn mail_attachments_are_opened_on_arrival_and_never_kept_in_the_queue() {
        let d = tempfile::tempdir().unwrap();
        let folder = d.path().join("dl");
        let mut t = Transfers::start(d.path(), "KEY", "pat", folder.clone());
        let plain = d.path().join("plan.txt");
        std::fs::write(&plain, b"the harbor plan").unwrap();
        let sealed_path = d.path().join("plan.sealed");
        let s = thea_e2e::attachment::seal_file(&plain, &sealed_path).unwrap();
        let sealed = std::fs::read(&sealed_path).unwrap();
        t.add_attachment(5, "plan.txt", sealed.len() as u64, s.hash.to_vec(), &s.key);
        // The key is not written down with the queue.
        let again = Transfers::start(d.path(), "KEY", "pat", folder.clone());
        assert!(again.items.is_empty());
        serve(&mut t, &[(-5, sealed)], None);
        assert!(matches!(&t.items[0].state, State::Done(p) if p.ends_with("plan.txt")));
        assert_eq!(
            std::fs::read(folder.join("plan.txt")).unwrap(),
            b"the harbor plan"
        );
        // Only the opened file is left: no sealed or partial copy.
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
    }

    #[test]
    fn a_damaged_file_is_thrown_away() {
        let d = tempfile::tempdir().unwrap();
        let mut t = Transfers::start(d.path(), "key", "Pat", d.path().join("dl"));
        let real = b"the real bytes".to_vec();
        t.add(&info(1, &real));
        t.opened(7);
        t.outbox.clear();
        t.news(TransferNews::Start {
            file: 1,
            name: String::new(),
            size: real.len() as u64,
            hash: blake3::hash(&real).as_bytes().to_vec(),
            from: 0,
        });
        t.news(TransferNews::Chunk {
            file: 1,
            offset: 0,
            data: b"the fake bytes".to_vec(),
        });
        assert!(matches!(&t.items[0].state, State::Failed(w) if w.contains("damaged")));
        assert!(!d.path().join("dl/f1.bin").exists());
        assert!(matches!(
            t.outbox.as_slice(),
            [(Some(7), ToServer::Transfer(TransferAsk::Cancel { file: 1 }))]
        ));
    }

    #[test]
    fn a_photo_goes_up_as_a_copy_without_its_camera_notes() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("lake.jpg");
        // A JPEG with an EXIF block that has a GPS pointer, and a comment.
        let mut exif = b"Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x25\x88\x04\0\x01\0\0\0\x64\0\0\0\0\0\0\0".to_vec();
        let mut photo = vec![0xff, 0xd8, 0xff, 0xe1];
        photo.extend_from_slice(&u16::try_from(exif.len() + 2).unwrap().to_be_bytes());
        photo.append(&mut exif);
        photo.extend_from_slice(b"\xff\xfe\0\x08by me\0");
        photo.extend_from_slice(b"\xff\xda\0\x02picture\xff\xd9");
        std::fs::write(&src, &photo).unwrap();
        assert!(crate::camera::look(&photo).location);
        let mut t = Transfers::start(d.path(), "key", "Pat", d.path().join("dl"));
        t.add_upload(UploadRequest {
            library: 4,
            library_title: "Uploads".into(),
            path: src.clone(),
            title: String::new(),
            description: Vec::new(),
            attachment: false,
            strip: true,
        });
        while t.poll() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let u = &t.uploads[0];
        assert_eq!(u.name, "lake.jpg");
        assert!(
            u.path.starts_with(t.copies_dir()) && u.path.ends_with("lake.jpg"),
            "{:?}",
            u.path
        );
        let sent = std::fs::read(&u.path).unwrap();
        assert_eq!(
            sent,
            b"\xff\xd8\xff\xda\0\x02picture\xff\xd9".to_vec(),
            "notes and comment gone"
        );
        assert_eq!(u.hash, blake3::hash(&sent).as_bytes().to_vec());
        assert_eq!(
            std::fs::read(&src).unwrap(),
            photo,
            "the member's own file is untouched"
        );
        // Once it is in the library, the copy goes.
        t.uploads[0].state = UpState::Done(false);
        t.save_uploads();
        assert!(!t.uploads[0].path.exists());
    }

    #[test]
    fn uploads_hash_then_go_up_in_a_window_and_resume() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("game.zip");
        let bytes: Vec<u8> = (0..(CHUNK * 20 + 5)).map(|i| (i % 251) as u8).collect();
        std::fs::write(&src, &bytes).unwrap();
        let mut t = Transfers::start(d.path(), "key", "Pat", d.path().join("dl"));
        t.add_upload(UploadRequest {
            library: 4,
            library_title: "Uploads".into(),
            path: src,
            title: "A game".into(),
            description: Vec::new(),
            attachment: false,
            strip: false,
        });
        while t.poll() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        // The board: keeps what arrives, takes it from 3 chunks in on a
        // second offer (an earlier try), confirms each chunk.
        let mut got: Vec<u8> = bytes[..CHUNK * 3].to_vec();
        let mut most_ahead = 0u64;
        let mut finished = false;
        while let Some((ch, m)) = (!t.outbox.is_empty()).then(|| t.outbox.remove(0)) {
            match m {
                ToServer::OpenTransfers => t.opened(7),
                ToServer::Transfer(TransferAsk::Upload { name, size, hash, .. }) => {
                    assert_eq!(
                        (ch, name.as_str(), size),
                        (Some(7), "game.zip", bytes.len() as u64)
                    );
                    assert_eq!(hash, blake3::hash(&bytes).as_bytes().to_vec());
                    t.news(TransferNews::UploadFrom {
                        from: got.len() as u64,
                    });
                }
                ToServer::Transfer(TransferAsk::UploadChunk { offset, data }) => {
                    assert_eq!(offset, got.len() as u64);
                    got.extend_from_slice(&data);
                    // Unconfirmed chunks never pass the window.
                    let ahead = t
                        .outbox
                        .iter()
                        .filter(|(_, m)| matches!(m, ToServer::Transfer(TransferAsk::UploadChunk { .. })))
                        .count() as u64;
                    most_ahead = most_ahead.max(ahead);
                    t.news(TransferNews::Received {
                        offset: got.len() as u64,
                    });
                    if got.len() == bytes.len() {
                        finished = true;
                        t.news(TransferNews::Uploaded {
                            name: "game.zip".into(),
                            library: "Uploads".into(),
                            pending: true,
                        });
                    }
                }
                other => panic!("{other:?}"),
            }
        }
        assert!(finished);
        assert_eq!(got, bytes);
        assert!(most_ahead < WINDOW, "{most_ahead}");
        assert!(matches!(t.uploads[0].state, UpState::Done(true)));
    }
}
