//! Broadcasts and messages for the sysop (data-model.md §3.15).

use crate::{Store, StoreError, now};
use sqlx::Row;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Broadcast {
    pub id: i64,
    pub text: String,
    /// `None`: everyone who is on.
    pub to_user_id: Option<i64>,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SysopMessage {
    pub id: i64,
    pub from_handle: String,
    pub body: String,
    pub created_at: i64,
}

impl Store {
    /// Records a broadcast for the running server to deliver.
    pub async fn broadcast(&self, text: &str, to_user_id: Option<i64>) -> Result<i64, StoreError> {
        let r = sqlx::query("INSERT INTO broadcasts (text, to_user_id, created_at) VALUES (?, ?, ?)")
            .bind(text)
            .bind(to_user_id)
            .bind(now())
            .execute(&self.pool)
            .await?;
        Ok(r.last_insert_rowid())
    }

    /// The newest broadcast's number (0 when there are none).
    pub async fn last_broadcast(&self) -> Result<i64, StoreError> {
        Ok(sqlx::query_scalar("SELECT COALESCE(MAX(id), 0) FROM broadcasts")
            .fetch_one(&self.pool)
            .await?)
    }

    /// Broadcasts after number `after`, oldest first.
    pub async fn broadcasts_after(&self, after: i64) -> Result<Vec<Broadcast>, StoreError> {
        let rows = sqlx::query(
            "SELECT id, text, to_user_id, created_at FROM broadcasts WHERE id > ? ORDER BY id LIMIT 100",
        )
        .bind(after)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|r| Broadcast {
                id: r.get("id"),
                text: r.get("text"),
                to_user_id: r.get("to_user_id"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    /// Keeps a message for the sysop.
    pub async fn leave_sysop_message(
        &self,
        from_user_id: Option<i64>,
        from_handle: &str,
        body: &str,
    ) -> Result<i64, StoreError> {
        let r = sqlx::query(
            "INSERT INTO admin_messages (from_user_id, from_username, body, created_at) VALUES (?, ?, ?, ?)",
        )
        .bind(from_user_id)
        .bind(from_handle)
        .bind(body)
        .bind(now())
        .execute(&self.pool)
        .await?;
        Ok(r.last_insert_rowid())
    }

    /// Messages for the sysop, oldest first.
    pub async fn sysop_messages(&self) -> Result<Vec<SysopMessage>, StoreError> {
        let rows = sqlx::query("SELECT id, from_username, body, created_at FROM admin_messages ORDER BY id")
            .fetch_all(&self.pool)
            .await?;
        Ok(rows
            .iter()
            .map(|r| SysopMessage {
                id: r.get("id"),
                from_handle: r.get("from_username"),
                body: r.get("body"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    /// Deletes one message for the sysop; whether it was there.
    pub async fn delete_sysop_message(&self, id: i64) -> Result<bool, StoreError> {
        let r = sqlx::query("DELETE FROM admin_messages WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected() > 0)
    }
}
