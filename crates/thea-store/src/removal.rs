//! Removing a member (#62, accounts.md §8).
//!
//! [`How::Remove`] closes the account: what they wrote for others (posts,
//! uploads, chat lines, letters others hold) stays, no longer linked to
//! them, shown as written by a former member; their own copies of mail,
//! keys, flags, allowances, credits and settings go. [`How::Erase`] is for
//! a request to erase their data: what they wrote goes too, and their
//! handle is taken off letters others hold and off the activity log.
//!
//! Either way the handle is held for [`HOLD_DAYS`], so nobody can join as
//! them at once and pass for them.

use crate::{Store, StoreError, handle, now};

/// How long a removed member's handle stays held.
pub const HOLD_DAYS: i64 = 90;
/// Who wrote something, once its writer's account is gone.
pub const FORMER_MEMBER: &str = "a former member";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// Close the account; keep what they wrote for others.
    Remove,
    /// Close the account and erase what they wrote (their uploads are
    /// removed first by the caller, with their files: see
    /// [`Store::uploads_by`]).
    Erase,
}

/// What a removal did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Removed {
    pub handle: String,
    /// Sealed mail attachments no letter needs any more: their files can go.
    pub unused_attachments: Vec<Vec<u8>>,
    /// Their own copies of letters, deleted.
    pub letters: u64,
    /// Posts erased (Erase only).
    pub posts: u64,
    /// Chat lines erased (Erase only).
    pub chat_lines: u64,
}

fn refused(why: impl Into<String>) -> StoreError {
    StoreError::Refused(why.into())
}

impl Store {
    /// The files `user` uploaded, by id.
    pub async fn uploads_by(&self, user: i64) -> Result<Vec<i64>, StoreError> {
        Ok(
            sqlx::query_scalar("SELECT id FROM files WHERE uploaded_by = ? ORDER BY id")
                .bind(user)
                .fetch_all(&self.pool)
                .await?,
        )
    }

    /// Removes the member `user`. Refused for the board's only sysop.
    pub async fn remove_user(&self, user: i64, how: How) -> Result<Removed, StoreError> {
        let mut tx = self.pool.begin().await?;
        let row: Option<(String, String)> =
            sqlx::query_as("SELECT handle, handle_key FROM users WHERE id = ?")
                .bind(user)
                .fetch_optional(&mut *tx)
                .await?;
        let Some((handle, key)) = row else {
            return Err(refused("there is no such member"));
        };
        let sysops: Vec<i64> = sqlx::query_scalar(concat!(
            "SELECT user_id FROM user_flags WHERE flag = 'sysop'",
            " UNION SELECT u.id FROM users u JOIN template_flags tf ON tf.template_id = u.template_id",
            " WHERE tf.flag = 'sysop'"
        ))
        .fetch_all(&mut *tx)
        .await?;
        if sysops == [user] {
            return Err(refused(format!(
                "{handle} is the board's only sysop: make someone else a sysop first"
            )));
        }

        // Their own copies of letters; a letter nobody keeps a copy of goes.
        let mut copies: Vec<i64> =
            sqlx::query_scalar("DELETE FROM mail_boxes WHERE user_id = ? RETURNING mail_id")
                .bind(user)
                .fetch_all(&mut *tx)
                .await?;
        let letters = copies.len() as u64;
        copies.sort_unstable();
        copies.dedup();
        // What their letters and unsent uploads named: once the account
        // is gone, those no letter needs can have their files deleted.
        let mut hashes: Vec<Vec<u8>> =
            sqlx::query_scalar("SELECT hash FROM attachment_uploads WHERE user_id = ?")
                .bind(user)
                .fetch_all(&mut *tx)
                .await?;
        for mail in copies {
            let named: Vec<Vec<u8>> =
                sqlx::query_scalar("SELECT hash FROM mail_attachments WHERE mail_id = ?")
                    .bind(mail)
                    .fetch_all(&mut *tx)
                    .await?;
            hashes.extend(named);
            sqlx::query(
                "DELETE FROM mail WHERE id = ? AND NOT EXISTS (SELECT 1 FROM mail_boxes WHERE mail_id = ?)",
            )
            .bind(mail)
            .bind(mail)
            .execute(&mut *tx)
            .await?;
        }

        let (mut posts, mut chat_lines) = (0, 0);
        if how == How::Erase {
            let theirs: Vec<(i64, i64)> =
                sqlx::query_as("SELECT id, topic_id FROM messages WHERE author_id = ? AND deleted = 0")
                    .bind(user)
                    .fetch_all(&mut *tx)
                    .await?;
            posts = theirs.len() as u64;
            for (id, _) in &theirs {
                sqlx::query("DELETE FROM messages_fts WHERE rowid = ?")
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
            }
            sqlx::query("UPDATE messages SET deleted = 1, body = x'' WHERE author_id = ?")
                .bind(user)
                .execute(&mut *tx)
                .await?;
            // A topic left with no words in it goes, as when a moderator
            // deletes its last message.
            let mut topics: Vec<i64> = theirs.iter().map(|(_, t)| *t).collect();
            topics.sort_unstable();
            topics.dedup();
            for t in topics {
                sqlx::query(
                    "DELETE FROM topics WHERE id = ? AND NOT EXISTS (SELECT 1 FROM messages WHERE topic_id = ? AND deleted = 0)",
                )
                .bind(t)
                .bind(t)
                .execute(&mut *tx)
                .await?;
            }
            chat_lines = sqlx::query("DELETE FROM chat_lines WHERE user_id = ?")
                .bind(user)
                .execute(&mut *tx)
                .await?
                .rows_affected();
            for sql in [
                "DELETE FROM sysop_messages WHERE from_user_id = ?",
                "DELETE FROM activity_log WHERE user_id = ?",
                "DELETE FROM login_attempts WHERE user_id = ?",
            ] {
                sqlx::query(sql).bind(user).execute(&mut *tx).await?;
            }
            for sql in [
                "UPDATE mail SET sender_handle = ?1 WHERE sender_id = ?2",
                "UPDATE mail_recipients SET handle = ?1 WHERE user_id = ?2",
                "UPDATE sysop_messages SET from_handle = ?1 WHERE from_user_id = ?2",
            ] {
                sqlx::query(sql)
                    .bind(FORMER_MEMBER)
                    .bind(user)
                    .execute(&mut *tx)
                    .await?;
            }
        }

        let now = now();
        sqlx::query("DELETE FROM retired_handles WHERE until <= ?")
            .bind(now)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT INTO retired_handles (handle_key, until) VALUES (?, ?)
             ON CONFLICT (handle_key) DO UPDATE SET until = excluded.until",
        )
        .bind(&key)
        .bind(now + HOLD_DAYS * 86_400)
        .execute(&mut *tx)
        .await?;
        // Reports about their profile go with it; their own go by cascade.
        for sql in [
            "DELETE FROM reports WHERE what = 'profile' AND target = ?",
            "DELETE FROM hidden WHERE what = 'profile' AND target = ?",
        ] {
            sqlx::query(sql).bind(user).execute(&mut *tx).await?;
        }
        sqlx::query("DELETE FROM users WHERE id = ?")
            .bind(user)
            .execute(&mut *tx)
            .await?;
        let unused_attachments = crate::mail::unused_hashes(&mut tx, hashes).await?;
        crate::templates::bump(&mut tx).await?;
        tx.commit().await?;
        Ok(Removed {
            handle,
            unused_attachments,
            letters,
            posts,
            chat_lines,
        })
    }

    /// Whether `handle` belonged to a member removed in the last
    /// [`HOLD_DAYS`]: nobody may join with it yet.
    pub async fn handle_held(&self, handle: &str) -> Result<bool, StoreError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM retired_handles WHERE handle_key = ? AND until > ?)",
        )
        .bind(handle::key(handle))
        .bind(now())
        .fetch_one(&self.pool)
        .await?)
    }

    /// Lets `handle` be joined with again before its hold ends.
    pub async fn release_handle(&self, handle: &str) -> Result<bool, StoreError> {
        Ok(sqlx::query("DELETE FROM retired_handles WHERE handle_key = ?")
            .bind(handle::key(handle))
            .execute(&self.pool)
            .await?
            .rows_affected()
            > 0)
    }
}
