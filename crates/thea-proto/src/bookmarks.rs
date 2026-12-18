//! Bookmarks (D-118, protocol 1.4): asked with `ToServer::Bookmarks` (on
//! channel 0, or a window's channel for `Here`); the board answers with the member's whole list,
//! `ToTerminal::Bookmarks`, at sign-in and after every change. Members
//! only: guests have none.

use serde::{Deserialize, Serialize};

/// Somewhere a bookmark opens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Place {
    /// A board screen, by name, in the main window.
    Screen(String),
    /// A forum's topics, by forum id.
    Forum(i64),
    /// A topic, by id.
    Topic(i64),
    /// One forum message, by id: its topic, at the message.
    Message(i64),
    /// A file library, by id.
    Library(i64),
    /// A file's details in its library, by id.
    File(i64),
    /// A document, by name.
    Document(String),
    /// A chat room, by short name.
    Chat(String),
}

impl Place {
    /// What kind of place it is, in a word.
    pub fn kind(&self) -> &'static str {
        match self {
            Place::Screen(_) => "screen",
            Place::Forum(_) => "forum",
            Place::Topic(_) => "topic",
            Place::Message(_) => "message",
            Place::Library(_) => "library",
            Place::File(_) => "file",
            Place::Document(_) => "document",
            Place::Chat(_) => "chat",
        }
    }

    /// Its name or id, as text.
    pub fn target(&self) -> String {
        match self {
            Place::Screen(s) | Place::Document(s) | Place::Chat(s) => s.clone(),
            Place::Forum(n) | Place::Topic(n) | Place::Message(n) | Place::Library(n) | Place::File(n) => {
                n.to_string()
            }
        }
    }

    /// Made again from [`Place::kind`] and [`Place::target`].
    pub fn from_parts(kind: &str, target: &str) -> Option<Place> {
        let n = || target.parse::<i64>().ok();
        Some(match kind {
            "screen" => Place::Screen(target.to_string()),
            "forum" => Place::Forum(n()?),
            "topic" => Place::Topic(n()?),
            "message" => Place::Message(n()?),
            "library" => Place::Library(n()?),
            "file" => Place::File(n()?),
            "document" => Place::Document(target.to_string()),
            "chat" => Place::Chat(target.to_string()),
            _ => return None,
        })
    }
}

/// One bookmark.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bookmark {
    pub id: i64,
    pub place: Place,
    pub label: String,
}

/// A category and its bookmarks, in order. `id` is `None` for Unsorted,
/// which the board always sends first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Category {
    pub id: Option<i64>,
    pub name: String,
    pub bookmarks: Vec<Bookmark>,
}

/// What the terminal asks of the member's bookmarks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BookmarkAsk {
    /// Bookmarks a place, named by the board, at the end of `category`
    /// (Unsorted with `None`).
    Add {
        place: Place,
        #[serde(default)]
        category: Option<i64>,
    },
    /// Bookmarks what the window it is sent on shows: the screen (channel
    /// 1), a document or a chat room. The board knows which.
    Here,
    /// Opens a bookmark where it was.
    Open(i64),
    Rename {
        id: i64,
        label: String,
    },
    Remove(i64),
    /// Moves a bookmark into `category`, to be the `index`th there.
    Move {
        id: i64,
        category: Option<i64>,
        index: u32,
    },
    NewCategory(String),
    RenameCategory {
        id: i64,
        name: String,
    },
    /// Removes a category; its bookmarks go to Unsorted.
    RemoveCategory(i64),
    MoveCategory {
        id: i64,
        index: u32,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_go_to_text_and_back() {
        for p in [
            Place::Screen("main".into()),
            Place::Forum(3),
            Place::Topic(4),
            Place::Message(5),
            Place::Library(6),
            Place::File(7),
            Place::Document("rules".into()),
            Place::Chat("lobby".into()),
        ] {
            assert_eq!(Place::from_parts(p.kind(), &p.target()), Some(p));
        }
        assert_eq!(Place::from_parts("topic", "x"), None);
        assert_eq!(Place::from_parts("letter", "1"), None);
    }
}
