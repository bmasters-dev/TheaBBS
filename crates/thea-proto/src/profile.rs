//! The About you window (accounts.md §2a): where the member is, a line
//! about them, and the profile fields the sysop defined.

use serde::{Deserialize, Serialize};

/// What a field holds, and so how the window asks for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FieldKind {
    /// One line.
    Text,
    /// Several lines.
    Paragraph,
    Number,
    /// YYYY-MM-DD.
    Date,
    YesNo,
    /// One of these.
    Choice(Vec<String>),
}

/// One field, with the member's value ("" for none).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldForm {
    pub key: String,
    pub label: String,
    pub kind: FieldKind,
    pub help: String,
    /// Only the sysop sees it besides the member.
    pub sysop_only: bool,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProfileAsk {
    /// Everything at once; checked as a whole, saved all or nothing.
    Save {
        location: String,
        about: String,
        values: Vec<(String, String)>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProfileNews {
    /// On opening, on resuming, and after a save.
    Form {
        location: String,
        about: String,
        fields: Vec<FieldForm>,
    },
    Saved(String),
    /// Nothing was saved; in plain words.
    Refused(String),
}
