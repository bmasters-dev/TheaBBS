//! File transfers (protocol.md §8, M5 step 5.3): asked on the Transfers
//! window's channel with `ToServer::Transfer`, answered there with
//! `ToTerminal::Transfer`. The terminal keeps the queue and asks for one
//! download at a time; the board sends chunks a few ahead of what the
//! terminal has confirmed.

use serde::{Deserialize, Serialize};

/// The most bytes in one chunk.
pub const CHUNK: usize = 60 * 1024;
/// How many chunks the board sends ahead of the last confirmed one.
pub const WINDOW: u64 = 8;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransferAsk {
    /// Send a file from `from` (what the terminal already has of it). A
    /// `file` below zero is a mail attachment, `-file` its id
    /// (`mail::AttachmentInfo`): sealed bytes, not charged.
    Download {
        file: i64,
        from: u64,
    },
    /// Everything before `offset` is written down safely.
    Confirm {
        file: i64,
        offset: u64,
    },
    /// Stop sending this file.
    Cancel {
        file: i64,
    },
    /// The member wants to send a file into a library. One upload at a
    /// time; answered by `UploadFrom` or `UploadRefused`.
    Upload {
        library: i64,
        name: String,
        size: u64,
        /// BLAKE3 of the whole file.
        #[serde(with = "serde_bytes")]
        hash: Vec<u8>,
        title: String,
        /// Rich text in CBOR, or empty.
        #[serde(with = "serde_bytes")]
        description: Vec<u8>,
        /// A sealed mail attachment, not a file for a library: `library`,
        /// `title` and `description` are left out, and the board answers
        /// `Attached` when it has it (M5 step 5.7).
        #[serde(default)]
        attachment: bool,
    },
    /// Bytes of the upload under way, at their offset.
    UploadChunk {
        offset: u64,
        #[serde(with = "serde_bytes")]
        data: Vec<u8>,
    },
    CancelUpload,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransferNews {
    /// A download begins (or goes on) at `from`.
    Start {
        file: i64,
        name: String,
        size: u64,
        /// BLAKE3 of the whole file, to check at the end.
        #[serde(with = "serde_bytes")]
        hash: Vec<u8>,
        from: u64,
    },
    Chunk {
        file: i64,
        offset: u64,
        #[serde(with = "serde_bytes")]
        data: Vec<u8>,
    },
    /// The board counted the download: every byte was confirmed.
    Done { file: i64 },
    /// The download cannot go ahead or on; said in plain words.
    Refused { file: i64, why: String },
    /// Send the upload from `from` (what the board kept of an earlier try).
    UploadFrom { from: u64 },
    /// The board has the upload safely up to `offset`.
    Received { offset: u64 },
    /// The upload is in the library.
    Uploaded {
        name: String,
        library: String,
        /// Waiting for the admin before others see it.
        pending: bool,
    },
    /// The upload cannot go ahead or on; said in plain words.
    UploadRefused { why: String },
    /// The sealed attachment is on the board, ready for a letter to bring.
    Attached {
        #[serde(with = "serde_bytes")]
        hash: Vec<u8>,
    },
    /// Protocol 1.2: the admin approved (or took away) an upload of this
    /// visit that was waiting for them, named as in `Uploaded` (#73).
    UploadDecided {
        name: String,
        library: String,
        approved: bool,
    },
}
