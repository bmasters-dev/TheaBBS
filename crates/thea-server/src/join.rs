//! How people join the board (docs/accounts.md §1, D-17): the join mode,
//! guests and reserved handles, all board settings in the database so the
//! admin can change them while the server runs.

use std::fmt;
use thea_store::{Store, username};

/// Setting: `"open"`, `"approval"`, `"invite"` or `"closed"` (JSON string).
pub const JOIN_MODE: &str = "board.join_mode";
/// Setting: whether members may sign in as a guest (JSON `true`/`false`).
pub const GUESTS: &str = "board.guests";
/// Setting: what members see of things they may not use yet: grayed out
/// (false, the default) or nothing at all (true). JSON boolean.
pub const HIDE_LOCKED: &str = "board.hide_locked";
/// Setting: handles nobody may join with (JSON list of strings).
pub const RESERVED_USERNAMES: &str = "board.reserved_usernames";
/// Setting: the walled garden (D-84), JSON `true`/`false`. While on, only
/// the admin makes accounts and the board never connects out.
pub const WALLED_GARDEN: &str = "board.walled_garden";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinMode {
    /// The account works at once, with the new-user template.
    Open,
    /// The account works with the restricted template until an admin
    /// approves it.
    Approval,
    /// Joining needs an invitation code.
    Invite,
    /// Only the admin makes accounts.
    Closed,
}

impl JoinMode {
    /// D-17: admin approval unless the board says otherwise.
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

    /// What it means, for the admin.
    pub fn explain(self) -> &'static str {
        match self {
            JoinMode::Open => "anyone may join, and the account works at once",
            JoinMode::Approval => "anyone may join; new accounts are restricted until you approve them",
            JoinMode::Invite => "joining needs an invitation code",
            JoinMode::Closed => "nobody may join; you make accounts with thea-admin",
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

/// Whether the walled garden is on (D-84). Off unless set.
pub async fn walled_garden(store: &Store) -> bool {
    matches!(
        setting(store, WALLED_GARDEN).await,
        Some(serde_json::Value::Bool(true))
    )
}

/// Whether the board whose settings file is `config` is a walled garden,
/// for programs that don't otherwise open its database (the screen
/// builder's **Check for updates**, D-114). A board that can't be read
/// counts as one: nothing connects out on a guess.
pub fn walled_garden_at(config: &std::path::Path) -> bool {
    let Ok(c) = crate::config::Config::load(config) else {
        return true;
    };
    let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else {
        return true;
    };
    rt.block_on(async {
        match Store::open(&c.path(&c.paths.database)).await {
            Ok(store) => {
                let on = walled_garden(&store).await;
                store.close().await;
                on
            }
            Err(_) => true,
        }
    })
}

pub async fn set_walled_garden(store: &Store, on: bool) -> Result<(), thea_store::StoreError> {
    store
        .set_setting(WALLED_GARDEN, if on { "true" } else { "false" })
        .await
}

/// How joining works right now: the join mode, or `Closed` while the
/// walled garden is on (the join setting itself is kept as it was).
pub async fn joining_now(store: &Store) -> JoinMode {
    if walled_garden(store).await {
        JoinMode::Closed
    } else {
        join_mode(store).await
    }
}

/// Whether guests may come in right now: the guests setting, and never
/// while the walled garden is on.
pub async fn guests_now(store: &Store) -> bool {
    !walled_garden(store).await && guests(store).await
}

/// What the walled garden means, for the admin.
pub fn walled_garden_line(on: bool) -> &'static str {
    if on {
        "Walled garden: on. Only you make accounts (no joining, invitations or guests), \
         and the board never connects out to anything, updates included."
    } else {
        "Walled garden: off. Joining and guests follow their own settings."
    }
}

/// The reserved handles: the setting, or the built-in list.
pub async fn reserved(store: &Store) -> Vec<String> {
    match setting(store, RESERVED_USERNAMES).await {
        Some(serde_json::Value::Array(items)) => items
            .into_iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect(),
        _ => username::RESERVED.iter().map(|s| s.to_string()).collect(),
    }
}

pub async fn set_reserved(store: &Store, list: &[String]) -> Result<(), thea_store::StoreError> {
    // Something that could never be a handle reserves nothing (A19).
    for h in list {
        if let Err(why) = thea_store::username::check(h) {
            return Err(thea_store::StoreError::Refused(format!(
                "{h:?} could never be a username: {why}"
            )));
        }
    }
    let json = serde_json::to_string(list).unwrap_or_else(|_| "[]".into());
    store.set_setting(RESERVED_USERNAMES, &json).await
}

pub async fn set_join_mode(store: &Store, mode: JoinMode) -> Result<(), thea_store::StoreError> {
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

pub async fn set_hide_locked(store: &Store, hide: bool) -> Result<(), thea_store::StoreError> {
    store
        .set_setting(HIDE_LOCKED, if hide { "true" } else { "false" })
        .await?;
    // Open screens test `bbs.hide_locked`: draw them again (#73).
    store.bump_accounts_version().await
}

pub async fn set_guests(store: &Store, on: bool) -> Result<(), thea_store::StoreError> {
    store.set_setting(GUESTS, if on { "true" } else { "false" }).await
}

/// A waiting member approved: the template they are now on, and the
/// starting balance it gave them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approved {
    pub template: String,
    pub credits: i64,
}

/// Approves a member waiting for it (accounts.md §1): the board's
/// new-user template, out of the waiting room, and its starting balance.
/// `None` if they were approved already. The member writes the activity
/// entry, saying which tool did it.
pub async fn approve(store: &Store, user: &thea_store::User) -> Result<Option<Approved>, String> {
    if user.approved {
        return Ok(None);
    }
    let words = |e: thea_store::StoreError| e.to_string();
    // Sent back to the waiting room after being approved: they keep the
    // template and flags they had (C9). Only a first approval moves them
    // off the restricted template.
    if let Some(kept) = user
        .template
        .as_deref()
        .filter(|t| *t != crate::starter::RESTRICTED)
    {
        store.set_awaiting_approval(user.id, false).await.map_err(words)?;
        let credits = store.give_start_balance(user.id).await.map_err(words)?;
        return Ok(Some(Approved {
            template: kept.to_string(),
            credits,
        }));
    }
    let name = crate::facts::json_string(
        store
            .setting(crate::session::NEW_MEMBER_TEMPLATE)
            .await
            .map_err(words)?
            .as_deref(),
    )
    .unwrap_or_else(|| crate::session::DEFAULT_NEW_MEMBER_TEMPLATE.into());
    let t = store
        .template(&name)
        .await
        .map_err(words)?
        .ok_or_else(|| format!("the new member template {name:?} does not exist"))?;
    store
        .apply_template(user.id, t.id, thea_store::Apply::Absolute)
        .await
        .map_err(words)?;
    store.set_awaiting_approval(user.id, false).await.map_err(words)?;
    let credits = store.give_start_balance(user.id).await.map_err(words)?;
    Ok(Some(Approved {
        template: t.name,
        credits,
    }))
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
