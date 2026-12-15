//! The Search window's messages (plan-m5.md 5.6, content.md §7): asked on
//! the window's own channel with `ToServer::Search`, answered there with
//! `ToTerminal::Search`. Every group holds only what the member may see.

use serde::{Deserialize, Serialize};

/// The most results of one kind in an answer.
pub const MAX_HITS: usize = 50;
/// The longest search the board takes, in bytes.
pub const MAX_WORDS: usize = 200;

/// What the Search window asks for or does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SearchAsk {
    /// Results for these words (all of them must be there; the last may be
    /// the start of a word).
    Find { words: String },
    /// Opens a result in its own window.
    Open(Found),
}

/// A result to open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Found {
    File(i64),
    Message(i64),
    Document(String),
    /// A member: opens a new letter to them (#77).
    Member(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SearchNews {
    Results(Box<Results>),
    /// The search could not be done, or a result not opened; in plain words.
    Refused(String),
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Results {
    /// The words these are the results for.
    pub words: String,
    pub files: Vec<FileHit>,
    pub messages: Vec<MessageHit>,
    pub documents: Vec<DocumentHit>,
    pub members: Vec<MemberHit>,
    /// A group had more than [`MAX_HITS`]: files, messages, documents,
    /// members.
    pub more: [bool; 4],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileHit {
    pub id: i64,
    pub name: String,
    /// The title, or a few words around the match in the description.
    pub about: String,
    pub library: String,
    pub size: u64,
    /// Unix seconds.
    pub uploaded: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MessageHit {
    pub id: i64,
    pub topic: String,
    #[serde(rename = "conference")]
    pub forum: String,
    pub author: Option<String>,
    /// Unix seconds.
    pub at: i64,
    /// A few words around the match.
    pub snippet: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentHit {
    pub name: String,
    pub title: String,
    pub snippet: String,
}

/// A member's profile line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemberHit {
    #[serde(rename = "handle")]
    pub username: String,
    pub location: String,
    /// The first line of what they wrote about themselves.
    pub about: String,
    /// Unix seconds.
    pub since: i64,
    #[serde(rename = "last_call")]
    pub last_visit: Option<i64>,
    #[serde(rename = "calls")]
    pub visits: i64,
    /// The profile fields the searcher may see: (label, value). Fields
    /// only the admin sees are among them for an admin.
    #[serde(default)]
    pub fields: Vec<(String, String)>,
    /// Their small picture (a square JPEG), if they have one.
    #[serde(default, with = "serde_bytes")]
    pub picture: Option<Vec<u8>>,
    /// Hidden by reports: nothing of the profile is shown (but to the
    /// admin, who sees it all and this mark).
    #[serde(default)]
    pub hidden: bool,
}
