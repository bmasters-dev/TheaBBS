//! Time on the board (accounts.md §5, M6 step 6.2): the minutes a
//! member's clock ran, kept so that every period can be summed.

use crate::{Store, StoreError};

impl Store {
    /// Counts `seconds` of a member's time at `at`.
    pub async fn add_time(&self, user_id: i64, at: i64, seconds: i64) -> Result<(), StoreError> {
        sqlx::query("INSERT INTO time_used (user_id, at, seconds) VALUES (?, ?, ?)")
            .bind(user_id)
            .bind(at)
            .bind(seconds)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// A member's seconds on the board at or after `since`.
    pub async fn time_used_since(&self, user_id: i64, since: i64) -> Result<i64, StoreError> {
        let n: Option<i64> =
            sqlx::query_scalar("SELECT SUM(seconds) FROM time_used WHERE user_id = ? AND at >= ?")
                .bind(user_id)
                .bind(since)
                .fetch_one(&self.pool)
                .await?;
        Ok(n.unwrap_or(0))
    }

    /// Forgets time counted before `before` (the scheduler, 6.6, keeps
    /// what the longest period needs).
    pub async fn prune_time(&self, before: i64) -> Result<u64, StoreError> {
        let r = sqlx::query("DELETE FROM time_used WHERE at < ?")
            .bind(before)
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected())
    }
}
