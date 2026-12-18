//! What an add-on may do: one capability per imported interface
//! (`addons.md` §4, D-80).

use serde::{Deserialize, Serialize};
use std::fmt;

/// The version of the interface this board offers.
pub const WIT_VERSION: &str = "1.1.0";
/// The older versions it still loads: each 1.x only adds to the one
/// before, so an add-on built against any of them runs unchanged.
pub const WIT_OLDER: &[&str] = &["1.0.0"];

/// Whether an add-on built against `version` can load here.
pub fn known_version(version: &str) -> bool {
    version == WIT_VERSION || WIT_OLDER.contains(&version)
}
/// The interfaces' package.
pub const PACKAGE: &str = "theabbs:addon";

/// One thing an add-on may be allowed to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Capability {
    Log,
    Clock,
    Storage,
    Ui,
    UsersRead,
    UsersFlags,
    UsersCredits,
    MailSend,
    Notify,
    ScreensNavigate,
    /// Hearing what members do: an export (the `events` hook), not an
    /// import, asked for all the same so the admin sees it (B8).
    Events,
}

impl Capability {
    pub const ALL: [Capability; 11] = [
        Capability::Log,
        Capability::Clock,
        Capability::Storage,
        Capability::Ui,
        Capability::UsersRead,
        Capability::UsersFlags,
        Capability::UsersCredits,
        Capability::MailSend,
        Capability::Notify,
        Capability::ScreensNavigate,
        Capability::Events,
    ];

    /// As `addon.toml` and the admin write it: "users.credits".
    pub fn name(self) -> &'static str {
        match self {
            Capability::Log => "log",
            Capability::Clock => "clock",
            Capability::Storage => "storage",
            Capability::Ui => "ui",
            Capability::UsersRead => "users.read",
            Capability::UsersFlags => "users.flags",
            Capability::UsersCredits => "users.credits",
            Capability::MailSend => "mail.send",
            Capability::Notify => "notify",
            Capability::ScreensNavigate => "screens.navigate",
            Capability::Events => "events",
        }
    }

    pub fn parse(name: &str) -> Option<Capability> {
        Capability::ALL.into_iter().find(|c| c.name() == name.trim())
    }

    /// Its interface in the WIT package: "users-credits".
    pub fn interface(self) -> &'static str {
        match self {
            Capability::Log => "log",
            Capability::Clock => "clock",
            Capability::Storage => "storage",
            Capability::Ui => "ui",
            Capability::UsersRead => "users-read",
            Capability::UsersFlags => "users-flags",
            Capability::UsersCredits => "users-credits",
            Capability::MailSend => "mail-send",
            Capability::Notify => "notify",
            Capability::ScreensNavigate => "screens-navigate",
            Capability::Events => "events",
        }
    }

    /// Every add-on has these, without asking.
    pub fn always(self) -> bool {
        matches!(self, Capability::Log | Capability::Clock | Capability::Storage)
    }

    /// What it lets an add-on do, for the admin deciding whether to grant it.
    pub fn words(self) -> &'static str {
        match self {
            Capability::Log => "write to the server log and the activity log",
            Capability::Clock => "read the time",
            Capability::Storage => "keep its own notes, for the board and for each member",
            Capability::Ui => "draw in its own windows",
            Capability::UsersRead => "look members up by name or number",
            Capability::UsersFlags => "read, set and clear members' flags",
            Capability::UsersCredits => "read members' credits, and give or take them",
            Capability::MailSend => "send members mail",
            Capability::Notify => "show notices to one visitor, to a member who is on, or to everyone on",
            Capability::ScreensNavigate => "send members to other screens",
            Capability::Events => {
                "hear what members do: sign in and out, join, post, upload, download, get mail, \
                 chat (never what they write)"
            }
        }
    }

    /// The capability a component import names, if it is one of ours
    /// ("theabbs:addon/users-read@1.0.0").
    pub fn of_import(import: &str) -> Option<Capability> {
        let rest = import.strip_prefix(PACKAGE)?.strip_prefix('/')?;
        let (iface, version) = rest.split_once('@').unwrap_or((rest, ""));
        if !version.is_empty() && !known_version(version) {
            return None;
        }
        Capability::ALL
            .into_iter()
            .filter(|c| *c != Capability::Events)
            .find(|c| c.interface() == iface)
    }
}

impl fmt::Display for Capability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_imports() {
        for c in Capability::ALL {
            assert_eq!(Capability::parse(c.name()), Some(c));
            let import = format!("{PACKAGE}/{}@{WIT_VERSION}", c.interface());
            // `events` is the add-on's own export, never an import.
            let expected = (c != Capability::Events).then_some(c);
            assert_eq!(Capability::of_import(&import), expected);
        }
        assert_eq!(Capability::parse("users.everything"), None);
        assert_eq!(Capability::of_import("theabbs:addon/ui@2.0.0"), None);
        assert_eq!(Capability::of_import("theabbs:addon/ui@1.2.0"), None);
        assert_eq!(
            Capability::of_import("theabbs:addon/ui@1.0.0"),
            Some(Capability::Ui)
        );
        assert_eq!(Capability::of_import("wasi:cli/environment@0.2.6"), None);
        assert_eq!(Capability::of_import("theabbs:addon/types@1.0.0"), None);
    }
}
