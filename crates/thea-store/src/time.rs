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

    /// Folds the minutes counted before `before` into one row per member
    /// per day (UTC), at the day's first minute: a month of calls becomes
    /// thirty rows, and the sums every period needs, "ever" too, stay the
    /// same. Says how many rows went.
    pub async fn fold_time(&self, before: i64) -> Result<u64, StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let old: i64 = sqlx::query_scalar("SELECT count(*) FROM time_used WHERE at < ?")
            .bind(before)
            .fetch_one(&mut *tx)
            .await?;
        sqlx::query(
            "CREATE TEMP TABLE folded AS
             SELECT user_id, MIN(at) AS at, SUM(seconds) AS seconds FROM time_used
             WHERE at < ? GROUP BY user_id, at / 86400",
        )
        .bind(before)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM time_used WHERE at < ?")
            .bind(before)
            .execute(&mut *tx)
            .await?;
        let new = sqlx::query(
            "INSERT INTO time_used (user_id, at, seconds) SELECT user_id, at, seconds FROM folded",
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
        sqlx::query("DROP TABLE temp.folded").execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(u64::try_from(old).unwrap_or(0).saturating_sub(new))
    }
}
