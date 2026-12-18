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

use crate::{Store, StoreError, now, username};

/// How long a removed member's handle stays held.
pub const HOLD_DAYS: i64 = 90;
/// Who wrote something, once its writer's account is gone.
pub const FORMER_MEMBER: &str = "a former member";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// Close the account; keep what they wrote for others.
    Remove,
    /// Close the account and erase what they wrote (their uploads are
    /// removed first by the member, with their files: see
    /// [`Store::uploads_by`]).
    Erase,
}

/// What a removal did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Removed {
    pub username: String,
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

/// `s` for a LIKE pattern, with `\\` as the escape.
fn like_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

/// `text` with every `username` that stands as a name put as
/// [`FORMER_MEMBER`]; `None` if it names nobody. The board writes
/// usernames as they are spelled, so only that spelling counts (with
/// `any_case`, any case: for what someone typed), and only standing
/// alone: not inside a word, a file name such as `pat-notes.txt` or a
/// path (the guide test's A4).
pub fn unname(text: &str, username: &str, any_case: bool) -> Option<String> {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    let joins = |c: char| part(c) || matches!(c, '-' | '.' | '/' | '\\' | '@' | '#');
    let lower = if any_case {
        text.to_lowercase()
    } else {
        text.to_string()
    };
    let key = if any_case {
        username.to_lowercase()
    } else {
        username.to_string()
    };
    if key.is_empty() || lower.len() != text.len() {
        return None;
    }
    let alone = |i: usize, end: usize| {
        let before = text[..i].chars().next_back();
        let mut after = text[end..].chars();
        let next = after.next();
        if before.is_some_and(joins) {
            return false;
        }
        match next {
            None => true,
            // "Pat." ends a sentence; "Pat.txt" and "Pat-notes" are names of files.
            Some('.' | '-' | '/' | '\\' | '@') => !after.next().is_some_and(part),
            Some(c) => !part(c),
        }
    };
    let mut out = String::new();
    let (mut from, mut changed) = (0, false);
    while let Some(i) = lower[from..].find(&key).map(|i| i + from) {
        let end = i + key.len();
        if alone(i, end) {
            out.push_str(&text[from..i]);
            out.push_str(FORMER_MEMBER);
            changed = true;
        } else {
            out.push_str(&text[from..end]);
        }
        from = end;
    }
    out.push_str(&text[from..]);
    changed.then_some(out)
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

    /// Removes the member `user`. Refused for the board's only admin.
    pub async fn remove_user(&self, user: i64, how: How) -> Result<Removed, StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let row: Option<(String, String)> =
            sqlx::query_as("SELECT username, username_key FROM users WHERE id = ?")
                .bind(user)
                .fetch_optional(&mut *tx)
                .await?;
        let Some((username, key)) = row else {
            return Err(refused("there is no such member"));
        };
        let admins: Vec<i64> = sqlx::query_scalar(concat!(
            "SELECT user_id FROM user_flags WHERE flag = 'admin'",
            " UNION SELECT u.id FROM users u JOIN template_flags tf ON tf.template_id = u.template_id",
            " WHERE tf.flag = 'admin'"
        ))
        .fetch_all(&mut *tx)
        .await?;
        if admins == [user] {
            return Err(refused(format!(
                "{username} is the board's only admin: make someone else an admin first"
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
                "DELETE FROM admin_messages WHERE from_user_id = ?",
                "DELETE FROM activity_log WHERE user_id = ?",
                "DELETE FROM sign_in_attempts WHERE user_id = ?",
            ] {
                sqlx::query(sql).bind(user).execute(&mut *tx).await?;
            }
            // Other entries that name them (an admin's "kicked Cat", a
            // job's "Moved Cat to lapsed") keep what happened, not who.
            let pattern = format!("%{}%", like_escape(&username));
            let named: Vec<(i64, String, String)> =
                sqlx::query_as("SELECT id, text, kind FROM activity_log WHERE text LIKE ? ESCAPE '\\'")
                    .bind(&pattern)
                    .fetch_all(&mut *tx)
                    .await?;
            for (id, text, kind) in named {
                // A wrong sign-in names what was typed, in any case.
                let typed = kind == crate::activity::Kind::BadSignIn.name();
                if let Some(new) = unname(&text, &username, typed) {
                    sqlx::query("UPDATE activity_log SET text = ? WHERE id = ?")
                        .bind(new)
                        .bind(id)
                        .execute(&mut *tx)
                        .await?;
                }
            }
            let jobs: Vec<(String, String)> =
                sqlx::query_as("SELECT name, last_text FROM jobs WHERE last_text LIKE ? ESCAPE '\\'")
                    .bind(&pattern)
                    .fetch_all(&mut *tx)
                    .await?;
            for (name, text) in jobs {
                if let Some(new) = unname(&text, &username, false) {
                    sqlx::query("UPDATE jobs SET last_text = ? WHERE name = ?")
                        .bind(new)
                        .bind(name)
                        .execute(&mut *tx)
                        .await?;
                }
            }
            for sql in [
                "UPDATE mail SET sender_username = ?1 WHERE sender_id = ?2",
                "UPDATE mail_recipients SET username = ?1 WHERE user_id = ?2",
                "UPDATE admin_messages SET from_username = ?1 WHERE from_user_id = ?2",
            ] {
                sqlx::query(sql)
                    .bind(FORMER_MEMBER)
                    .bind(user)
                    .execute(&mut *tx)
                    .await?;
            }
        }

        // Their uploads, and their entries in the log, read as by a former
        // member from now on.
        sqlx::query("UPDATE files SET uploader_former = 1 WHERE uploaded_by = ?")
            .bind(user)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE activity_log SET former = 1 WHERE user_id = ?")
            .bind(user)
            .execute(&mut *tx)
            .await?;
        let now = now();
        sqlx::query("DELETE FROM retired_usernames WHERE until <= ?")
            .bind(now)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT INTO retired_usernames (username_key, until) VALUES (?, ?)
             ON CONFLICT (username_key) DO UPDATE SET until = excluded.until",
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
        if how == How::Erase {
            // Deleted rows are overwritten (secure_delete, set when the
            // store opens); this also empties the write-ahead log, which
            // still held the old pages (the guide test's A11).
            let _ = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
                .execute(&self.pool)
                .await;
        }
        Ok(Removed {
            username,
            unused_attachments,
            letters,
            posts,
            chat_lines,
        })
    }

    /// Whether `username` belonged to a member removed in the last
    /// [`HOLD_DAYS`]: nobody may join with it yet.
    pub async fn username_held(&self, username: &str) -> Result<bool, StoreError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM retired_usernames WHERE username_key = ? AND until > ?)",
        )
        .bind(username::key(username))
        .bind(now())
        .fetch_one(&self.pool)
        .await?)
    }

    /// Handles held after removals, with when each hold ends, soonest
    /// first. Held handles are kept as their keys (lowercase).
    pub async fn held_usernames(&self) -> Result<Vec<(String, i64)>, StoreError> {
        Ok(sqlx::query_as(
            "SELECT username_key, until FROM retired_usernames WHERE until > ? ORDER BY until, username_key",
        )
        .bind(now())
        .fetch_all(&self.pool)
        .await?)
    }

    /// Lets `username` be joined with again before its hold ends.
    pub async fn release_username(&self, username: &str) -> Result<bool, StoreError> {
        Ok(
            sqlx::query("DELETE FROM retired_usernames WHERE username_key = ?")
                .bind(username::key(username))
                .execute(&self.pool)
                .await?
                .rows_affected()
                > 0,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_username_is_unnamed_as_a_whole_word_only() {
        assert_eq!(
            unname(
                "kicked Sam: disconnected Cat on connection 4, sorry Cat",
                "Cat",
                false
            )
            .as_deref(),
            Some("kicked Sam: disconnected a former member on connection 4, sorry a former member")
        );
        assert_eq!(
            unname("Moved Cat to lapsed. Cat's picture, (Cat)", "Cat", false).as_deref(),
            Some("Moved a former member to lapsed. a former member's picture, (a former member)")
        );
        assert_eq!(unname("catfile.txt approved", "Cat", true), None);
        assert_eq!(unname("Catherine joined", "Cat", false), None);
        // The guide test's A4: words and file names are not names.
        assert_eq!(unname("pat-notes.txt approved", "Pat", true), None);
        assert_eq!(unname("Pat.txt and notes/Pat", "Pat", false), None);
        assert_eq!(
            unname(
                "harbor-photo.jpg to uploads; camera notes in uploads left out",
                "Uploads",
                false
            ),
            None
        );
        assert_eq!(
            unname("wrong password for cat", "Cat", true).as_deref(),
            Some("wrong password for a former member")
        );
        assert_eq!(like_escape("a_b%"), "a\\_b\\%");
    }
}
