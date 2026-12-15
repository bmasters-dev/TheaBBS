//! Downloads for one session (M5 step 5.3, protocol.md §8): the file on
//! its way, a window of chunks ahead of what the terminal confirmed, and
//! the charge against the member's allowances as bytes are confirmed.

use super::Session;
use crate::activity::Kind;
use crate::files::{self, Who};
use std::io::SeekFrom;
use std::path::PathBuf;
use thea_expr::Value;
use thea_proto::msg::{SlotKind, ToTerminal};
use thea_proto::transfer::{CHUNK, TransferAsk, TransferNews, WINDOW};
use thea_store::files::FileStatus;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tracing::{info, warn};

/// The download under way.
#[derive(Debug)]
pub(super) struct Outgoing {
    channel: u32,
    file: i64,
    name: String,
    path: PathBuf,
    size: u64,
    /// Sent up to here.
    sent: u64,
    /// The terminal confirmed up to here.
    confirmed: u64,
    /// This call's charge row for the file.
    row: Option<i64>,
    /// A sealed mail attachment: never charged or counted.
    attachment: bool,
    /// A pending upload fetched by its uploader or a moderator to check
    /// it (D-61): never charged or counted.
    free: bool,
}

pub(super) const GONE: &str = "That file is not on this board, or not open to you.";

/// A number from the member's facts; `None` when blank (unlimited).
fn left(t: &crate::facts::Table, name: &str) -> Option<i64> {
    match t.values.get(name) {
        Some(Value::Int(n)) => Some(*n),
        _ => None,
    }
}

impl Outgoing {
    pub(super) fn channel(&self) -> u32 {
        self.channel
    }
}

impl Session {
    /// Opens the Transfers window, or brings it forward.
    pub(super) fn open_transfers(&mut self) {
        if self.user().is_some() {
            self.open_slot(SlotKind::Transfers, "Transfers");
        }
    }

    pub(super) async fn transfer(&mut self, channel: u32, ask: TransferAsk) {
        match ask {
            TransferAsk::Download { file, from } => self.start_download(channel, file, from).await,
            TransferAsk::Confirm { file, offset } => self.confirmed(file, offset).await,
            TransferAsk::Upload {
                library,
                name,
                size,
                hash,
                title,
                description,
                attachment,
            } => {
                self.start_upload(
                    channel,
                    super::upload::Offer {
                        library,
                        name,
                        size,
                        hash,
                        title,
                        description,
                        attachment,
                    },
                )
                .await;
            }
            TransferAsk::UploadChunk { offset, data } => self.upload_chunk(offset, data).await,
            TransferAsk::CancelUpload => self.cancel_upload().await,
            TransferAsk::Cancel { file } => {
                if self.download.as_ref().is_some_and(|d| d.file == file)
                    && let Some(d) = self.download.take()
                {
                    info!(file = %d.name, at = d.confirmed, "download cancelled");
                }
            }
        }
    }

    pub(super) fn refuse_download(&mut self, channel: u32, file: i64, why: impl Into<String>) {
        self.out.push((
            channel,
            ToTerminal::Transfer(TransferNews::Refused {
                file,
                why: why.into(),
            }),
        ));
    }

    async fn start_download(&mut self, channel: u32, file: i64, from: u64) {
        self.download_checked(channel, file, from, false).await;
    }

    /// After the member agreed to a file's price and paid it.
    pub(super) async fn start_download_paid(&mut self, channel: u32, file: i64, from: u64) {
        self.download_checked(channel, file, from, true).await;
    }

    /// Every check, then the download: `paid` once its price is settled.
    async fn download_checked(&mut self, channel: u32, file: i64, from: u64, paid: bool) {
        let Some(user) = self.user().cloned() else { return };
        // One at a time: a new request replaces the one under way.
        self.download = None;
        if file < 0 {
            return self.start_attachment(channel, file, from).await;
        }
        let store = self.board.store.clone();
        let (Ok(Some(f)), table) = (store.file(file).await, self.table().await) else {
            return self.refuse_download(channel, file, GONE);
        };
        let Ok(Some(library)) = store.library(f.library_id).await else {
            return self.refuse_download(channel, file, GONE);
        };
        let who = Who {
            user: user.id,
            guest: self.guest,
            table: &table,
        };
        let may = files::may(&store, &who, &library).await;
        let own = !self.guest && f.uploaded_by == Some(user.id);
        let allowed = own
            || match f.status {
                FileStatus::Pending => may.download_new,
                FileStatus::Approved => may.download,
            };
        if !allowed {
            return self.refuse_download(channel, file, GONE);
        }
        let free = f.status == FileStatus::Pending && (own || may.manage);
        if f.missing {
            return self.refuse_download(channel, file, "That file is missing from the board just now.");
        }
        let size = u64::try_from(f.size).unwrap_or(0);
        if from > size {
            return self.hostile("a download from past the end of the file");
        }
        // What it would cost: the bytes not yet confirmed on an earlier try.
        let confirmed =
            u64::try_from(store.transfer_confirmed(user.id, file).await.unwrap_or(0)).unwrap_or(0);
        let cost = size.saturating_sub(from.max(confirmed));
        // The ratio first, so its refusal says what would help (D-72).
        if !free
            && let Some(n) = left(&table, "user.ratio.files")
            && left(&table, "user.left.ratio_files").is_some_and(|l| l < 1)
        {
            let why = format!(
                "Upload something to download more: this board's ratio is {} to 1, and your free start is used up.",
                crate::words::count(n, "file", "files")
            );
            return self.refuse_download(channel, file, why);
        }
        if !free
            && let Some(n) = left(&table, "user.ratio.bytes")
            && let Some(l) = left(&table, "user.left.ratio_bytes")
            && i64::try_from(cost).unwrap_or(i64::MAX) > l
        {
            let why = format!(
                "Upload something to download more: {} is {}, and this board's ratio of {n} to 1 leaves you {}.",
                f.name,
                files::size_words(cost),
                files::size_words(u64::try_from(l).unwrap_or(0))
            );
            return self.refuse_download(channel, file, why);
        }
        let bytes_left = left(&table, "user.left.download_bytes");
        let files_left = left(&table, "user.left.download_files");
        if !free && files_left.is_some_and(|n| n < 1) {
            return self.refuse_download(channel, file, "You have no downloads left for now.");
        }
        if !free
            && let Some(n) = bytes_left
            && i64::try_from(cost).unwrap_or(i64::MAX) > n
        {
            return self.refuse_download(
                channel,
                file,
                format!(
                    "{} is {}, and you have {} of downloads left for now.",
                    f.name,
                    files::size_words(cost),
                    files::size_words(u64::try_from(n).unwrap_or(0))
                ),
            );
        }
        // A price (Q7): asked once, after the allowances say yes. Never
        // for the uploader's own file.
        if !free && !own && !paid {
            let price = self.price_of(&f).await;
            if self.price_first(channel, file, from, &f.name, price).await {
                return;
            }
        }
        let path = files::folder(&self.board.config, &library).join(&f.name);
        info!(file = %f.name, from, size, "download");
        self.out.push((
            channel,
            ToTerminal::Transfer(TransferNews::Start {
                file,
                name: f.name.clone(),
                size,
                hash: f.hash.clone(),
                from,
            }),
        ));
        self.download = Some(Outgoing {
            channel,
            file,
            name: f.name,
            path,
            size,
            sent: from,
            confirmed: from,
            row: None,
            attachment: false,
            free,
        });
        if size == from {
            // Nothing left to send: the terminal confirms at once.
            return;
        }
        self.send_ahead().await;
    }

    /// A sealed mail attachment, `-file`: for anyone with a copy of the
    /// letter that brings it. Not charged: it counts against the sender's
    /// mail limits instead (plan-m5.md 5.7).
    async fn start_attachment(&mut self, channel: u32, file: i64, from: u64) {
        const NOT_YOURS: &str = "That attachment is not in your mail.";
        let Some((me, _)) = self.member() else {
            return self.refuse_download(channel, file, NOT_YOURS);
        };
        let Ok(Some(a)) = self.board.store.attachment_for(me, file.saturating_neg()).await else {
            return self.refuse_download(channel, file, NOT_YOURS);
        };
        let size = u64::try_from(a.size).unwrap_or(0);
        if from > size {
            return self.hostile("a download from past the end of the file");
        }
        let path = self.attachment_path(&a.hash);
        let name = format!("attachment-{}", a.id);
        info!(attachment = a.id, from, size, "attachment download");
        self.out.push((
            channel,
            ToTerminal::Transfer(TransferNews::Start {
                file,
                name: name.clone(),
                size,
                hash: a.hash,
                from,
            }),
        ));
        self.download = Some(Outgoing {
            channel,
            file,
            name,
            path,
            size,
            sent: from,
            confirmed: from,
            row: None,
            attachment: true,
            free: true,
        });
        if size > from {
            self.send_ahead().await;
        }
    }

    /// Sends chunks until [`WINDOW`] are on their way unconfirmed.
    async fn send_ahead(&mut self) {
        if self.board.stopping() {
            return;
        }
        let Some(d) = &mut self.download else { return };
        let end = d.size.min(d.confirmed + WINDOW * CHUNK as u64);
        if d.sent >= end {
            return;
        }
        let mut f = match tokio::fs::File::open(&d.path).await {
            Ok(f) => f,
            Err(e) => {
                warn!(file = %d.path.display(), "download: {e}");
                let (channel, file) = (d.channel, d.file);
                self.download = None;
                return self.refuse_download(
                    channel,
                    file,
                    "That file cannot be read on the board just now.",
                );
            }
        };
        let mut chunks = Vec::new();
        let mut failed = None;
        if let Err(e) = f.seek(SeekFrom::Start(d.sent)).await {
            failed = Some(e);
        }
        while failed.is_none() && d.sent < end {
            let want = usize::try_from((end - d.sent).min(CHUNK as u64)).unwrap_or(CHUNK);
            let mut data = vec![0u8; want];
            match f.read_exact(&mut data).await {
                Ok(_) => {
                    chunks.push((d.sent, data));
                    d.sent += want as u64;
                }
                Err(e) => failed = Some(e),
            }
        }
        let (channel, file) = (d.channel, d.file);
        if let Some(e) = failed {
            warn!(file = %d.path.display(), "download: {e} (changed on disk? run library scan)");
            self.download = None;
            return self.refuse_download(channel, file, "That file cannot be read on the board just now.");
        }
        for (offset, data) in chunks {
            self.out.push((
                channel,
                ToTerminal::Transfer(TransferNews::Chunk { file, offset, data }),
            ));
        }
    }

    async fn confirmed(&mut self, file: i64, offset: u64) {
        let Some(user) = self.user().map(|u| u.id) else {
            return;
        };
        let Some(d) = &mut self.download else { return };
        if d.file != file {
            // A confirmation that crossed a cancel: nothing to do.
            return;
        }
        if offset > d.sent || offset < d.confirmed {
            return self.hostile("a download confirmed out of order");
        }
        d.confirmed = offset;
        if d.attachment || d.free {
            if offset == d.size {
                let (channel, attachment, name) = (d.channel, d.attachment, d.name.clone());
                self.download = None;
                if !attachment {
                    self.log(Kind::Download, format!("{name} (free)"), Some(file))
                        .await;
                    if let Some(m) = self.me_member() {
                        self.happened(thea_addon::Event::Download(m, name.clone()));
                    }
                }
                self.out
                    .push((channel, ToTerminal::Transfer(TransferNews::Done { file })));
            } else {
                self.send_ahead().await;
            }
            return;
        }
        let store = self.board.store.clone();
        match store
            .charge_download(d.row, user, file, i64::try_from(offset).unwrap_or(i64::MAX))
            .await
        {
            Ok((row, _)) => d.row = Some(row),
            Err(e) => warn!("charging a download: {e}"),
        }
        if offset == d.size {
            let (channel, row, name) = (d.channel, d.row, d.name.clone());
            self.download = None;
            if let Some(row) = row
                && let Err(e) = store.finish_download(row, user, file).await
            {
                warn!("counting a download: {e}");
            }
            // Its uploader earns credit (D-61).
            let rules = &self.board.config.files;
            match store
                .earn_credit(file, user, rules.upload_credit, rules.credit_cap)
                .await
            {
                Ok(Some((uploader, bytes))) => info!(file = %name, uploader, bytes, "upload credit"),
                Ok(None) => {}
                Err(e) => warn!("upload credit: {e}"),
            }
            info!(file = %name, "downloaded");
            if let Some(m) = self.me_member() {
                self.happened(thea_addon::Event::Download(m, name.clone()));
            }
            self.log(Kind::Download, name, Some(file)).await;
            self.out
                .push((channel, ToTerminal::Transfer(TransferNews::Done { file })));
            // What is left of the member's allowances shows on screens.
            self.refresh().await;
            return;
        }
        self.send_ahead().await;
    }
}
