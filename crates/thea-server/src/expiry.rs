//! Accounts past their end date (accounts.md §5): what the board's
//! `board.expired` setting says happens, at sign-in and in the nightly job.

use crate::activity::{self, Entry, Kind};
use crate::facts;
use thea_store::{Apply, Store, User};
use tracing::{info, warn};

/// The setting: a template's name, or `"refuse"`; not set means nothing.
pub const EXPIRED: &str = "board.expired";

/// What an account's end date did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expiry {
    /// Not past its end, or the board does nothing at the end.
    Carries,
    /// Sign-ins are refused (written to the log only when `at_sign_in`).
    Refused,
    /// Moved to this template; it no longer expires.
    Moved(String),
}

/// Applies the board's rule to `user` at `now`.
pub async fn expire(store: &Store, user: &User, now: i64, at_sign_in: bool) -> Expiry {
    if user.expires_at.is_none_or(|e| e > now) {
        return Expiry::Carries;
    }
    let what = facts::json_string(store.setting(EXPIRED).await.ok().flatten().as_deref());
    match what.as_deref() {
        None => Expiry::Carries,
        Some("refuse") => {
            if at_sign_in {
                info!(user = %user.username, "sign-in refused: the account expired");
                let text = format!("{} was refused at sign-in: the account expired", user.username);
                activity::log(store, Entry::new(Kind::Expired, Some(user.id), text)).await;
            }
            Expiry::Refused
        }
        Some(name) => {
            let Ok(Some(t)) = store.template(name).await else {
                warn!(
                    template = name,
                    "the expired template does not exist: the account carries on"
                );
                return Expiry::Carries;
            };
            if let Err(e) = store.apply_template(user.id, t.id, Apply::Absolute).await {
                warn!("applying the expired template: {e}");
                return Expiry::Carries;
            }
            if let Err(e) = store.set_expires(user.id, None).await {
                warn!("clearing the end date: {e}");
            }
            info!(user = %user.username, template = %t.name, "account expired");
            let text = format!("{} expired, now on {}", user.username, t.name);
            activity::log(store, Entry::new(Kind::Expired, Some(user.id), text)).await;
            Expiry::Moved(t.name)
        }
    }
}
