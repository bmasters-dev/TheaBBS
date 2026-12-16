//! Uploads for one session (M5 step 5.4, protocol.md §8): the checks
//! before a byte is sent, the partial file in `files/.incoming`, the hash
//! check at the end, and the move into the library as pending.

use super::Session;
use crate::activity::Kind;
use crate::files::{self, Who};
use std::path::PathBuf;
use thea_proto::live::NoticeKind;
use thea_proto::msg::{CONTROL, ToTerminal};
use thea_proto::transfer::TransferNews;
use thea_store::files::{FileStatus, Library, MAX_FILE_NAME, NewFile, file_name_problem};
use thea_store::forums::MAX_TITLE;
use tokio::io::AsyncWriteExt;
use tracing::{info, warn};

/// The upload under way.
#[derive(Debug)]
pub(super) struct Incoming {
    channel: u32,
    /// The library it goes into; `None` for a sealed mail attachment.
    library: Option<Library>,
    name: String,
    size: u64,
    hash: Vec<u8>,
    title: String,
    description: Vec<u8>,
    description_text: String,
    partial: PathBuf,
    out: tokio::fs::File,
    have: u64,
}

impl Incoming {
    pub(super) fn channel(&self) -> u32 {
        self.channel
    }
}

/// What a member asked to upload.
pub(super) struct Offer {
    pub library: i64,
    pub name: String,
    pub size: u64,
    pub hash: Vec<u8>,
    pub title: String,
    pub description: Vec<u8>,
    pub attachment: bool,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl Session {
    fn refuse_upload(&mut self, channel: u32, why: impl Into<String>) {
        self.out.push((
            channel,
            ToTerminal::Transfer(TransferNews::UploadRefused { why: why.into() }),
        ));
    }

    /// The checks before a byte is sent; then where to send from.
    pub(super) async fn start_upload(&mut self, channel: u32, o: Offer) {
        let Some(user) = self.user().cloned() else { return };
        self.upload = None;
        if self.guest {
            return self.refuse_upload(channel, "Guests cannot upload. Join the board to send files.");
        }
        if o.attachment {
            return self.start_attachment_upload(channel, o).await;
        }
        let store = self.board.store.clone();
        let Ok(Some(library)) = store.library(o.library).await else {
            return self.refuse_upload(channel, "That library is not on this board.");
        };
        let table = self.table().await;
        let who = Who {
            user: user.id,
            guest: false,
            table: &table,
        };
        let may = files::may(&store, &who, &library).await;
        if !may.upload {
            return self.refuse_upload(
                channel,
                format!("{} does not take uploads from you.", library.title),
            );
        }
        let name = o.name.trim().to_string();
        if let Some(why) = file_name_problem(&name) {
            return self.refuse_upload(channel, format!("A file cannot be sent with {why}."));
        }
        if name.len() > MAX_FILE_NAME || o.title.chars().count() > MAX_TITLE || o.hash.len() != 32 {
            return self.hostile("an upload with a name, title or hash out of bounds");
        }
        let max = self.board.config.files.max_upload();
        if o.size > max {
            return self.refuse_upload(
                channel,
                format!(
                    "{name} is {}; this board takes files up to {}.",
                    files::size_words(o.size),
                    files::size_words(max)
                ),
            );
        }
        let mut hash = [0u8; 32];
        hash.copy_from_slice(&o.hash);
        if let Ok(Some(f)) = store.file_with_hash(&hash).await {
            // Where it is, only if the member may see it there: a hidden
            // library or someone else's waiting upload stays unnamed.
            let seen = match store.library(f.library_id).await {
                Ok(Some(l)) => files::sees(&store, &who, &l, &f).await.then_some(l.title),
                _ => None,
            };
            return self.refuse_upload(
                channel,
                match seen {
                    Some(lib) => format!("That file is here already, as {} in {lib}.", f.name),
                    None => "The board has that file already.".to_string(),
                },
            );
        }
        if let Ok(Some(_)) = store.file_by_name(library.id, &name).await {
            return self.refuse_upload(
                channel,
                format!(
                    "{} has a file called {name} already. Rename yours and send it again.",
                    library.title
                ),
            );
        }
        let (description, description_text) = if o.description.is_empty() {
            (Vec::new(), String::new())
        } else {
            match thea_rtext::Doc::from_cbor(&o.description) {
                Ok(doc) if thea_rtext::check(&doc).is_ok() => (o.description, thea_rtext::plain(&doc)),
                _ => return self.refuse_upload(channel, "The description could not be read."),
            }
        };
        let incoming = self.board.config.path(std::path::Path::new("files/.incoming"));
        if let Err(e) = tokio::fs::create_dir_all(&incoming).await {
            warn!("upload folder {}: {e}", incoming.display());
            return self.refuse_upload(channel, "The board cannot take files just now.");
        }
        let h = hex(&o.hash);
        let partial = incoming.join(format!("{}-{}.part", user.id, &h[..16]));
        let out = tokio::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&partial)
            .await;
        let out = match out {
            Ok(f) => f,
            Err(e) => {
                warn!("upload {}: {e}", partial.display());
                return self.refuse_upload(channel, "The board cannot take files just now.");
            }
        };
        // What came on an earlier try is kept, unless it is too long.
        let mut have = out.metadata().await.map_or(0, |m| m.len());
        if have > o.size {
            let _ = out.set_len(0).await;
            have = 0;
        }
        info!(file = %name, library = %library.name, size = o.size, from = have, "upload");
        self.out.push((
            channel,
            ToTerminal::Transfer(TransferNews::UploadFrom { from: have }),
        ));
        self.upload = Some(Incoming {
            channel,
            library: Some(library),
            name,
            size: o.size,
            hash: o.hash,
            title: o.title.trim().to_string(),
            description,
            description_text,
            partial,
            out,
            have,
        });
        if have == o.size {
            self.finish_upload().await;
        }
    }

    pub(super) async fn upload_chunk(&mut self, offset: u64, data: Vec<u8>) {
        let Some(u) = &mut self.upload else {
            // Chunks still on their way after a cancel or a refusal.
            return;
        };
        if offset != u.have || u.have + data.len() as u64 > u.size || data.len() > thea_proto::transfer::CHUNK
        {
            return self.hostile("an upload chunk out of place");
        }
        if let Err(e) = u.out.write_all(&data).await {
            warn!("upload {}: {e}", u.partial.display());
            let channel = u.channel;
            self.upload = None;
            return self.refuse_upload(channel, "The board cannot take files just now.");
        }
        u.have += data.len() as u64;
        let (channel, have, done) = (u.channel, u.have, u.have == u.size);
        self.out.push((
            channel,
            ToTerminal::Transfer(TransferNews::Received { offset: have }),
        ));
        if done {
            self.finish_upload().await;
        }
    }

    pub(super) async fn cancel_upload(&mut self) {
        if let Some(u) = self.upload.take() {
            info!(file = %u.name, at = u.have, "upload cancelled");
            let _ = tokio::fs::remove_file(&u.partial).await;
        }
    }

    /// Every byte is here: check the hash, then put it in the library.
    async fn finish_upload(&mut self) {
        let Some(mut u) = self.upload.take() else { return };
        let Some(user) = self.user().cloned() else { return };
        let _ = u.out.flush().await;
        drop(u.out);
        let p = u.partial.clone();
        let hash = match tokio::task::spawn_blocking(move || files::hash_file(&p)).await {
            Ok(Ok(h)) => h,
            _ => {
                return self.refuse_upload(u.channel, "The board cannot take files just now.");
            }
        };
        if hash.as_slice() != u.hash.as_slice() {
            let _ = tokio::fs::remove_file(&u.partial).await;
            return self.refuse_upload(u.channel, "It arrived damaged. Try again.");
        }
        let Some(library) = u.library.take() else {
            return self
                .finish_attachment(u.channel, user.id, u.hash, u.partial)
                .await;
        };
        // M7: a virus scan goes here, between the hash check and the move.
        let store = self.board.store.clone();
        let folder = files::folder(&self.board.config, &library);
        let to = folder.join(&u.name);
        let exists = tokio::fs::try_exists(&to).await.unwrap_or(true);
        if exists || matches!(store.file_by_name(library.id, &u.name).await, Ok(Some(_))) {
            return self.refuse_upload(
                u.channel,
                format!(
                    "{} has a file called {} already. Rename yours and send it again.",
                    library.title, u.name
                ),
            );
        }
        let moved = match tokio::fs::create_dir_all(&folder).await {
            Ok(()) => match tokio::fs::rename(&u.partial, &to).await {
                Ok(()) => Ok(()),
                // Another disk: copy, then remove.
                Err(_) => match tokio::fs::copy(&u.partial, &to).await {
                    Ok(_) => tokio::fs::remove_file(&u.partial).await,
                    Err(e) => Err(e),
                },
            },
            Err(e) => Err(e),
        };
        if let Err(e) = moved {
            warn!("upload into {}: {e}", to.display());
            return self.refuse_upload(u.channel, "The board cannot take files just now.");
        }
        let table = self.table().await;
        let who = Who {
            user: user.id,
            guest: false,
            table: &table,
        };
        let may = files::may(&store, &who, &library).await;
        let manage = files::straight_in(&who, &library, may);
        let status = if manage {
            FileStatus::Approved
        } else {
            FileStatus::Pending
        };
        let mut h = [0u8; 32];
        h.copy_from_slice(&hash);
        let added = store
            .add_file(&NewFile {
                library: library.id,
                name: &u.name,
                title: &u.title,
                description: &u.description,
                description_text: &u.description_text,
                size: i64::try_from(u.size).unwrap_or(i64::MAX),
                hash: h,
                file_date: thea_store::now(),
                uploaded_by: Some(user.id),
                status,
            })
            .await;
        match added {
            Ok(f) => {
                info!(file = %f.name, library = %library.name, pending = !manage, "uploaded");
                let waits = if manage { "" } else { ", waiting for approval" };
                let text = format!("{} to {}{waits}", f.name, library.name);
                self.log(Kind::Upload, text, Some(f.id)).await;
                // Add-ons hear of files members can see: waiting ones when approved.
                if manage && let Some(m) = self.me_member() {
                    self.happened(thea_addon::Event::Upload(
                        m,
                        library.title.clone(),
                        f.name.clone(),
                    ));
                }
                if files::describable(&f.name) {
                    // A video's frame can take a while: not on the member's time.
                    let board = self.board.clone();
                    let (id, name, path) = (f.id, f.name.clone(), to.clone());
                    tokio::spawn(async move {
                        if let Err(e) = files::describe(&board.store, &board.config, id, &path, &name).await {
                            warn!("thumbnail of upload {name}: {e}");
                        }
                    });
                }
                if let Err(e) = store.count_upload(user.id, f.size).await {
                    warn!("counting an upload: {e}");
                }
                if !manage {
                    self.waiting_uploads
                        .push((f.id, f.name.clone(), library.title.clone()));
                }
                self.out.push((
                    u.channel,
                    ToTerminal::Transfer(TransferNews::Uploaded {
                        name: f.name,
                        library: library.title,
                        pending: !manage,
                    }),
                ));
            }
            Err(e) => {
                warn!("recording upload {}: {e}", u.name);
                let _ = tokio::fs::remove_file(&to).await;
                self.refuse_upload(u.channel, "The board cannot take files just now.");
            }
        }
    }

    /// A sealed mail attachment offered (M5 step 5.7): within the board's
    /// limits for a letter, it goes to `attachments/.incoming` and then,
    /// checked, to `attachments/<hash>`.
    async fn start_attachment_upload(&mut self, channel: u32, o: Offer) {
        let Some((me, _)) = self.member() else {
            return self.refuse_upload(channel, "Only members can send attachments.");
        };
        if o.hash.len() != 32 {
            return self.hostile("an attachment hash out of bounds");
        }
        let limits = self.board.config.mail.clone();
        let store = self.board.store.clone();
        // Uploads for letters never sent go after a day.
        match store.clear_unsent_attachments(thea_store::now() - 86_400).await {
            Ok(unused) => self.drop_attachments(unused).await,
            Err(e) => warn!("clearing old attachment uploads: {e}"),
        }
        // Uploads for letters not sent yet: room for about two letters.
        let (n, bytes) = store
            .unsent_attachments(me, &o.hash)
            .await
            .unwrap_or((u32::MAX, i64::MAX));
        let bytes = u64::try_from(bytes).unwrap_or(u64::MAX);
        if limits.attachments == 0 {
            return self.refuse_upload(channel, "This board does not take attachments.");
        }
        if o.size > limits.attachment_bytes()
            || n >= limits.attachments.saturating_mul(2)
            || bytes.saturating_add(o.size) > limits.attachment_bytes().saturating_mul(2)
        {
            return self.refuse_upload(
                channel,
                format!(
                    "A letter can bring at most {} files, {} MiB together.",
                    limits.attachments, limits.attachment_mib
                ),
            );
        }
        let path = self.attachment_path(&o.hash);
        let Some(folder) = path.parent().map(std::path::Path::to_path_buf) else {
            return;
        };
        let incoming = folder.join(".incoming");
        if let Err(e) = tokio::fs::create_dir_all(&incoming).await {
            warn!("attachment folder {}: {e}", incoming.display());
            return self.refuse_upload(channel, "The board cannot take files just now.");
        }
        if let Err(e) = store
            .begin_attachment(me, &o.hash, i64::try_from(o.size).unwrap_or(i64::MAX))
            .await
        {
            warn!("noting an attachment: {e}");
            return self.refuse_upload(channel, "The board cannot take files just now.");
        }
        let h = hex(&o.hash);
        let partial = incoming.join(format!("{me}-{}.part", &h[..16]));
        let out = match tokio::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&partial)
            .await
        {
            Ok(f) => f,
            Err(e) => {
                warn!("attachment {}: {e}", partial.display());
                return self.refuse_upload(channel, "The board cannot take files just now.");
            }
        };
        let mut have = out.metadata().await.map_or(0, |m| m.len());
        if have > o.size {
            let _ = out.set_len(0).await;
            have = 0;
        }
        info!(size = o.size, from = have, "attachment upload");
        self.out.push((
            channel,
            ToTerminal::Transfer(TransferNews::UploadFrom { from: have }),
        ));
        self.upload = Some(Incoming {
            channel,
            library: None,
            name: h,
            size: o.size,
            hash: o.hash,
            title: String::new(),
            description: Vec::new(),
            description_text: String::new(),
            partial,
            out,
            have,
        });
        if have == o.size {
            self.finish_upload().await;
        }
    }

    /// Every byte of a sealed attachment is here and the hash checked.
    async fn finish_attachment(&mut self, channel: u32, me: i64, hash: Vec<u8>, partial: PathBuf) {
        let to = self.attachment_path(&hash);
        // The same sealed bytes may be here already (sent again).
        let moved = if tokio::fs::try_exists(&to).await.unwrap_or(false) {
            tokio::fs::remove_file(&partial).await
        } else {
            tokio::fs::rename(&partial, &to).await
        };
        if let Err(e) = moved {
            warn!("attachment into {}: {e}", to.display());
            return self.refuse_upload(channel, "The board cannot take files just now.");
        }
        if let Err(e) = self.board.store.attachment_done(me, &hash).await {
            warn!("noting an attachment: {e}");
            return self.refuse_upload(channel, "The board cannot take files just now.");
        }
        self.out
            .push((channel, ToTerminal::Transfer(TransferNews::Attached { hash })));
    }

    /// Uploads from this call the admin approved since: say so (#61's way).
    pub(super) async fn notice_uploads(&mut self) {
        if self.waiting_uploads.is_empty() {
            return;
        }
        let Some(me) = self.user().map(|u| u.id) else {
            return;
        };
        let mut still = Vec::new();
        for (id, name, library) in std::mem::take(&mut self.waiting_uploads) {
            let approved = match self.board.store.file(id).await {
                // A file turned down is deleted, and its number can be
                // given to someone else's next upload: only this member's
                // own file is theirs to hear about (the guide test's A27).
                Ok(Some(f)) if f.uploaded_by == Some(me) => match f.status {
                    FileStatus::Approved => {
                        self.notify(
                            NoticeKind::Board,
                            format!("Your upload {} was approved: others can see it now.", f.name),
                        );
                        true
                    }
                    FileStatus::Pending => {
                        still.push((id, name, library));
                        continue;
                    }
                },
                Ok(_) => false,
                Err(_) => {
                    still.push((id, name, library));
                    continue;
                }
            };
            // The Transfers line says so too (#73), to terminals that know how.
            if self.visitor.minor >= 2 {
                self.out.push((
                    CONTROL,
                    ToTerminal::Transfer(TransferNews::UploadDecided {
                        name,
                        library,
                        approved,
                    }),
                ));
            }
        }
        self.waiting_uploads = still;
    }
}
