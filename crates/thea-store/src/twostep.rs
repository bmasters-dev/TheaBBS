//! Two-step sign-in's stored state (docs/accounts.md §2). The secret arrives
//! already sealed: the store never sees it in the clear.

use crate::{Store, StoreError};

impl Store {
    /// The sealed two-step secret, if the user has two-step sign-in on.
    pub async fn totp_secret(&self, user_id: i64) -> Result<Option<Vec<u8>>, StoreError> {
        Ok(sqlx::query_scalar("SELECT totp_secret FROM users WHERE id = ?")
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await?
            .flatten())
    }

    /// Turns two-step sign-in on with a sealed secret and the step of the
    /// code that confirmed it (so that code cannot be used again), or off
    /// with `None`. Either way the user's trusted devices stop being
    /// trusted: they were trusted under the old secret, or under none.
    pub async fn set_totp_secret(
        &self,
        user_id: i64,
        sealed: Option<(&[u8], i64)>,
    ) -> Result<bool, StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let changed = sqlx::query("UPDATE users SET totp_secret = ?, totp_last_step = ? WHERE id = ?")
            .bind(sealed.map(|s| s.0))
            .bind(sealed.map(|s| s.1))
            .bind(user_id)
            .execute(&mut *tx)
            .await?
            .rows_affected()
            > 0;
        sqlx::query("UPDATE auth_tokens SET trusted = 0 WHERE user_id = ?")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(changed)
    }

    /// Marks a code's step as used. False if that step, or a later one,
    /// was used already: each code works once.
    pub async fn use_totp_step(&self, user_id: i64, step: i64) -> Result<bool, StoreError> {
        Ok(sqlx::query(
            "UPDATE users SET totp_last_step = ?1
             WHERE id = ?2 AND totp_secret IS NOT NULL
               AND (totp_last_step IS NULL OR totp_last_step < ?1)",
        )
        .bind(step)
        .bind(user_id)
        .execute(&self.pool)
        .await?
        .rows_affected()
            > 0)
    }
}
