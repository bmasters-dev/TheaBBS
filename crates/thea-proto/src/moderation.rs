//! Reports (community moderation): a member reports something to the
//! admin; enough reports hide it until the admin looks at it.

use serde::{Deserialize, Serialize};

/// The longest reason a member may give.
pub const MAX_REASON: usize = 200;

/// Something a member may report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reportable {
    /// A member's profile, by handle: their picture and what they wrote.
    Profile(String),
}

/// Something reported, as the admin sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportedLine {
    pub what: Reportable,
    /// Hidden from members until the admin says it is fine.
    pub hidden: bool,
    /// (reporter, reason, Unix seconds), oldest first.
    pub reports: Vec<(String, String, i64)>,
    /// For a profile: its small picture, if any.
    #[serde(default, with = "serde_bytes")]
    pub picture: Option<Vec<u8>>,
    /// For a profile: where they are, their line and their fields, one
    /// per line.
    pub words: String,
}
