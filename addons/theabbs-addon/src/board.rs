//! What an add-on asks of the board. Each module is one capability
//! (`docs/addons.md` §4): `log`, `clock` and `storage` every add-on has;
//! the others it asks for in `addon.toml` (`capabilities = ["ui", ...]`),
//! and the board refuses to load it if it calls one it did not ask for.
//!
//! Built for the board (WebAssembly), these reach the board; built for
//! the computer, in `cargo test`, they reach the pretend board
//! ([`crate::pretend`]).

#[cfg(target_arch = "wasm32")]
use crate::glue as sys;
#[cfg(not(target_arch = "wasm32"))]
use crate::pretend::sys;

/// The server's log, and the board's activity log. Always there.
pub mod log {
    use super::sys;

    /// A line in the server's log.
    pub fn info(text: &str) {
        sys::log_info(text);
    }

    /// A warning in the server's log.
    pub fn warn(text: &str) {
        sys::log_warn(text);
    }

    /// A line in the board's activity log, which the admin reads.
    pub fn activity(text: &str) {
        sys::log_activity(text);
    }
}

/// The time. Always there.
pub mod clock {
    use super::sys;

    /// Seconds since 1970, UTC.
    pub fn now() -> i64 {
        sys::clock_now()
    }

    /// The board's time zone, an IANA name such as "America/Denver".
    pub fn zone() -> String {
        sys::clock_zone()
    }
}

/// The add-on's own notes: any value `serde` can write, under a key, for
/// the board or for each member. Always there. A key is at most 200
/// bytes, a value (as JSON) at most 64 KB, and all of an add-on's notes
/// together at most 16 MB.
pub mod storage {
    use super::sys;
    use serde::Serialize;
    use serde::de::DeserializeOwned;

    /// The value kept under `key`, if there is one and it reads as a `T`.
    pub fn get<T: DeserializeOwned>(key: &str) -> Option<T> {
        serde_json::from_str(&sys::storage_get(None, key)?).ok()
    }

    /// Keeps `value` under `key`; says why not.
    pub fn set<T: Serialize + ?Sized>(key: &str, value: &T) -> Result<(), String> {
        let text = serde_json::to_string(value).map_err(|e| e.to_string())?;
        sys::storage_set(None, key, &text)
    }

    pub fn delete(key: &str) {
        sys::storage_delete(None, key);
    }

    /// The board's keys starting with `prefix`, in order.
    pub fn keys(prefix: &str) -> Vec<String> {
        sys::storage_keys(prefix)
    }

    /// A member's value under `key`.
    pub fn get_member<T: DeserializeOwned>(member: i64, key: &str) -> Option<T> {
        serde_json::from_str(&sys::storage_get(Some(member), key)?).ok()
    }

    pub fn set_member<T: Serialize + ?Sized>(member: i64, key: &str, value: &T) -> Result<(), String> {
        let text = serde_json::to_string(value).map_err(|e| e.to_string())?;
        sys::storage_set(Some(member), key, &text)
    }

    pub fn delete_member(member: i64, key: &str) {
        sys::storage_delete(Some(member), key);
    }

    /// The text kept under `key` as it is, not read as JSON: for notes an
    /// add-on kept before it used this crate.
    pub fn get_text(key: &str) -> Option<String> {
        sys::storage_get(None, key)
    }

    /// Keeps `text` as it is.
    pub fn set_text(key: &str, text: &str) -> Result<(), String> {
        sys::storage_set(None, key, text)
    }
}

/// Drawing in the add-on's windows. `ui`.
pub mod ui {
    use super::sys;
    use crate::Session;

    /// Shows `screen` in the visitor's window: a
    /// [`Screen`](crate::screen::Screen), or the screen format's text.
    /// The board checks it first and says why it refused one; log that,
    /// or it goes unseen.
    pub fn show(session: Session, screen: &(impl std::fmt::Display + ?Sized)) -> Result<(), String> {
        sys::ui_show(session, &screen.to_string())
    }

    /// Plays one of the add-on's sounds for the visitor:
    /// `play_sound(session, "sound/deal.ogg")`.
    pub fn play_sound(session: Session, name: &str) -> Result<(), String> {
        sys::ui_play_sound(session, name)
    }

    /// Closes the visitor's window.
    pub fn close(session: Session) {
        sys::ui_close(session);
    }
}

/// Looking members up. `users.read`.
pub mod members {
    use super::sys;
    use crate::Member;

    pub fn by_id(id: i64) -> Option<Member> {
        sys::member_by_id(id)
    }

    /// The member with this username, any case.
    pub fn by_username(username: &str) -> Option<Member> {
        sys::member_by_username(username)
    }
}

/// Members' flags, among those `addon.toml` names (`flags = [...]`).
/// `users.flags`.
pub mod flags {
    use super::sys;

    pub fn has(member: i64, flag: &str) -> bool {
        sys::flag_has(member, flag)
    }

    pub fn set(member: i64, flag: &str) -> Result<(), String> {
        sys::flag_set(member, flag, true)
    }

    pub fn clear(member: i64, flag: &str) -> Result<(), String> {
        sys::flag_set(member, flag, false)
    }
}

/// Members' credits. `users.credits`.
pub mod credits {
    use super::sys;

    pub fn balance(member: i64) -> i64 {
        sys::credits_balance(member)
    }

    /// Gives `amount` (takes it, below zero) with a reason the member and
    /// the admin see. Says the new balance, or why not.
    pub fn give(member: i64, amount: i64, reason: &str) -> Result<i64, String> {
        sys::credits_give(member, amount, reason)
    }
}

/// Mail from the add-on. `mail.send`.
pub mod mail {
    use super::sys;

    /// Board mail to a member, signed with the add-on's title.
    pub fn send(member: i64, subject: &str, body: &str) -> Result<(), String> {
        sys::mail_send(member, subject, body)
    }
}

/// Notices that pop up. `notify`.
pub mod notify {
    use super::sys;
    use crate::Session;

    /// To one visitor.
    pub fn visitor(session: Session, text: &str) {
        sys::notify_visitor(session, text);
    }

    /// To a member, if they are on.
    pub fn member(member: i64, text: &str) {
        sys::notify_member(member, text);
    }

    /// To everyone on.
    pub fn everyone(text: &str) {
        sys::notify_everyone(text);
    }
}

/// Sending visitors to the board's screens. `screens.navigate`.
pub mod screens {
    use super::sys;
    use crate::Session;

    pub fn goto(session: Session, screen: &str) -> Result<(), String> {
        sys::screens_goto(session, screen)
    }
}
