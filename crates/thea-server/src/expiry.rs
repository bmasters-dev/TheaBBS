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

/// Whether `user` is the board's only admin.
async fn only_admin(store: &Store, user: i64) -> bool {
    store.admins().await.is_ok_and(|a| a.len() == 1 && a[0].0 == user)
}

/// What to tell the admin who gives the board's only admin a last day: the
/// board lets them in after it all the same, but nobody else can stand in.
pub async fn last_day_note(store: &Store, user: i64, at: Option<i64>) -> Option<String> {
    (at.is_some() && only_admin(store, user).await).then(|| {
        "They are the board's only admin: after that day the board still lets them in (whatever `expired` says) and notes it in the activity log. Make someone else an admin too, or keep no last day."
            .to_string()
    })
}

/// Applies the board's rule to `user` at `now`.
pub async fn expire(store: &Store, user: &User, now: i64, at_sign_in: bool) -> Expiry {
    if user.expires_at.is_none_or(|e| e > now) {
        return Expiry::Carries;
    }
    let what = facts::json_string(store.setting(EXPIRED).await.ok().flatten().as_deref());
    match what.as_deref() {
        None => Expiry::Carries,
        Some("refuse") if only_admin(store, user.id).await => {
            // Refusing them would lock everyone out of the board's admin
            // (the guide test's A6): let them in, and say why.
            if at_sign_in {
                warn!(user = %user.username, "the only admin's account expired: let in all the same");
                let text = format!(
                    "{}'s account is past its last day, but they are the board's only admin, so they were let in (user expires {} never)",
                    user.username, user.username
                );
                activity::log(store, Entry::new(Kind::Expired, Some(user.id), text)).await;
            }
            Expiry::Carries
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_only_admin_is_never_refused_at_the_door() {
        let d = tempfile::tempdir().expect("dir");
        let store = Store::open(&d.path().join("board.db")).await.expect("open");
        let sam = store
            .create_user("Sam", "a good password", true)
            .await
            .expect("sam");
        let ann = store
            .create_user("Ann", "a good password", false)
            .await
            .expect("ann");
        let past = thea_store::now() - 60;
        for id in [sam.id, ann.id] {
            store.set_expires(id, Some(past)).await.expect("expires");
        }
        store.set_setting(EXPIRED, "\"refuse\"").await.expect("setting");
        let user = |id| {
            let store = &store;
            async move { store.user(id).await.expect("db").expect("user") }
        };
        let now = thea_store::now();
        assert_eq!(
            expire(&store, &user(ann.id).await, now, true).await,
            Expiry::Refused
        );
        assert_eq!(
            expire(&store, &user(sam.id).await, now, true).await,
            Expiry::Carries
        );
        assert!(last_day_note(&store, sam.id, Some(past)).await.is_some());
        assert!(last_day_note(&store, sam.id, None).await.is_none());
        assert!(last_day_note(&store, ann.id, Some(past)).await.is_none());
        // With a second admin, the rule holds for both.
        store.add_flag(ann.id, "admin").await.expect("flag");
        assert_eq!(
            expire(&store, &user(sam.id).await, now, true).await,
            Expiry::Refused
        );
    }
}
