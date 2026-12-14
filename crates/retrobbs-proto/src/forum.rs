//! The Forums window's messages (protocol.md §6, content.md §3): asked on
//! the window's own channel with `ToServer::Forum`, answered there with
//! `ToTerminal::Forum`. Message bodies are rich-text documents in their
//! CBOR form; the terminal checks them before showing them.

use serde::{Deserialize, Serialize};

/// What the Forums window asks for or does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ForumAsk {
    /// The conferences the caller may read.
    Conferences,
    /// A conference's topics.
    Topics {
        conference: i64,
    },
    /// A topic's messages; they are then marked read.
    Topic {
        topic: i64,
    },
    /// The next topic in the conference with something unread.
    NextUnread {
        conference: i64,
    },
    MarkAllRead {
        conference: i64,
    },
    NewTopic {
        conference: i64,
        title: String,
        #[serde(with = "serde_bytes")]
        body: Vec<u8>,
        /// A handle the public message is addressed to.
        #[serde(default)]
        to: Option<String>,
    },
    Reply {
        topic: i64,
        parent: Option<i64>,
        #[serde(with = "serde_bytes")]
        body: Vec<u8>,
        #[serde(default)]
        to: Option<String>,
    },
    Edit {
        message: i64,
        #[serde(with = "serde_bytes")]
        body: Vec<u8>,
    },
    Delete {
        message: i64,
    },
    /// Moderators only (`admin.forums`).
    Moderate {
        topic: i64,
        change: TopicChange,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TopicChange {
    Lock(bool),
    Sticky(bool),
    Rename(String),
    /// To another conference, by id.
    Move(i64),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConferenceInfo {
    pub id: i64,
    pub name: String,
    pub title: String,
    pub description: String,
    pub topics: u32,
    pub unread: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopicInfo {
    pub id: i64,
    pub conference: i64,
    pub title: String,
    pub started_by: String,
    pub started_at: i64,
    pub last_post_at: i64,
    pub last_by: String,
    pub messages: u32,
    pub unread: u32,
    pub sticky: bool,
    pub locked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageInfo {
    pub id: i64,
    pub parent: Option<i64>,
    pub author: String,
    pub to: Option<String>,
    /// Empty once deleted.
    #[serde(with = "serde_bytes")]
    pub body: Vec<u8>,
    /// Seconds since 1970.
    pub created_at: i64,
    pub edited_at: Option<i64>,
    pub deleted: bool,
    /// Posted since the caller last read the topic.
    pub new: bool,
    /// The caller may still edit it (their own, inside the board's time).
    pub editable: bool,
    /// The caller may delete it.
    pub deletable: bool,
}

/// What the caller may do where they are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Rights {
    pub write: bool,
    pub add_topic: bool,
    pub moderate: bool,
}

/// The server's answers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ForumNews {
    Conferences(Vec<ConferenceInfo>),
    Topics {
        conference: ConferenceInfo,
        topics: Vec<TopicInfo>,
        rights: Rights,
    },
    Topic {
        topic: TopicInfo,
        messages: Vec<MessageInfo>,
        rights: Rights,
        /// Board pictures the messages show, by name.
        #[serde(default)]
        pictures: Vec<(String, retrobbs_screen::AssetHash)>,
        /// The message to show first (opened from Search).
        #[serde(default)]
        at: Option<i64>,
    },
    /// Something asked for could not be done; said in plain words.
    Refused(String),
    /// Nothing unread is left in the conference.
    AllRead,
    /// A message was posted, edited or deleted; `topic` is shown afresh
    /// after it (`None` when the topic went with it).
    Posted {
        topic: Option<i64>,
        message: Option<i64>,
    },
}
