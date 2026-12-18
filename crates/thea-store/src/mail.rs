//! Private mail (data-model.md §3.9, e2e.md §4). The store keeps sealed
//! envelopes it cannot open; limits are the server's to check.

use crate::{Store, StoreError, now};
use sqlx::Row;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Folder {
    Inbox,
    Sent,
    Archive,
}

impl Folder {
    pub fn name(self) -> &'static str {
        match self {
            Folder::Inbox => "inbox",
            Folder::Sent => "sent",
            Folder::Archive => "archive",
        }
    }

    fn parse(s: &str) -> Folder {
        match s {
            "sent" => Folder::Sent,
            "archive" => Folder::Archive,
            _ => Folder::Inbox,
        }
    }
}

/// One copy of a letter in someone's folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copy {
    /// The copy's id (what the member moves or deletes).
    pub id: i64,
    pub folder: Folder,
    pub from: String,
    pub from_system: bool,
    pub to: Vec<String>,
    pub sent_at: i64,
    pub size: i64,
    pub read: bool,
    pub envelope: Vec<u8>,
    pub attachments: Vec<Attachment>,
}

/// A sealed file a letter brings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub id: i64,
    pub size: i64,
    pub hash: Vec<u8>,
}

/// Board-written mail waiting for its recipient's keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiting {
    pub id: i64,
    pub created_at: i64,
    pub subject: String,
    pub body: Vec<u8>,
}

impl Store {
    /// Stores a sealed letter: a `sent` copy for the sender (if a member)
    /// and an `inbox` copy for each recipient. Returns the letter's id.
    pub async fn send_mail(
        &self,
        sender: Option<i64>,
        sender_username: &str,
        recipients: &[(i64, String)],
        envelope: &[u8],
    ) -> Result<i64, StoreError> {
        self.send_mail_with(sender, sender_username, recipients, envelope, &[])
            .await
    }

    /// `send_mail`, bringing sealed files (size, hash) the sender
    /// uploaded for it; each must be done uploading, and is taken.
    pub async fn send_mail_with(
        &self,
        sender: Option<i64>,
        sender_username: &str,
        recipients: &[(i64, String)],
        envelope: &[u8],
        attachments: &[(i64, Vec<u8>)],
    ) -> Result<i64, StoreError> {
        let t = now();
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let id: i64 = sqlx::query_scalar(concat!(
            "INSERT INTO mail (sender_id, sender_username, sent_at, size, envelope, from_system)",
            " VALUES (?, ?, ?, ?, ?, ?) RETURNING id"
        ))
        .bind(sender)
        .bind(sender_username)
        .bind(t)
        .bind(envelope.len() as i64)
        .bind(envelope)
        .bind(sender.is_none())
        .fetch_one(&mut *tx)
        .await?;
        if let Some(s) = sender {
            sqlx::query(
                "INSERT INTO mail_boxes (mail_id, user_id, folder, read_at) VALUES (?, ?, 'sent', ?)",
            )
            .bind(id)
            .bind(s)
            .bind(t)
            .execute(&mut *tx)
            .await?;
        }
        for (user, username) in recipients {
            sqlx::query("INSERT INTO mail_recipients (mail_id, user_id, username) VALUES (?, ?, ?)")
                .bind(id)
                .bind(user)
                .bind(username)
                .execute(&mut *tx)
                .await?;
            sqlx::query("INSERT INTO mail_boxes (mail_id, user_id, folder) VALUES (?, ?, 'inbox')")
                .bind(id)
                .bind(user)
                .execute(&mut *tx)
                .await?;
        }
        for (size, hash) in attachments {
            let taken = sqlx::query(
                "DELETE FROM attachment_uploads WHERE user_id = ? AND hash = ? AND size = ? AND done = 1",
            )
            .bind(sender)
            .bind(hash)
            .bind(size)
            .execute(&mut *tx)
            .await?
            .rows_affected();
            if taken == 0 {
                return Err(StoreError::Refused(
                    "an attachment is not on the board (send the letter again)".into(),
                ));
            }
            sqlx::query("INSERT INTO mail_attachments (mail_id, size, hash) VALUES (?, ?, ?)")
                .bind(id)
                .bind(size)
                .bind(hash)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(id)
    }

    // ----- attachments -------------------------------------------------------

    /// Notes a sealed file `user` is uploading for a letter.
    pub async fn begin_attachment(&self, user: i64, hash: &[u8], size: i64) -> Result<(), StoreError> {
        sqlx::query(concat!(
            "INSERT INTO attachment_uploads (user_id, hash, size, created_at) VALUES (?, ?, ?, ?)",
            " ON CONFLICT (user_id, hash) DO UPDATE SET size = excluded.size"
        ))
        .bind(user)
        .bind(hash)
        .bind(size)
        .bind(now())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The sealed file is all there and checks.
    pub async fn attachment_done(&self, user: i64, hash: &[u8]) -> Result<(), StoreError> {
        sqlx::query("UPDATE attachment_uploads SET done = 1 WHERE user_id = ? AND hash = ?")
            .bind(user)
            .bind(hash)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Files `user` has uploaded or is uploading for letters not sent:
    /// how many, and their bytes together; `except` not counted.
    pub async fn unsent_attachments(&self, user: i64, except: &[u8]) -> Result<(u32, i64), StoreError> {
        let (n, bytes): (i64, Option<i64>) = sqlx::query_as(
            "SELECT count(*), sum(size) FROM attachment_uploads WHERE user_id = ? AND hash <> ?",
        )
        .bind(user)
        .bind(except)
        .fetch_one(&self.pool)
        .await?;
        Ok((u32::try_from(n).unwrap_or(u32::MAX), bytes.unwrap_or(0)))
    }

    /// An attachment `user` may fetch: one a letter in their mail brings.
    pub async fn attachment_for(&self, user: i64, id: i64) -> Result<Option<Attachment>, StoreError> {
        let row = sqlx::query(concat!(
            "SELECT a.id, a.size, a.hash FROM mail_attachments a",
            " WHERE a.id = ? AND EXISTS (SELECT 1 FROM mail_boxes b WHERE b.mail_id = a.mail_id AND b.user_id = ?)"
        ))
        .bind(id)
        .bind(user)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| Attachment {
            id: r.get("id"),
            size: r.get("size"),
            hash: r.get("hash"),
        }))
    }

    /// Takes away uploads for letters never sent, started before `before`;
    /// returns the hashes no longer needed, whose files can go.
    pub async fn clear_unsent_attachments(&self, before: i64) -> Result<Vec<Vec<u8>>, StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let gone: Vec<Vec<u8>> =
            sqlx::query_scalar("DELETE FROM attachment_uploads WHERE created_at < ? RETURNING hash")
                .bind(before)
                .fetch_all(&mut *tx)
                .await?;
        let unused = unused_hashes(&mut tx, gone).await?;
        tx.commit().await?;
        Ok(unused)
    }

    /// Of these attachment hashes, the ones no letter and no upload in
    /// progress needs: their files can go.
    pub async fn unused_attachments(&self, hashes: Vec<Vec<u8>>) -> Result<Vec<Vec<u8>>, StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let unused = unused_hashes(&mut tx, hashes).await?;
        tx.commit().await?;
        Ok(unused)
    }

    /// Members whose end date has come, by id.
    pub async fn users_past_end(&self, now: i64) -> Result<Vec<i64>, StoreError> {
        Ok(sqlx::query_scalar(
            "SELECT id FROM users WHERE expires_at IS NOT NULL AND expires_at <= ? ORDER BY id",
        )
        .bind(now)
        .fetch_all(&self.pool)
        .await?)
    }

    /// A folder, newest first, at most `limit` copies.
    pub async fn mail_folder(&self, user: i64, folder: Folder, limit: u32) -> Result<Vec<Copy>, StoreError> {
        let rows = sqlx::query(concat!(
            "SELECT b.id, b.folder, b.read_at, m.id AS mail, m.sender_username, m.from_system,",
            " m.sent_at, m.size, m.envelope",
            " FROM mail_boxes b JOIN mail m ON m.id = b.mail_id",
            " WHERE b.user_id = ? AND b.folder = ? ORDER BY m.sent_at DESC, m.id DESC LIMIT ?"
        ))
        .bind(user)
        .bind(folder.name())
        .bind(limit as i64)
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            let mail: i64 = r.get("mail");
            let to =
                sqlx::query_scalar("SELECT username FROM mail_recipients WHERE mail_id = ? ORDER BY rowid")
                    .bind(mail)
                    .fetch_all(&self.pool)
                    .await?;
            out.push(Copy {
                id: r.get("id"),
                folder: Folder::parse(r.get("folder")),
                from: r.get("sender_username"),
                from_system: r.get("from_system"),
                to,
                sent_at: r.get("sent_at"),
                size: r.get("size"),
                read: r.get::<Option<i64>, _>("read_at").is_some(),
                envelope: r.get("envelope"),
                attachments: sqlx::query(
                    "SELECT id, size, hash FROM mail_attachments WHERE mail_id = ? ORDER BY id",
                )
                .bind(mail)
                .fetch_all(&self.pool)
                .await?
                .iter()
                .map(|a| Attachment {
                    id: a.get("id"),
                    size: a.get("size"),
                    hash: a.get("hash"),
                })
                .collect(),
            });
        }
        Ok(out)
    }

    /// Marks the member's copy read; whether it was theirs and unread.
    pub async fn mark_mail_read(&self, user: i64, copy: i64) -> Result<bool, StoreError> {
        let r =
            sqlx::query("UPDATE mail_boxes SET read_at = ? WHERE id = ? AND user_id = ? AND read_at IS NULL")
                .bind(now())
                .bind(copy)
                .bind(user)
                .execute(&self.pool)
                .await?;
        Ok(r.rows_affected() > 0)
    }

    /// Moves the member's copy to another folder. A copy can't go to
    /// `sent` unless it came from there: `sent` holds what one wrote.
    pub async fn move_mail(&self, user: i64, copy: i64, to: Folder) -> Result<(), StoreError> {
        let r = sqlx::query(concat!(
            "UPDATE mail_boxes SET folder = ? WHERE id = ? AND user_id = ?",
            " AND (? <> 'sent' OR (SELECT sender_id FROM mail WHERE mail.id = mail_boxes.mail_id) = user_id)"
        ))
        .bind(to.name())
        .bind(copy)
        .bind(user)
        .bind(to.name())
        .execute(&self.pool)
        .await?;
        if r.rows_affected() == 0 {
            return Err(StoreError::Refused("that letter is not in your mail".into()));
        }
        Ok(())
    }

    /// Deletes the member's copy, and the letter once no copy is left.
    /// Returns the hashes of sealed files nothing needs any more, whose
    /// files can go.
    pub async fn delete_mail(&self, user: i64, copy: i64) -> Result<Vec<Vec<u8>>, StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let mail: Option<i64> =
            sqlx::query_scalar("DELETE FROM mail_boxes WHERE id = ? AND user_id = ? RETURNING mail_id")
                .bind(copy)
                .bind(user)
                .fetch_optional(&mut *tx)
                .await?;
        let Some(mail) = mail else {
            return Err(StoreError::Refused("that letter is not in your mail".into()));
        };
        let hashes: Vec<Vec<u8>> = sqlx::query_scalar("SELECT hash FROM mail_attachments WHERE mail_id = ?")
            .bind(mail)
            .fetch_all(&mut *tx)
            .await?;
        let gone = sqlx::query(
            "DELETE FROM mail WHERE id = ? AND NOT EXISTS (SELECT 1 FROM mail_boxes WHERE mail_id = ?)",
        )
        .bind(mail)
        .bind(mail)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        let unused = if gone > 0 {
            unused_hashes(&mut tx, hashes).await?
        } else {
            Vec::new()
        };
        tx.commit().await?;
        Ok(unused)
    }

    /// Unread letters in the member's inbox.
    pub async fn unread_mail(&self, user: i64) -> Result<u32, StoreError> {
        let n: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM mail_boxes WHERE user_id = ? AND folder = 'inbox' AND read_at IS NULL",
        )
        .bind(user)
        .fetch_one(&self.pool)
        .await?;
        Ok(n as u32)
    }

    /// Letters the member sent since `since`.
    pub async fn mail_sent_since(&self, user: i64, since: i64) -> Result<u32, StoreError> {
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM mail WHERE sender_id = ? AND sent_at >= ?")
            .bind(user)
            .bind(since)
            .fetch_one(&self.pool)
            .await?;
        Ok(n as u32)
    }

    /// Board-written mail kept until the member has keys.
    pub async fn wait_mail(&self, user: i64, subject: &str, body: &[u8]) -> Result<(), StoreError> {
        sqlx::query("INSERT INTO mail_waiting (user_id, created_at, subject, body) VALUES (?, ?, ?, ?)")
            .bind(user)
            .bind(now())
            .bind(subject)
            .bind(body)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn waiting_mail(&self, user: i64) -> Result<Vec<Waiting>, StoreError> {
        let rows = sqlx::query(
            "SELECT id, created_at, subject, body FROM mail_waiting WHERE user_id = ? ORDER BY id",
        )
        .bind(user)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| Waiting {
                id: r.get("id"),
                created_at: r.get("created_at"),
                subject: r.get("subject"),
                body: r.get("body"),
            })
            .collect())
    }

    pub async fn drop_waiting_mail(&self, id: i64) -> Result<(), StoreError> {
        sqlx::query("DELETE FROM mail_waiting WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Members holding the `admin` flag themselves or through their
    /// template: (id, handle).
    pub async fn admins(&self) -> Result<Vec<(i64, String)>, StoreError> {
        let rows = sqlx::query(concat!(
            "SELECT id, username FROM users WHERE id IN (",
            " SELECT user_id FROM user_flags WHERE flag = 'admin'",
            " UNION SELECT u.id FROM users u JOIN template_flags tf ON tf.template_id = u.template_id",
            " WHERE tf.flag = 'admin') ORDER BY id"
        ))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| (r.get("id"), r.get("username")))
            .collect())
    }
}

/// Of `hashes`, those no letter brings and no upload holds.
pub(crate) async fn unused_hashes(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    hashes: Vec<Vec<u8>>,
) -> Result<Vec<Vec<u8>>, StoreError> {
    let mut unused = Vec::new();
    for h in hashes {
        let used: bool = sqlx::query_scalar(concat!(
            "SELECT EXISTS (SELECT 1 FROM mail_attachments WHERE hash = ?1)",
            " OR EXISTS (SELECT 1 FROM attachment_uploads WHERE hash = ?1)"
        ))
        .bind(&h)
        .fetch_one(&mut **tx)
        .await?;
        if !used && !unused.contains(&h) {
            unused.push(h);
        }
    }
    Ok(unused)
}
