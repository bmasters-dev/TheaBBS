//! Videos played in the viewer (D-56, D-57, plan-m5.md 5.5b): the board
//! sends a video's bytes from wherever the player asks, a window of
//! chunks ahead of what it confirmed, as downloads do. Confirmed bytes
//! count against `stream_bytes`, or `music_bytes` for music (D-103), except
//! those this call already paid for (seeking back is free).
//!
//! Music is held to its allowance song by song (#130): a song that would
//! go past what is left is refused before it starts, and every play of a
//! song counts again. A stream from the song's first byte is a new play
//! (the music bar starts each song so; seeking within one play is served
//! from the terminal's own copy).

use super::Session;
use crate::files::{self, Who};
use std::io::SeekFrom;
use std::path::PathBuf;
use thea_expr::Value;
use thea_proto::files::FileNews;
use thea_proto::msg::ToTerminal;
use thea_proto::transfer::{CHUNK, WINDOW};
use thea_store::files::{FileStatus, Media};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tracing::warn;

/// Charges are written once this much is owed (and when a stream ends).
const CHARGE_EVERY: i64 = 1 << 20;

/// The stream under way.
#[derive(Debug)]
pub(super) struct Streaming {
    channel: u32,
    id: u32,
    file: i64,
    path: PathBuf,
    size: u64,
    /// Sent up to here.
    sent: u64,
    /// The player confirmed up to here.
    acked: u64,
    /// What is left of the allowance; `None` is unlimited.
    budget: Option<i64>,
    /// Charged here but not yet written down.
    owed: i64,
    /// A pending upload checked by its uploader or a moderator (D-61):
    /// never charged.
    free: bool,
    /// Music, charged to its own allowance (D-103).
    music: bool,
}

impl Streaming {
    pub(super) fn channel(&self) -> u32 {
        self.channel
    }
}

const GONE: &str = "That file is not on this board, or not open to you.";
const SPENT: &str = "You have streamed as much as your allowance gives for now. Download keeps the video instead, if your download allowance has room.";
const SPENT_MUSIC: &str = "You have played as much music as your allowance gives for now. Download keeps the song instead, if your download allowance has room.";

/// Adds `a..b` to `set` (sorted, apart) and says how many of its bytes
/// were not in it before.
pub(crate) fn add_range(set: &mut Vec<(u64, u64)>, a: u64, b: u64) -> u64 {
    if a >= b {
        return 0;
    }
    let covered: u64 = set.iter().map(|&(s, e)| e.min(b).saturating_sub(s.max(a))).sum();
    let (mut lo, mut hi) = (a, b);
    set.retain(|&(s, e)| {
        if e < lo || s > hi {
            true
        } else {
            lo = lo.min(s);
            hi = hi.max(e);
            false
        }
    });
    let at = set.partition_point(|&(s, _)| s < lo);
    set.insert(at, (lo, hi));
    (b - a) - covered
}

/// Of `a..b`, the bytes not in `set`.
fn uncovered(set: &[(u64, u64)], a: u64, b: u64) -> u64 {
    let covered: u64 = set.iter().map(|&(s, e)| e.min(b).saturating_sub(s.max(a))).sum();
    b.saturating_sub(a).saturating_sub(covered)
}

impl Session {
    /// A screen's `Video` (D-113): the video `name` in the library named
    /// `library`, if this member may watch it there.
    pub(super) async fn find_video(&mut self, library: String, name: String) {
        let news = match self.video_for(&library, &name).await {
            Ok((file, size)) => FileNews::Found {
                library,
                name,
                file,
                size,
            },
            Err(why) => FileNews::NotFound {
                library,
                name,
                why: why.to_string(),
            },
        };
        self.out.push((thea_proto::msg::SCREEN, ToTerminal::Files(news)));
    }

    /// The video's file and size, or why it can't be watched.
    async fn video_for(&self, library: &str, name: &str) -> Result<(i64, u64), &'static str> {
        if self.guest {
            return Err("Guests can't watch videos. Join the board to see this one.");
        }
        let user = self.user().map(|u| u.id).ok_or(GONE)?;
        let store = &self.board.store;
        let lib = match store.library_by_name(library).await {
            Ok(Some(l)) => l,
            _ => match store.library_by_name(&library.to_lowercase()).await {
                Ok(Some(l)) => l,
                _ => return Err(GONE),
            },
        };
        let table = self.table().await;
        let who = Who {
            user,
            guest: false,
            table: &table,
        };
        if !files::may(store, &who, &lib).await.view {
            return Err(GONE);
        }
        let f = match store.file_by_name(lib.id, name).await {
            Ok(Some(f)) if f.status != FileStatus::Pending => f,
            _ => return Err(GONE),
        };
        if f.media != Some(Media::Video) {
            return Err("That file is not a video.");
        }
        if f.missing {
            return Err("The video is missing from the board.");
        }
        Ok((f.id, u64::try_from(f.size).unwrap_or(0)))
    }

    pub(super) async fn stream_ask(&mut self, channel: u32, ask: thea_proto::files::FileAsk) {
        use thea_proto::files::FileAsk;
        match ask {
            FileAsk::Stream { file, id, from } => self.start_stream(channel, file, id, from).await,
            FileAsk::StreamAck { id, upto } => self.stream_acked(id, upto).await,
            FileAsk::StreamStop { id } if self.stream.as_ref().is_some_and(|s| s.id == id) => {
                self.end_stream().await;
            }
            _ => {}
        }
    }

    fn refuse_stream(&mut self, channel: u32, id: u32, why: &str) {
        self.out.push((
            channel,
            ToTerminal::Files(FileNews::StreamRefused { id, why: why.into() }),
        ));
    }

    /// Ends the stream under way, writing down what it owes.
    pub(super) async fn end_stream(&mut self) {
        if let Some(s) = self.stream.take() {
            self.pay(&s).await;
        }
    }

    async fn pay(&self, s: &Streaming) {
        if s.owed <= 0 || s.free {
            return;
        }
        let Some(user) = self.user().map(|u| u.id) else {
            return;
        };
        if let Err(e) = self
            .board
            .store
            .charge_media(user, s.file, if s.music { "music" } else { "stream" }, s.owed)
            .await
        {
            warn!("charging a stream: {e}");
        }
    }

    async fn start_stream(&mut self, channel: u32, file: i64, id: u32, from: u64) {
        self.end_stream().await;
        if self.guest {
            return self.refuse_stream(
                channel,
                id,
                "Guests see the file lists only. Join the board to watch videos and play music.",
            );
        }
        let Some(user) = self.user().cloned() else { return };
        let store = self.board.store.clone();
        let Ok(Some(f)) = store.file(file).await else {
            return self.refuse_stream(channel, id, GONE);
        };
        let Ok(Some(library)) = store.library(f.library_id).await else {
            return self.refuse_stream(channel, id, GONE);
        };
        let table = self.table().await;
        let who = Who {
            user: user.id,
            guest: false,
            table: &table,
        };
        let may = files::may(&store, &who, &library).await;
        let own = f.uploaded_by == Some(user.id);
        let shown = own
            || if f.status == FileStatus::Pending {
                may.view_new
            } else {
                may.view
            };
        if !shown {
            return self.refuse_stream(channel, id, GONE);
        }
        let music = match f.media {
            Some(Media::Video) => false,
            Some(Media::Music) => true,
            _ => return self.refuse_stream(channel, id, "Only videos and music play here."),
        };
        if f.missing {
            return self.refuse_stream(channel, id, "The file is missing from the board.");
        }
        let free = f.status == FileStatus::Pending && (own || may.manage);
        let left = if music {
            "user.left.music_bytes"
        } else {
            "user.left.stream_bytes"
        };
        let budget = match table.values.get(left) {
            Some(Value::Int(n)) if !free => Some(*n),
            _ => None,
        };
        let size = u64::try_from(f.size).unwrap_or(0);
        let from = from.min(size);
        let ahead = size.min(from + WINDOW * CHUNK as u64);
        if music && from == 0 {
            self.streamed.remove(&file);
        }
        let paid = self.streamed.entry(file).or_default();
        if let Some(b) = budget
            && music
        {
            let needed = i64::try_from(uncovered(paid, from, size)).unwrap_or(i64::MAX);
            if needed > 0 && b <= 0 {
                return self.refuse_stream(channel, id, SPENT_MUSIC);
            }
            if needed > b {
                let why = format!(
                    "This song is {}, more than the {} of music your allowance has left for now. Download keeps the song instead, if your download allowance has room.",
                    files::size_words(needed.unsigned_abs()),
                    files::size_words(b.unsigned_abs()),
                );
                return self.refuse_stream(channel, id, &why);
            }
        }
        if budget.is_some_and(|b| b <= 0) && uncovered(paid, from, ahead) > 0 {
            return self.refuse_stream(channel, id, if music { SPENT_MUSIC } else { SPENT });
        }
        self.out.push((
            channel,
            ToTerminal::Files(FileNews::StreamStart { id, file, size }),
        ));
        self.stream = Some(Streaming {
            channel,
            id,
            file,
            path: files::folder(&self.board.config, &library).join(&f.name),
            size,
            sent: from,
            acked: from,
            budget,
            owed: 0,
            free,
            music,
        });
        self.stream_ahead().await;
    }

    async fn stream_acked(&mut self, id: u32, upto: u64) {
        let Some(s) = &mut self.stream else { return };
        if s.id != id {
            return;
        }
        let upto = upto.clamp(s.acked, s.sent);
        let paid = self.streamed.entry(s.file).or_default();
        let new = i64::try_from(add_range(paid, s.acked, upto)).unwrap_or(i64::MAX);
        s.acked = upto;
        s.owed += new;
        if let Some(b) = &mut s.budget {
            *b -= new;
        }
        let spent = s.budget.is_some_and(|b| b <= 0) && s.acked < s.size;
        let (channel, owed, music) = (s.channel, s.owed, s.music);
        if spent {
            self.end_stream().await;
            return self.refuse_stream(channel, id, if music { SPENT_MUSIC } else { SPENT });
        }
        if owed >= CHARGE_EVERY
            && let Some(s) = self.stream.take()
        {
            self.pay(&s).await;
            self.stream = Some(Streaming { owed: 0, ..s });
        }
        self.stream_ahead().await;
    }

    /// Sends chunks until [`WINDOW`] are on their way unconfirmed.
    async fn stream_ahead(&mut self) {
        if self.board.stopping() {
            return;
        }
        let Some(s) = &mut self.stream else { return };
        let end = s.size.min(s.acked + WINDOW * CHUNK as u64);
        if s.sent >= end {
            return;
        }
        let read = async {
            let mut f = tokio::fs::File::open(&s.path).await?;
            f.seek(SeekFrom::Start(s.sent)).await?;
            let mut chunks = Vec::new();
            let mut at = s.sent;
            while at < end {
                let want = usize::try_from((end - at).min(CHUNK as u64)).unwrap_or(CHUNK);
                let mut data = vec![0u8; want];
                f.read_exact(&mut data).await?;
                chunks.push((at, data));
                at += want as u64;
            }
            Ok::<_, std::io::Error>((chunks, at))
        };
        match read.await {
            Ok((chunks, at)) => {
                s.sent = at;
                let (channel, id) = (s.channel, s.id);
                for (offset, data) in chunks {
                    self.out.push((
                        channel,
                        ToTerminal::Files(FileNews::StreamChunk { id, offset, data }),
                    ));
                }
            }
            Err(e) => {
                warn!(file = %s.path.display(), "stream: {e} (changed on disk? run library scan)");
                let (channel, id) = (s.channel, s.id);
                self.end_stream().await;
                self.refuse_stream(channel, id, "That video cannot be read on the board just now.");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_charge_each_byte_once() {
        let mut set = Vec::new();
        assert_eq!(add_range(&mut set, 0, 100), 100);
        assert_eq!(add_range(&mut set, 50, 150), 50, "the overlap is free");
        assert_eq!(add_range(&mut set, 300, 400), 100);
        assert_eq!(set, [(0, 150), (300, 400)]);
        assert_eq!(add_range(&mut set, 0, 400), 150, "only the gap");
        assert_eq!(set, [(0, 400)]);
        assert_eq!(add_range(&mut set, 10, 10), 0);
        assert_eq!(uncovered(&set, 350, 500), 100);
    }
}
