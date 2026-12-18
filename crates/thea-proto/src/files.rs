//! The Files window's messages (protocol.md §6, content.md §2, M5 step
//! 5.2): asked on the window's own channel with `ToServer::Files`,
//! answered there with `ToTerminal::Files`. Descriptions are rich-text
//! documents in their CBOR form; the terminal checks them before showing
//! them.

use serde::{Deserialize, Serialize};

/// What the Files window asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileAsk {
    /// The libraries of the window's forum that the member may see.
    Libraries,
    /// A library's files. The library counts as seen from then on.
    Library {
        library: i64,
    },
    /// One file's details.
    Details {
        file: i64,
    },
    /// Files added since the member last looked, in every library they
    /// may see on the board.
    NewFiles,
    /// A picture's large copy for the viewer (D-55); counts against the
    /// viewing allowance once a call (D-57).
    View {
        file: i64,
    },
    /// Play a video in the viewer (D-56): send its bytes from `from`.
    /// Asking again (a seek) ends the stream before; `id` tells the
    /// streams apart.
    Stream {
        file: i64,
        id: u32,
        from: u64,
    },
    /// The player has stored up to `upto`; send on from there. The
    /// terminal confirms only a little ahead of what it played, so the
    /// charge follows the watching (D-57).
    StreamAck {
        id: u32,
        upto: u64,
    },
    StreamStop {
        id: u32,
    },
    /// Uploads waiting for approval in every library the member moderates
    /// (`admin.files`), oldest first (D-61).
    Waiting,
    /// A moderator approves a pending upload, with a one-off `bonus` of
    /// download allowance for the uploader (0 for none; at most
    /// [`MAX_BONUS_MIB`]).
    Approve {
        file: i64,
        bonus_mib: u32,
    },
    /// A moderator turns a pending upload down: it is deleted, and the
    /// uploader gets `reason` (at most [`MAX_REASON`] characters) by mail.
    Reject {
        file: i64,
        reason: String,
    },
    /// Gives a picture, video or song 1 to 5 stars; 0 takes the member's
    /// rating back (D-105, protocol 1.2). Answered with `Rated`.
    Rate {
        file: i64,
        stars: u8,
    },
    /// A screen's video (D-113, protocol 1.3), on channel 1: the video
    /// `name` in the library `library` (its short name), if the member may
    /// watch it. Answered with `Found` or `NotFound`; `Stream` then plays it,
    /// on channel 1 too.
    Find {
        library: String,
        name: String,
    },
}

/// The largest one-off bonus a moderator can give at approval, in MiB.
pub const MAX_BONUS_MIB: u32 = 1_000_000;
/// The longest reason for turning an upload down, in characters.
pub const MAX_REASON: usize = 1000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryInfo {
    pub id: i64,
    pub name: String,
    pub title: String,
    pub description: String,
    /// Files the member can see in it.
    pub files: u32,
    /// Of those, added since the member last opened it.
    pub new: u32,
    /// The admin shows it as a gallery at first (D-54); never for guests,
    /// who only see lists (D-57).
    #[serde(default)]
    pub thumbnails: bool,
    /// The member's uploads here are approved at once: they moderate it,
    /// the admin does not moderate it, or the member is trusted (D-62).
    #[serde(default)]
    pub straight_in: bool,
    /// The member's own uploads here still waiting for approval.
    #[serde(default)]
    pub yours_waiting: u32,
    /// The admin keeps the camera's notes in uploaded photos (#76): the
    /// terminal doesn't offer to leave them out, and says so instead.
    #[serde(default)]
    pub keeps_camera_notes: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileInfo {
    pub id: i64,
    pub library: i64,
    /// The library's title, for lists that mix libraries.
    pub library_title: String,
    pub name: String,
    pub title: String,
    pub size: u64,
    /// BLAKE3 of the bytes (names the terminal's partial file).
    #[serde(with = "serde_bytes")]
    pub hash: Vec<u8>,
    /// The file's own date, seconds since 1970.
    pub file_date: i64,
    /// When it came to the board.
    pub uploaded_at: i64,
    /// Who sent it; `None` for files the admin put in the folder.
    pub uploader: Option<String>,
    pub downloads: u32,
    /// Waiting for the admin's approval.
    pub pending: bool,
    /// Its bytes are gone from the board's folder.
    pub missing: bool,
    /// Added since the member last opened the library.
    pub new: bool,
    /// A picture, a video or music, for galleries (D-54, D-103).
    #[serde(default)]
    pub media: Option<MediaKind>,
    /// Its thumbnail (at most 320 pixels on the long side), fetched with
    /// `GetAsset`; never sent to guests (D-57).
    #[serde(default)]
    pub thumbnail: Option<thea_screen::AssetHash>,
    /// A video's or a song's length in seconds.
    #[serde(default)]
    pub seconds: Option<u32>,
    /// One line for lists: the title, or the description's first line.
    #[serde(default)]
    pub summary: String,
    /// Credits a download costs (0: free); a file paid for once is not
    /// charged again.
    #[serde(default)]
    pub price: i64,
    /// Its star rating in tenths of a star (10 to 50), weighted by stars
    /// so a few 1-stars can't drag a liked file down (D-105); 0 until
    /// someone rates it.
    #[serde(default)]
    pub rating: u8,
    /// How many members rated it.
    #[serde(default)]
    pub ratings: u32,
    /// The stars this member gave it (0: none).
    #[serde(default)]
    pub mine: u8,
    /// This member may rate it: a picture, video or song, not their own
    /// upload, and not as a guest.
    #[serde(default)]
    pub rateable: bool,
}

/// A rating in tenths of a star, as people read it: 43 is "4.3".
pub fn stars_words(tenths: u8) -> String {
    format!("{}.{}", tenths / 10, tenths % 10)
}

/// A rating (1.0 to 5.0) in tenths of a star, rounded; 0 for none.
pub fn tenths(rating: Option<f64>) -> u8 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 10..=50 first"
    )]
    rating.map_or(0, |r| (r * 10.0).round().clamp(10.0, 50.0) as u8)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaKind {
    Picture,
    Video,
    /// A song or other sound file, played with the music player (D-103,
    /// protocol 1.2; older terminals are sent `None`).
    Music,
}

/// What the member may do in the library on show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FileRights {
    pub download: bool,
    pub upload: bool,
    /// `admin.files`: approve, edit and remove.
    pub manage: bool,
    /// Pictures open in the viewer and the gallery shows thumbnails;
    /// never for guests (D-57).
    #[serde(default)]
    pub view: bool,
}

/// The server's answers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FileNews {
    Libraries(Vec<LibraryInfo>),
    Files {
        library: LibraryInfo,
        files: Vec<FileInfo>,
        rights: FileRights,
    },
    Details {
        /// Boxed: the largest answer would make every message bigger.
        file: Box<FileInfo>,
        /// Rich text in CBOR, or empty.
        #[serde(with = "serde_bytes")]
        description: Vec<u8>,
        /// Board pictures the description shows, by name.
        #[serde(default)]
        pictures: Vec<(String, thea_screen::AssetHash)>,
        rights: FileRights,
        /// What an archive holds (plan-m5.md 5.5).
        #[serde(default)]
        listing: Option<Box<Listing>>,
        /// For moderators, a pending upload's look-alikes already on the
        /// board, as "library/name" (D-61).
        #[serde(default)]
        looks_like: Vec<String>,
    },
    /// Newest first, at most [`MAX_NEW_FILES`].
    NewFiles(Vec<FileInfo>),
    /// How many files are new to the member in every library they may see
    /// on the board, sent after `Libraries`: the count for **New files**,
    /// which lists other forums' libraries too.
    NewTotal(u32),
    /// Something asked for could not be done; said in plain words.
    Refused(String),
    /// A screen's `Upload(library)`: offer to upload into this library.
    UploadHere {
        library: i64,
    },
    /// The large copy to show for `View`, fetched with `GetAsset`.
    Viewing {
        file: i64,
        picture: thea_screen::AssetHash,
    },
    /// `View` could not be done, and why.
    ViewRefused {
        file: i64,
        why: String,
    },
    /// A stream begins at the `from` asked.
    StreamStart {
        id: u32,
        file: i64,
        size: u64,
    },
    StreamChunk {
        id: u32,
        offset: u64,
        #[serde(with = "serde_bytes")]
        data: Vec<u8>,
    },
    /// The stream cannot go ahead or on; said in plain words.
    StreamRefused {
        id: u32,
        why: String,
    },
    /// Answers `Find` (protocol 1.3): the video to `Stream`.
    Found {
        library: String,
        name: String,
        file: i64,
        size: u64,
    },
    /// Answers `Find`: the video can't be played, said in plain words.
    NotFound {
        library: String,
        name: String,
        why: String,
    },
    /// Answers `Waiting`.
    Waiting(Vec<FileInfo>),
    /// Answers `Rate`: the file's rating now, and the member's own stars.
    Rated {
        file: i64,
        /// Tenths of a star; 0 for none.
        rating: u8,
        ratings: u32,
        mine: u8,
    },
    /// A pending upload was approved or turned down; `text` says which.
    Moderated {
        file: i64,
        text: String,
    },
}

/// What an archive holds: names, sizes and dates, never the files.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Listing {
    /// At most [`MAX_LISTING`], in the archive's order.
    pub entries: Vec<ListEntry>,
    /// The archive holds more than are listed.
    pub more: bool,
    /// How many it says it holds, when it says.
    pub total: Option<u64>,
    /// Why the list could not be read (or not all of it), in words.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListEntry {
    /// Cleaned for showing: no control or direction-changing characters.
    pub name: String,
    pub size: u64,
    /// Seconds since 1970, if the archive keeps dates.
    pub date: Option<i64>,
    pub folder: bool,
}

/// The most entries a listing keeps.
pub const MAX_LISTING: usize = 10_000;

/// The most files a New files list carries.
pub const MAX_NEW_FILES: usize = 500;
