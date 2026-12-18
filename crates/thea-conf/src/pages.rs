//! The app's pages, and which one holds each `thea-admin` command: D-64
//! says everything the admin tool does has a place here.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Board,
    Members,
    Templates,
    Areas,
    Messages,
    Documents,
    Statistics,
    Activity,
    Scheduler,
    Backups,
    Addons,
}

impl Page {
    pub const ALL: [Page; 11] = [
        Page::Board,
        Page::Members,
        Page::Templates,
        Page::Areas,
        Page::Messages,
        Page::Documents,
        Page::Statistics,
        Page::Activity,
        Page::Scheduler,
        Page::Backups,
        Page::Addons,
    ];

    /// The sidebar's name for it.
    pub fn title(self) -> &'static str {
        match self {
            Page::Board => "Board",
            Page::Members => "Members",
            Page::Templates => "Templates and flags",
            Page::Areas => "Areas",
            Page::Messages => "Messages",
            Page::Documents => "Documents and screens",
            Page::Statistics => "Statistics",
            Page::Activity => "Activity log",
            Page::Scheduler => "Scheduled jobs",
            Page::Backups => "Backups",
            Page::Addons => "Add-ons",
        }
    }

    /// The stack's name for it.
    pub fn id(self) -> &'static str {
        match self {
            Page::Board => "board",
            Page::Members => "members",
            Page::Templates => "templates",
            Page::Areas => "areas",
            Page::Messages => "messages",
            Page::Documents => "documents",
            Page::Statistics => "statistics",
            Page::Activity => "activity",
            Page::Scheduler => "scheduler",
            Page::Backups => "backups",
            Page::Addons => "addons",
        }
    }

    /// What it holds, in a line.
    pub fn about(self) -> &'static str {
        match self {
            Page::Board => {
                "The board's name, joining, guests, access, time zone, chat hours, the walled garden and settings."
            }
            Page::Members => "Members: find, approve, passwords, templates, credits and end dates.",
            Page::Templates => "Templates, flags, permissions and the admin powers.",
            Page::Areas => "Forums, file libraries (scans, prices, pending uploads) and chat rooms.",
            Page::Messages => "Broadcasts to members, and messages left for the admin.",
            Page::Documents => "Importing documents; checking screens, as one file or a folder.",
            Page::Statistics => "Downloads, views, streams and songs by period, file and member.",
            Page::Activity => "The activity log, and which kinds of entry it keeps.",
            Page::Scheduler => "The board's nightly clean-ups: when each runs, how it went, run now.",
            Page::Backups => "Back up the board, and restore it.",
            Page::Addons => "Add-ons: install, grant what they ask, switch on, settings.",
        }
    }
}

/// The page for a `thea-admin` command, by its first words.
pub fn page_for(command: &[&str]) -> Option<Page> {
    Some(match *command.first()? {
        "init" | "access" | "expired" | "guests" | "usernames" | "invite" | "join" | "locked"
        | "camera-notes" | "chat-hours" | "time-zone" | "two-step" | "walled-garden" => Page::Board,
        "user" | "credits" | "profile-field" | "report" | "bookmarks" => Page::Members,
        "template" | "flag" | "permission" => Page::Templates,
        "forum" | "library" | "file" | "room" => Page::Areas,
        "broadcast" | "admin-messages" => Page::Messages,
        "doc" | "screen" => Page::Documents,
        "stats" => Page::Statistics,
        "activity" => Page::Activity,
        "job" => Page::Scheduler,
        "backup" | "restore" => Page::Backups,
        "addon" => Page::Addons,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every command in the admin tool's usage has a page (D-64).
    #[test]
    fn every_admin_command_has_a_page() {
        let usage = include_str!("../../thea-admin/src/main.rs");
        let mut seen = 0;
        for line in usage.lines() {
            let Some(rest) = line.strip_prefix("  thea-admin ") else {
                continue;
            };
            let rest = rest.trim_start_matches("[--config <file or board folder>] ");
            let words: Vec<&str> = rest.split_whitespace().take(2).collect();
            seen += 1;
            assert!(
                page_for(&words).is_some(),
                "no page for `thea-admin {}`",
                words.join(" ")
            );
        }
        assert!(seen > 60, "only {seen} commands found");
    }
}
