//! How people join the board (docs/accounts.md §1, D-17): the join mode,
//! guests and reserved handles, all board settings in the database so the
//! sysop can change them while the server runs.

use retrobbs_store::{Store, handle};
use std::fmt;

/// Setting: `"open"`, `"approval"`, `"invite"` or `"closed"` (JSON string).
pub const JOIN_MODE: &str = "board.join_mode";
/// Setting: whether callers may log in as a guest (JSON `true`/`false`).
pub const GUESTS: &str = "board.guests";
/// Setting: what callers see of things they may not use yet: grayed out
/// (false, the default) or nothing at all (true). JSON boolean.
pub const HIDE_LOCKED: &str = "board.hide_locked";
/// Setting: handles nobody may join with (JSON list of strings).
pub const RESERVED_HANDLES: &str = "board.reserved_handles";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinMode {
    /// The account works at once, with the new-user template.
    Open,
    /// The account works with the restricted template until a sysop
    /// approves it.
    Approval,
    /// Joining needs an invitation code.
    Invite,
    /// Only the sysop makes accounts.
    Closed,
}

impl JoinMode {
    /// D-17: sysop approval unless the board says otherwise.
    pub const DEFAULT: JoinMode = JoinMode::Approval;
    pub const ALL: [JoinMode; 4] = [
        JoinMode::Open,
        JoinMode::Approval,
        JoinMode::Invite,
        JoinMode::Closed,
    ];

    pub fn word(self) -> &'static str {
        match self {
            JoinMode::Open => "open",
            JoinMode::Approval => "approval",
            JoinMode::Invite => "invite",
            JoinMode::Closed => "closed",
        }
    }

    pub fn parse(s: &str) -> Option<JoinMode> {
        JoinMode::ALL.into_iter().find(|m| m.word() == s.trim())
    }

    /// What it means, for the sysop.
    pub fn explain(self) -> &'static str {
        match self {
            JoinMode::Open => "anyone may join, and the account works at once",
            JoinMode::Approval => "anyone may join; new accounts are restricted until you approve them",
            JoinMode::Invite => "joining needs an invitation code",
            JoinMode::Closed => "nobody may join; you make accounts with retrobbs-admin",
        }
    }
}

impl fmt::Display for JoinMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.word())
    }
}

async fn setting(store: &Store, key: &str) -> Option<serde_json::Value> {
    let raw = store.setting(key).await.ok().flatten()?;
    serde_json::from_str(&raw).ok()
}

pub async fn join_mode(store: &Store) -> JoinMode {
    match setting(store, JOIN_MODE).await {
        Some(serde_json::Value::String(s)) => JoinMode::parse(&s).unwrap_or(JoinMode::DEFAULT),
        _ => JoinMode::DEFAULT,
    }
}

pub async fn guests(store: &Store) -> bool {
    matches!(setting(store, GUESTS).await, Some(serde_json::Value::Bool(true)))
}

/// The reserved handles: the setting, or the built-in list.
pub async fn reserved(store: &Store) -> Vec<String> {
    match setting(store, RESERVED_HANDLES).await {
        Some(serde_json::Value::Array(items)) => items
            .into_iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect(),
        _ => handle::RESERVED.iter().map(|s| s.to_string()).collect(),
    }
}

pub async fn set_reserved(store: &Store, list: &[String]) -> Result<(), retrobbs_store::StoreError> {
    let json = serde_json::to_string(list).unwrap_or_else(|_| "[]".into());
    store.set_setting(RESERVED_HANDLES, &json).await
}

pub async fn set_join_mode(store: &Store, mode: JoinMode) -> Result<(), retrobbs_store::StoreError> {
    store
        .set_setting(JOIN_MODE, &format!("\"{}\"", mode.word()))
        .await
}

pub async fn hide_locked(store: &Store) -> bool {
    matches!(
        setting(store, HIDE_LOCKED).await,
        Some(serde_json::Value::Bool(true))
    )
}

pub async fn set_hide_locked(store: &Store, hide: bool) -> Result<(), retrobbs_store::StoreError> {
    store
        .set_setting(HIDE_LOCKED, if hide { "true" } else { "false" })
        .await
}

pub async fn set_guests(store: &Store, on: bool) -> Result<(), retrobbs_store::StoreError> {
    store.set_setting(GUESTS, if on { "true" } else { "false" }).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words() {
        for m in JoinMode::ALL {
            assert_eq!(JoinMode::parse(m.word()), Some(m));
        }
        assert_eq!(JoinMode::parse("sideways"), None);
        assert_eq!(JoinMode::DEFAULT, JoinMode::Approval);
    }
}
