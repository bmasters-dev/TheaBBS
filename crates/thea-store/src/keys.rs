//! Public keys and locked key backups (data-model.md §3.9, e2e.md §7).
//! The store keeps what it is given; the server checks the keys' form.

use crate::{Store, StoreError, now};
use sqlx::Row;

/// The largest key backup kept, in bytes.
pub const MAX_BACKUP: usize = 64 * 1024;

impl Store {
    /// The member's current public keys: (encryption, signing).
    pub async fn current_keys(&self, user: i64) -> Result<Option<(String, Vec<u8>)>, StoreError> {
        let r = sqlx::query(concat!(
            "SELECT encryption_key, signing_key FROM user_keys",
            " WHERE user_id = ? AND revoked_at IS NULL ORDER BY id DESC LIMIT 1"
        ))
        .bind(user)
        .fetch_optional(&self.pool)
        .await?;
        Ok(r.map(|r| (r.get("encryption_key"), r.get("signing_key"))))
    }

    /// Makes these the member's keys, revoking the ones before; whether
    /// anything changed.
    pub async fn put_keys(&self, user: i64, enc: &str, sign: &[u8]) -> Result<bool, StoreError> {
        if self
            .current_keys(user)
            .await?
            .is_some_and(|(e, s)| e == enc && s == sign)
        {
            return Ok(false);
        }
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let t = now();
        sqlx::query("UPDATE user_keys SET revoked_at = ? WHERE user_id = ? AND revoked_at IS NULL")
            .bind(t)
            .bind(user)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT INTO user_keys (user_id, encryption_key, signing_key, created_at) VALUES (?, ?, ?, ?)",
        )
        .bind(user)
        .bind(enc)
        .bind(sign)
        .bind(t)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(true)
    }

    pub async fn key_backup(&self, user: i64) -> Result<Option<Vec<u8>>, StoreError> {
        Ok(
            sqlx::query_scalar("SELECT blob FROM key_backups WHERE user_id = ?")
                .bind(user)
                .fetch_optional(&self.pool)
                .await?,
        )
    }

    pub async fn put_key_backup(&self, user: i64, blob: &[u8]) -> Result<(), StoreError> {
        if blob.len() > MAX_BACKUP {
            return Err(StoreError::Refused("that key backup is too large".into()));
        }
        sqlx::query(concat!(
            "INSERT INTO key_backups (user_id, blob, updated_at) VALUES (?, ?, ?)",
            " ON CONFLICT (user_id) DO UPDATE SET blob = excluded.blob, updated_at = excluded.updated_at"
        ))
        .bind(user)
        .bind(blob)
        .bind(now())
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
