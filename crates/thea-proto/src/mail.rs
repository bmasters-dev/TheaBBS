//! The Mail window's messages (protocol.md §6, e2e.md §4, M4 step 4.8):
//! asked on the window's own channel with `ToServer::Mail`, answered there
//! with `ToTerminal::Mail`. Letters travel sealed; the server sees who,
//! when and how big, never what.

use crate::keys::PublicKeys;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MailFolder {
    Inbox,
    Sent,
    Archive,
}

/// What the Mail window asks for or does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MailAsk {
    /// A folder's letters, newest first.
    Folder(MailFolder),
    /// The public keys to seal a letter to, by handle as typed.
    Recipients {
        #[serde(rename = "handles")]
        usernames: Vec<String>,
    },
    /// A sealed letter (`thea_e2e::letter::seal`), with the sealed
    /// files it brings, uploaded first (`TransferAsk::Upload` with
    /// `attachment`).
    Send {
        to: Vec<String>,
        #[serde(with = "serde_bytes")]
        envelope: Vec<u8>,
        #[serde(default)]
        attachments: Vec<AttachmentRef>,
    },
    /// The member opened a copy.
    Read {
        copy: i64,
    },
    Move {
        copy: i64,
        to: MailFolder,
    },
    Delete {
        copy: i64,
    },
}

/// One copy of a letter in the member's folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailItem {
    pub copy: i64,
    pub folder: MailFolder,
    /// The sender's handle as the board knows it.
    pub from: String,
    /// Written by the board: sealed but not signed.
    pub from_system: bool,
    pub to: Vec<String>,
    /// Seconds since 1970, by the board's clock.
    pub sent_at: i64,
    pub size: u64,
    pub read: bool,
    #[serde(with = "serde_bytes")]
    pub envelope: Vec<u8>,
    /// The sealed files that came with it; their names and keys are in
    /// the envelope, matched by hash.
    #[serde(default)]
    pub attachments: Vec<AttachmentInfo>,
}

/// A sealed file a letter brings: its size and BLAKE3, as uploaded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentRef {
    pub size: u64,
    #[serde(with = "serde_bytes")]
    pub hash: Vec<u8>,
}

/// A sealed file on the board, to fetch with `TransferAsk::Download` and
/// `file: -id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentInfo {
    pub id: i64,
    pub size: u64,
    #[serde(with = "serde_bytes")]
    pub hash: Vec<u8>,
}

/// What the board knows about a recipient.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Recipient {
    Keys(PublicKeys),
    /// A member without keys yet: they get them at their next call.
    NoKeys,
    Unknown,
}

/// The server's answers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MailNews {
    Folder {
        folder: MailFolder,
        items: Vec<MailItem>,
        /// More letters than were sent.
        more: bool,
    },
    /// For each handle asked, in order: as typed, as the board spells it
    /// (`None` for no such member), and what it knows.
    Recipients(Vec<(String, Option<String>, Recipient)>),
    Sent,
    /// Something could not be done; said in plain words.
    Refused(String),
    /// A letter arrived while the window was open.
    Arrived,
    /// Start a new letter to these handles (a screen's `WriteMail`).
    Write {
        to: String,
    },
    /// How many files a letter may bring, and how many bytes together
    /// (sealed); sent when the window opens.
    Limits {
        files: u32,
        bytes: u64,
    },
}
