//! Failed sign-in limits (accounts.md §2, protocol.md §11; #128).
//!
//! A username has a budget of wrong tries *from each address*: past it,
//! that username is refused from that address until the window has moved
//! on. A stranger elsewhere can't shut the real member out by trying their
//! name, as an account-wide lock let them. Each address also has a larger
//! budget over every username it tries, against guessing many names.
//!
//! The tries are kept in the database, so the running board, `thea-admin
//! user show` and `user unlock` see the same locks, and a restart doesn't
//! lift them.

use crate::{Store, StoreError};
use sqlx::Row;

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Wrong tries allowed for one username from one address in the window.
    pub per_name: i64,
    /// Wrong tries allowed from one address, over every username.
    pub per_address: i64,
    /// The window, in seconds.
    pub window: i64,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            per_name: 5,
            per_address: 20,
            window: 15 * 60,
        }
    }
}

/// Seconds until a sign-in may be tried again, if it may not now.
pub type Wait = Option<u64>;

/// A username locked from one address: the address and the seconds left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lock {
    pub address: String,
    pub seconds: u64,
}

/// Past `budget` tries whose oldest was at `first`: the wait, if any.
fn wait(count: i64, first: Option<i64>, budget: i64, window: i64, now: i64) -> Wait {
    if count < budget {
        return None;
    }
    first.map(|f| (f + window - now).max(1) as u64)
}

impl Store {
    /// Whether `account` (a username key) may be tried from `address` now.
    pub async fn sign_in_wait(
        &self,
        address: &str,
        account: &str,
        now: i64,
        limits: Limits,
    ) -> Result<Wait, StoreError> {
        let since = now - limits.window;
        let row = sqlx::query(
            "SELECT count(*) AS n, min(at) AS first FROM sign_in_failures \
             WHERE address = ? AND account = ? AND at > ?",
        )
        .bind(address)
        .bind(account)
        .bind(since)
        .fetch_one(&self.pool)
        .await?;
        let name = wait(
            row.get("n"),
            row.get("first"),
            limits.per_name,
            limits.window,
            now,
        );
        let row = sqlx::query(
            "SELECT count(*) AS n, min(at) AS first FROM sign_in_failures WHERE address = ? AND at > ?",
        )
        .bind(address)
        .bind(since)
        .fetch_one(&self.pool)
        .await?;
        let all = wait(
            row.get("n"),
            row.get("first"),
            limits.per_address,
            limits.window,
            now,
        );
        Ok(name.max(all))
    }

    /// Notes a wrong password or code; forgets tries older than the window.
    pub async fn sign_in_failed(
        &self,
        address: &str,
        account: &str,
        now: i64,
        limits: Limits,
    ) -> Result<(), StoreError> {
        sqlx::query("DELETE FROM sign_in_failures WHERE at <= ?")
            .bind(now - limits.window)
            .execute(&self.pool)
            .await?;
        sqlx::query("INSERT INTO sign_in_failures (address, account, at) VALUES (?, ?, ?)")
            .bind(address)
            .bind(account)
            .bind(now)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// A right password or code clears that username's tries from that
    /// address (the address keeps its others).
    pub async fn sign_in_succeeded(&self, address: &str, account: &str) -> Result<(), StoreError> {
        sqlx::query("DELETE FROM sign_in_failures WHERE address = ? AND account = ?")
            .bind(address)
            .bind(account)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Where `account` is locked out now, and for how long.
    pub async fn sign_in_locks(
        &self,
        account: &str,
        now: i64,
        limits: Limits,
    ) -> Result<Vec<Lock>, StoreError> {
        let rows = sqlx::query(
            "SELECT address, count(*) AS n, min(at) AS first FROM sign_in_failures \
             WHERE account = ? AND at > ? GROUP BY address ORDER BY address",
        )
        .bind(account)
        .bind(now - limits.window)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .filter_map(|r| {
                let seconds = wait(r.get("n"), r.get("first"), limits.per_name, limits.window, now)?;
                Some(Lock {
                    address: r.get("address"),
                    seconds,
                })
            })
            .collect())
    }

    /// Lifts every lock on `account` (`thea-admin user unlock`): forgets
    /// its wrong tries from every address. How many were forgotten.
    pub async fn sign_in_unlock(&self, account: &str) -> Result<u64, StoreError> {
        let r = sqlx::query("DELETE FROM sign_in_failures WHERE account = ?")
            .bind(account)
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().expect("dir");
        let store = Store::open(&dir.path().join("t.db")).await.expect("store");
        (dir, store)
    }

    const L: Limits = Limits {
        per_name: 2,
        per_address: 3,
        window: 100,
    };

    #[tokio::test]
    async fn a_name_is_locked_only_from_the_address_that_tried_it() {
        let (_d, s) = store().await;
        assert_eq!(s.sign_in_wait("1.2.3.4", "ann", 0, L).await.expect("w"), None);
        s.sign_in_failed("1.2.3.4", "ann", 0, L).await.expect("f");
        s.sign_in_failed("1.2.3.4", "ann", 10, L).await.expect("f");
        // Locked from there, until the first try ages out…
        assert_eq!(
            s.sign_in_wait("1.2.3.4", "ann", 20, L).await.expect("w"),
            Some(80)
        );
        assert_eq!(s.sign_in_wait("1.2.3.4", "ann", 100, L).await.expect("w"), None);
        // …but the real Ann, elsewhere, gets in (#128).
        assert_eq!(s.sign_in_wait("5.6.7.8", "ann", 20, L).await.expect("w"), None);
        let locks = s.sign_in_locks("ann", 20, L).await.expect("locks");
        assert_eq!(
            locks,
            vec![Lock {
                address: "1.2.3.4".into(),
                seconds: 80
            }]
        );
        assert_eq!(s.sign_in_unlock("ann").await.expect("unlock"), 2);
        assert_eq!(s.sign_in_wait("1.2.3.4", "ann", 20, L).await.expect("w"), None);
    }

    #[tokio::test]
    async fn an_address_guessing_many_names_is_stopped() {
        let (_d, s) = store().await;
        for (i, name) in ["ann", "bob", "cy"].iter().enumerate() {
            s.sign_in_failed("1.2.3.4", name, i as i64, L).await.expect("f");
        }
        assert_eq!(s.sign_in_wait("1.2.3.4", "dee", 5, L).await.expect("w"), Some(95));
        // A right password clears that name's tries from there, not the rest.
        s.sign_in_succeeded("1.2.3.4", "ann").await.expect("ok");
        assert_eq!(s.sign_in_wait("1.2.3.4", "dee", 5, L).await.expect("w"), None);
        // Old tries are forgotten as new ones come.
        s.sign_in_failed("9.9.9.9", "eve", 500, L).await.expect("f");
        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM sign_in_failures")
            .fetch_one(&s.pool)
            .await
            .expect("count");
        assert_eq!(left, 1);
    }
}
