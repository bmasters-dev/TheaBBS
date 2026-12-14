//! Live events (docs/protocol.md §9): notices, pages and do-not-disturb.
//! All of them travel on channel 0.

use serde::{Deserialize, Serialize};

/// What a notice is about; the terminal may show each kind its own way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoticeKind {
    /// From the sysop, to everyone on or to one caller.
    Broadcast,
    /// About a page: sent, answered, or not answered.
    Page,
    /// A forum message addressed to the caller.
    Forum,
    /// New mail (M4 step 4.8).
    Mail,
    /// Someone mentioned the caller in a chat room.
    Chat,
    /// Anything else the board has to say.
    Board,
}

/// A small message the terminal shows without disturbing the screen: a
/// toast, then a line in the status bar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    pub kind: NoticeKind,
    pub text: String,
}

impl Notice {
    pub fn new(kind: NoticeKind, text: impl Into<String>) -> Notice {
        Notice {
            kind,
            text: text.into(),
        }
    }
}

/// How the paged caller answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PageAnswer {
    Accept,
    Refuse,
    /// Refuse, and turn "do not disturb" on.
    DoNotDisturb,
}

/// The longest note a page may carry, in characters.
pub const MAX_PAGE_NOTE: usize = 200;
/// The longest message left for the sysop, in characters.
pub const MAX_SYSOP_MESSAGE: usize = 2000;
