//! The Admin menu's windows (plan-m6.md 6.4, D-64): who's online, the
//! activity log, what waits for approval, and broadcasts. The terminal
//! opens one with `ToServer::OpenAdmin`; each asks on its own channel with
//! `ToServer::Admin` and is answered there with `ToTerminal::Admin`. The
//! board says which the member may open with `ToTerminal::Powers`, and
//! checks the power again for every request.

use crate::msg::SlotKind;
use serde::{Deserialize, Serialize};

/// The longest reason for a disconnect, in characters.
pub const MAX_REASON: usize = 200;
/// The longest message or broadcast, in characters.
pub const MAX_TEXT: usize = 500;
/// The most log rows one answer holds.
pub const LOG_ROWS: usize = 300;
/// The longest a log can be asked to reach back, in days.
pub const MAX_DAYS: u32 = 366;

/// The kinds of activity-log entry, by their stored names, for the log's
/// filter (the board's own list; a test keeps the two the same).
pub const LOG_KINDS: [&str; 25] = [
    "sign_in",
    "sign_out",
    "lost_connection",
    "bad_sign_in",
    "new_member",
    "approved",
    "upload",
    "file_approved",
    "file_rejected",
    "download",
    "post",
    "reply",
    "mail_sent",
    "chat_request",
    "admin_chat_request",
    "kicked",
    "out_of_time",
    "credit",
    "setting",
    "expired",
    "job",
    "report",
    "picture",
    "addon",
    "screen",
];

/// One of the Admin menu's windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum AdminPage {
    /// Everyone on: disconnect, send a message (`admin.monitor`).
    Who,
    /// The activity log, following new rows (`admin.monitor`).
    Log,
    /// New members and uploads waiting (`admin.users`, `admin.files`).
    Waiting,
    /// A broadcast to everyone on (`admin.chat`).
    Broadcast,
}

impl AdminPage {
    pub const ALL: [AdminPage; 4] = [
        AdminPage::Who,
        AdminPage::Log,
        AdminPage::Waiting,
        AdminPage::Broadcast,
    ];

    /// The menu's and the window's name.
    pub fn title(self) -> &'static str {
        match self {
            AdminPage::Who => "Who's online (admin)",
            AdminPage::Log => "Activity log",
            AdminPage::Waiting => "Waiting for approval",
            AdminPage::Broadcast => "Broadcast",
        }
    }
}

/// What a Admin window asks for or does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AdminAsk {
    /// Ends the call on `connection`; the member sees the reason.
    Disconnect { connection: u32, reason: String },
    /// A message to the member on `connection`, shown as from the admin.
    Message { connection: u32, text: String },
    /// The log, newest last, of the last `days` days, one kind (by its
    /// stored name) and one member (by handle) if given; new rows that
    /// match follow while the window is open.
    Log {
        kind: Option<String>,
        #[serde(rename = "handle")]
        username: String,
        days: u32,
    },
    /// Approves a member waiting since they joined.
    Approve { username: String },
    /// Turns a waiting member away: their account is removed.
    TurnAway { username: String },
    /// Shows a waiting upload in a Files window, to look at or download
    /// it first (the guide test's C6).
    OpenFile { file: i64 },
    /// Approves or turns down a pending upload (the reason goes to the
    /// uploader).
    File {
        file: i64,
        approve: bool,
        reason: String,
    },
    /// To everyone on.
    Broadcast { text: String },
    /// The admin has looked: the reports go, and it is shown again.
    LooksFine(crate::moderation::Reportable),
    /// Hides it now, reports or not.
    Hide(crate::moderation::Reportable),
    /// Removes a member's picture.
    RemovePicture { username: String },
    /// Clears what a member wrote about themselves: where they are, their
    /// line and their fields.
    ClearWords { username: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AdminNews {
    /// Which window this channel is: sent first.
    Opened(AdminPage),
    Who(Vec<ConnectionLine>),
    /// Rows, oldest first. `fresh`: they replace what is shown (an answer
    /// to `Log`); otherwise they are new and follow on.
    Log {
        rows: Vec<LogRow>,
        fresh: bool,
        more: bool,
    },
    Waiting {
        members: Vec<WaitingMember>,
        files: Vec<WaitingFile>,
        /// What members reported (for `admin.users`).
        #[serde(default)]
        reports: Vec<crate::moderation::ReportedLine>,
        /// Which the member may judge: members (and reports), files.
        may: [bool; 2],
    },
    /// What was done, in plain words.
    Done(String),
    /// What could not be done, in plain words.
    Refused(String),
}

/// One member, as the admin sees them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionLine {
    #[serde(rename = "node")]
    pub connection: u32,
    #[serde(rename = "handle")]
    pub username: String,
    pub guest: bool,
    /// Where they called from (an IP address).
    pub address: String,
    /// The screen in their main window.
    pub screen: String,
    /// The kinds of window they have open.
    pub doing: Vec<SlotKind>,
    pub minutes_on: u32,
    /// Minutes left on the board today; `None`: unlimited.
    pub minutes_left: Option<u32>,
    pub busy: bool,
    /// This is the admin's own call.
    pub you: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogRow {
    pub id: i64,
    /// Unix seconds.
    pub at: i64,
    /// The stored name: `sign_in`, `upload`, …
    pub kind: String,
    /// The member and connection, or empty.
    pub who: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaitingMember {
    #[serde(rename = "handle")]
    pub username: String,
    /// What they gave when they joined; empty if nothing.
    #[serde(default)]
    pub real_name: String,
    /// When they joined, Unix seconds.
    #[serde(default)]
    pub joined: i64,
    /// Where they called from.
    #[serde(default)]
    pub address: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaitingFile {
    pub id: i64,
    pub name: String,
    /// What the uploader called it; may be empty.
    #[serde(default)]
    pub title: String,
    pub library: String,
    pub uploader: Option<String>,
    pub size: u64,
    /// Unix seconds.
    pub uploaded: i64,
}
