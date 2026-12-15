//! Live events (docs/protocol.md §9): notices, chat requests and do-not-disturb.
//! All of them travel on channel 0.

use serde::{Deserialize, Serialize};

/// What a notice is about; the terminal may show each kind its own way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoticeKind {
    /// From the admin, to everyone on or to one member.
    Broadcast,
    /// About a chat request: sent, answered, or not answered.
    #[serde(rename = "Page")]
    ChatRequest,
    /// A forum message addressed to the member.
    Forum,
    /// New mail (M4 step 4.8).
    Mail,
    /// Someone mentioned the member in a chat room.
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

/// How the paged member answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChatAnswer {
    Accept,
    Refuse,
    /// Refuse, and turn "do not disturb" on.
    DoNotDisturb,
}

/// The longest note a page may carry, in characters.
pub const MAX_PAGE_NOTE: usize = 200;
/// The longest message left for the admin, in characters.
pub const MAX_ADMIN_MESSAGE: usize = 2000;
