//! Chat rooms (M4 step 4.6, content.md §6): what a Chat window asks and
//! hears, on its own channel.

use serde::{Deserialize, Serialize};

/// The longest line a member may say, in characters.
pub const MAX_LINE: usize = 500;

/// A Chat window's request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChatAsk {
    /// A line as typed; `/me waves` is an action.
    Say(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineKind {
    Said,
    /// `/me`: "Pat waves".
    Action,
    Joined,
    Left,
    /// From the board itself (the topic changed, a line was refused).
    Board,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatLine {
    /// Unix seconds.
    pub at: i64,
    pub from: String,
    pub kind: LineKind,
    pub text: String,
}

/// How the board ends a line it refused for coming too fast: the terminal
/// then puts the line back in the box (#75).
pub const NOT_SENT: &str = "That line was not sent.";

/// What a Chat window hears.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChatNews {
    /// Sent once on opening (and on resuming): the room, who is in it, and
    /// the last lines when the room keeps a log.
    Room {
        title: String,
        topic: String,
        people: Vec<String>,
        backlog: Vec<ChatLine>,
        /// The room keeps a log: what is said here is stored.
        logged: bool,
    },
    Line(ChatLine),
    /// Who is in the room now, after someone came or went.
    People(Vec<String>),
}

// ----- private chat (M4 step 4.9, e2e.md §5) ------------------------------

/// The largest sealed message a private chat window may relay, in bytes.
pub const MAX_RELAY: usize = 16 * 1024;

/// A private chat window's request: something sealed for the other
/// member (`thea_e2e::private::Wire`), relayed and forgotten.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PrivateAsk {
    Relay(#[serde(with = "serde_bytes")] Vec<u8>),
}

/// What a private chat window hears.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PrivateNews {
    /// The chat begins. The member who paged (`requester`) waits for the
    /// other's offer; the other sends one. `peer_keys` are the public keys
    /// the board holds for the other member, to check the handshake
    /// against when the terminal has none remembered.
    Start {
        peer: String,
        #[serde(rename = "pager")]
        requester: bool,
        peer_keys: Option<crate::keys::PublicKeys>,
    },
    /// Something the other member sealed.
    Relay(#[serde(with = "serde_bytes")] Vec<u8>),
    /// The other member closed the window or left.
    Left,
}
