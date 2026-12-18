//! Wire protocol: framing, channels and CBOR messages (docs/protocol.md).
//!
//! No I/O here: [`frame::Outbox`] and [`frame::Inbox`] work on bytes, so the
//! server and the terminal bring their own sockets, and every rule can be
//! tested without a network.

pub mod admin;
pub mod bookmarks;
pub mod chat;
pub mod files;
pub mod forum;
pub mod frame;
pub mod keys;
pub mod live;
pub mod mail;
pub mod moderation;
pub mod msg;
pub mod profile;
pub mod search;
pub mod transfer;

pub use frame::{FrameError, Inbox, Outbox};
pub use msg::{PROTOCOL, ToServer, ToTerminal, decode, encode};
