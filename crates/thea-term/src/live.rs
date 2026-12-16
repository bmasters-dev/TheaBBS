//! Live events in the terminal (protocol.md §9): toasts, the status-bar
//! line, pages to answer, and "do not disturb".

use std::time::{Duration, Instant};
use thea_proto::live::{ChatAnswer, Notice, NoticeKind};

/// How long a toast stays up.
const TOAST: Duration = Duration::from_secs(8);
/// At most this many toasts at once; older ones go first.
const MAX_TOASTS: usize = 4;

#[derive(Debug, Clone)]
pub struct ChatAsk {
    pub page: u64,
    pub from: String,
    pub note: String,
    pub admin: bool,
}

#[derive(Debug, Default)]
pub struct Live {
    toasts: Vec<(Notice, Instant)>,
    /// The latest notice, for the status bar.
    pub last: Option<Notice>,
    /// Pages waiting for an answer, oldest first.
    pages: Vec<ChatAsk>,
    /// "Do not disturb", as the board last said.
    pub busy: bool,
}

/// A word for the kind, shown before the text.
fn label(kind: NoticeKind) -> &'static str {
    match kind {
        NoticeKind::Broadcast => "From the admin",
        NoticeKind::ChatRequest => "Chat request",
        NoticeKind::Forum => "Forums",
        NoticeKind::Mail => "Mail",
        NoticeKind::Chat => "Chat",
        NoticeKind::Board => "Board",
    }
}

impl Live {
    pub fn notice(&mut self, n: Notice) {
        self.last = Some(n.clone());
        self.toasts.push((n, Instant::now()));
        if self.toasts.len() > MAX_TOASTS {
            self.toasts.remove(0);
        }
    }

    pub fn chat_requested(&mut self, p: ChatAsk) {
        self.pages.retain(|q| q.page != p.page);
        self.pages.push(p);
    }

    pub fn over(&mut self, page: u64) {
        self.pages.retain(|q| q.page != page);
    }

    /// The status bar's line: the latest notice.
    pub fn status_line(&self) -> Option<String> {
        self.last
            .as_ref()
            .map(|n| format!("{}: {}", label(n.kind), n.text))
    }

    /// The toasts to show now, newest last (old ones are dropped).
    pub fn toasts(&mut self) -> Vec<Notice> {
        self.toasts.retain(|(_, at)| at.elapsed() < TOAST);
        self.toasts.iter().map(|(n, _)| n.clone()).collect()
    }

    /// Takes a toast away (its place in [`Live::toasts`]).
    pub fn dismiss(&mut self, i: usize) {
        if i < self.toasts.len() {
            self.toasts.remove(i);
        }
    }

    /// The oldest page waiting for an answer.
    pub fn page(&self) -> Option<&ChatAsk> {
        self.pages.first()
    }
}

/// A word for a notice's kind, shown above its text.
pub fn kind_label(kind: NoticeKind) -> &'static str {
    label(kind)
}

/// The words of a page's window: its title and lines.
pub fn chat_request_words(p: &ChatAsk) -> (&'static str, Vec<String>) {
    let title = if p.admin {
        "Someone asks the admin to chat"
    } else {
        "A chat request"
    };
    let mut lines = vec![if p.admin {
        format!("{} would like to chat with the admin.", p.from)
    } else {
        format!("{} would like to chat with you.", p.from)
    }];
    if !p.note.is_empty() {
        lines.push(format!("\u{201c}{}\u{201d}", p.note));
    }
    (title, lines)
}

/// The answers a page can get: (button, tooltip, answer).
pub const CHAT_ANSWERS: [(&str, &str, ChatAnswer); 3] = [
    ("Accept", "", ChatAnswer::Accept),
    ("Not now", "", ChatAnswer::Refuse),
    (
        "Do not disturb",
        "Refuse this chat request and any more until you turn it off",
        ChatAnswer::DoNotDisturb,
    ),
];

/// The icon to the left of an answer's word in the chat request box
/// (D-106: a question box keeps its words, with an icon).
// window.rs's chat request box is to use it when the icon work is merged.
#[allow(dead_code)]
pub fn chat_answer_icon(answer: ChatAnswer) -> &'static str {
    match answer {
        ChatAnswer::Accept => "call-start-symbolic",
        ChatAnswer::Refuse => "window-close-symbolic",
        ChatAnswer::DoNotDisturb => "notifications-disabled-symbolic",
    }
}
