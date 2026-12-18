//! Forums (data-model.md §3.7, §3.8): forums, topics, messages in a
//! reply tree, and how far each member has read. Bodies are stored as
//! given (rich-text CBOR); the server checks them. Permissions are the
//! server's business too: the store only keeps the rows.

use crate::{Store, StoreError, now};
use sqlx::Row;
use sqlx::sqlite::SqliteRow;

/// The longest forum name, and the longest title (forum or topic).
pub const MAX_NAME: usize = 32;
pub const MAX_TITLE: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Forum {
    pub id: i64,
    /// The short name screens use: letters, digits, `_` and `-`.
    pub name: String,
    pub title: String,
    pub description: String,
    pub sort_order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopicRow {
    pub id: i64,
    pub forum_id: i64,
    pub title: String,
    /// The starter's handle (`None` once the account is gone).
    pub created_by: Option<String>,
    pub created_at: i64,
    pub last_post_at: i64,
    /// Who wrote the last message.
    pub last_by: Option<String>,
    /// Messages not deleted.
    pub messages: i64,
    /// Of those, the ones the member has not read (their own count as read).
    pub unread: i64,
    pub sticky: bool,
    pub locked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageRow {
    pub id: i64,
    pub topic_id: i64,
    pub parent_id: Option<i64>,
    pub author_id: Option<i64>,
    pub author: Option<String>,
    pub to_user_id: Option<i64>,
    pub to: Option<String>,
    /// Empty once deleted.
    pub body: Vec<u8>,
    pub created_at: i64,
    pub edited_at: Option<i64>,
    pub deleted: bool,
}

/// Whether a forum name is acceptable.
pub fn valid_forum_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// A title, trimmed: 1 to [`MAX_TITLE`] characters, no control characters.
pub fn check_title(title: &str) -> Result<String, StoreError> {
    // Direction marks and invisible characters are taken out (S4).
    let t = crate::text::plain(title);
    let t = t.trim();
    if t.is_empty() || t.chars().count() > MAX_TITLE || t.chars().any(char::is_control) {
        return Err(StoreError::Refused(format!(
            "a title has 1 to {MAX_TITLE} characters and no line breaks"
        )));
    }
    Ok(t.to_string())
}

fn refused(why: impl Into<String>) -> StoreError {
    StoreError::Refused(why.into())
}

fn forum_row(r: &SqliteRow) -> Forum {
    Forum {
        id: r.get("id"),
        name: r.get("name"),
        title: r.get("title"),
        description: r.get("description"),
        sort_order: r.get("sort_order"),
    }
}

fn topic_row(r: &SqliteRow) -> TopicRow {
    TopicRow {
        id: r.get("id"),
        forum_id: r.get("forum_id"),
        title: r.get("title"),
        created_by: r.get("created_by"),
        created_at: r.get("created_at"),
        last_post_at: r.get("last_post_at"),
        last_by: r.get("last_by"),
        messages: r.get("messages"),
        unread: r.get("unread"),
        sticky: r.get::<i64, _>("sticky") != 0,
        locked: r.get::<i64, _>("locked") != 0,
    }
}

fn message_row(r: &SqliteRow) -> MessageRow {
    MessageRow {
        id: r.get("id"),
        topic_id: r.get("topic_id"),
        parent_id: r.get("parent_id"),
        author_id: r.get("author_id"),
        author: r.get("author"),
        to_user_id: r.get("to_user_id"),
        to: r.get("to_handle"),
        body: r.get("body"),
        created_at: r.get("created_at"),
        edited_at: r.get("edited_at"),
        deleted: r.get::<i64, _>("deleted") != 0,
    }
}

/// A topic with its counts for user `?1` (bound first), then `$tail`.
macro_rules! topic_select {
    ($tail:literal) => {
        concat!(
            "
    SELECT t.id, t.forum_id, t.title, t.created_at, t.last_post_at, t.sticky, t.locked,
           (SELECT username FROM users WHERE id = t.created_by) AS created_by,
           (SELECT u.username FROM messages m JOIN users u ON u.id = m.author_id
             WHERE m.topic_id = t.id AND m.deleted = 0 ORDER BY m.id DESC LIMIT 1) AS last_by,
           (SELECT count(*) FROM messages m WHERE m.topic_id = t.id AND m.deleted = 0) AS messages,
           (SELECT count(*) FROM messages m
             WHERE m.topic_id = t.id AND m.deleted = 0 AND ifnull(m.author_id, 0) != ?1
               AND m.id > ifnull((SELECT last_read_message_id FROM topic_reads r
                                   WHERE r.user_id = ?1 AND r.topic_id = t.id), 0)) AS unread
    FROM topics t ",
            $tail
        )
    };
}

macro_rules! message_select {
    ($tail:literal) => {
        concat!(
            "
    SELECT m.id, m.topic_id, m.parent_id, m.author_id, m.to_user_id, m.body, m.created_at,
           m.edited_at, m.deleted,
           (SELECT username FROM users WHERE id = m.author_id) AS author,
           (SELECT username FROM users WHERE id = m.to_user_id) AS to_handle
    FROM messages m ",
            $tail
        )
    };
}

impl Store {
    // ----- forums ------------------------------------------------------

    pub async fn create_forum(&self, name: &str, title: &str) -> Result<Forum, StoreError> {
        if !valid_forum_name(name) {
            return Err(refused(format!(
                "{name:?} is not a forum name: up to {MAX_NAME} letters, digits, _ and -"
            )));
        }
        let title = check_title(title)?;
        let order: i64 = sqlx::query_scalar("SELECT ifnull(max(sort_order), 0) + 10 FROM forums")
            .fetch_one(&self.pool)
            .await?;
        sqlx::query("INSERT INTO forums (name, title, sort_order) VALUES (?, ?, ?)")
            .bind(name)
            .bind(&title)
            .bind(order)
            .execute(&self.pool)
            .await
            .map_err(|e| match e {
                sqlx::Error::Database(d) if d.is_unique_violation() => {
                    refused(format!("there is already a forum called {name:?}"))
                }
                other => StoreError::Db(other),
            })?;
        self.forum_by_name(name)
            .await?
            .ok_or_else(|| refused("the forum vanished"))
    }

    /// What removing a forum would take with it: its topics, its messages
    /// and its libraries (#62).
    pub async fn forum_contents(&self, id: i64) -> Result<(i64, i64, i64), StoreError> {
        Ok(sqlx::query_as(
            "SELECT (SELECT count(*) FROM topics WHERE forum_id = ?1),
                    (SELECT count(*) FROM messages m JOIN topics t ON t.id = m.topic_id
                       WHERE t.forum_id = ?1 AND m.deleted = 0),
                    (SELECT count(*) FROM libraries WHERE forum_id = ?1)",
        )
        .bind(id)
        .fetch_one(&self.pool)
        .await?)
    }

    /// Removes a forum with its topics and messages (#62). Refused while
    /// it has libraries: they would go with it, files and all.
    pub async fn remove_forum(&self, id: i64) -> Result<(), StoreError> {
        let (_, _, libraries) = self.forum_contents(id).await?;
        if libraries > 0 {
            return Err(refused(
                "it still has file libraries: move them to another forum or remove them first",
            ));
        }
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        sqlx::query(
            "DELETE FROM messages_fts WHERE rowid IN
               (SELECT m.id FROM messages m JOIN topics t ON t.id = m.topic_id WHERE t.forum_id = ?)",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM permissions WHERE scope = 'forum' AND scope_id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        let done = sqlx::query("DELETE FROM forums WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        if done.rows_affected() == 0 {
            return Err(refused("there is no such forum"));
        }
        crate::templates::bump(&mut tx).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Every forum, in the admin's order.
    pub async fn forums(&self) -> Result<Vec<Forum>, StoreError> {
        let rows = sqlx::query("SELECT * FROM forums ORDER BY sort_order, id")
            .fetch_all(&self.pool)
            .await?;
        Ok(rows.iter().map(forum_row).collect())
    }

    pub async fn forum(&self, id: i64) -> Result<Option<Forum>, StoreError> {
        let row = sqlx::query("SELECT * FROM forums WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.as_ref().map(forum_row))
    }

    pub async fn forum_by_name(&self, name: &str) -> Result<Option<Forum>, StoreError> {
        let row = sqlx::query("SELECT * FROM forums WHERE name = ?")
            .bind(name)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.as_ref().map(forum_row))
    }

    /// Changes a forum's title and, if given, its description.
    pub async fn rename_forum(
        &self,
        name: &str,
        title: &str,
        description: Option<&str>,
    ) -> Result<(), StoreError> {
        let title = check_title(title)?;
        let done =
            sqlx::query("UPDATE forums SET title = ?, description = ifnull(?, description) WHERE name = ?")
                .bind(&title)
                .bind(description.map(str::trim))
                .bind(name)
                .execute(&self.pool)
                .await?;
        if done.rows_affected() == 0 {
            return Err(refused(format!("there is no forum called {name:?}")));
        }
        Ok(())
    }

    /// Puts the forums in this order; ones not named keep their
    /// places after them.
    pub async fn order_forums(&self, names: &[&str]) -> Result<(), StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        for (i, name) in names.iter().enumerate() {
            let done = sqlx::query("UPDATE forums SET sort_order = ? WHERE name = ?")
                .bind(i as i64 - names.len() as i64 - 1_000_000)
                .bind(name)
                .execute(&mut *tx)
                .await?;
            if done.rows_affected() == 0 {
                return Err(refused(format!("there is no forum called {name:?}")));
            }
        }
        // Renumber in steps of ten.
        let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM forums ORDER BY sort_order, id")
            .fetch_all(&mut *tx)
            .await?;
        for (i, id) in ids.iter().enumerate() {
            sqlx::query("UPDATE forums SET sort_order = ? WHERE id = ?")
                .bind((i as i64 + 1) * 10)
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    // ----- topics -----------------------------------------------------------

    /// A forum's topics for a member: sticky ones first, then the
    /// latest posts.
    pub async fn topics(&self, forum: i64, user: i64) -> Result<Vec<TopicRow>, StoreError> {
        let sql =
            topic_select!("WHERE t.forum_id = ?2 ORDER BY t.sticky DESC, t.last_post_at DESC, t.id DESC");
        let rows = sqlx::query(sql)
            .bind(user)
            .bind(forum)
            .fetch_all(&self.pool)
            .await?;
        Ok(rows.iter().map(topic_row).collect())
    }

    pub async fn topic(&self, id: i64, user: i64) -> Result<Option<TopicRow>, StoreError> {
        let sql = topic_select!("WHERE t.id = ?2");
        let row = sqlx::query(sql)
            .bind(user)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.as_ref().map(topic_row))
    }

    /// Starts a topic with its first message; returns (topic, message).
    pub async fn new_topic(
        &self,
        forum: i64,
        author: i64,
        title: &str,
        body: &[u8],
        to: Option<i64>,
    ) -> Result<(i64, i64), StoreError> {
        let title = check_title(title)?;
        let t = now();
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let topic = sqlx::query(
            "INSERT INTO topics (forum_id, title, created_by, created_at, last_post_at)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(forum)
        .bind(&title)
        .bind(author)
        .bind(t)
        .bind(t)
        .execute(&mut *tx)
        .await?
        .last_insert_rowid();
        let message = insert_message(&mut tx, topic, None, author, to, body, t).await?;
        tx.commit().await?;
        Ok((topic, message))
    }

    /// Adds a reply; `parent` must be in the same topic.
    pub async fn reply(
        &self,
        topic: i64,
        parent: Option<i64>,
        author: i64,
        body: &[u8],
        to: Option<i64>,
    ) -> Result<i64, StoreError> {
        let t = now();
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        if let Some(p) = parent {
            let same: Option<i64> = sqlx::query_scalar("SELECT topic_id FROM messages WHERE id = ?")
                .bind(p)
                .fetch_optional(&mut *tx)
                .await?;
            if same != Some(topic) {
                return Err(refused("that message is not in this topic"));
            }
        }
        let message = insert_message(&mut tx, topic, parent, author, to, body, t).await?;
        sqlx::query("UPDATE topics SET last_post_at = ? WHERE id = ?")
            .bind(t)
            .bind(topic)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(message)
    }

    pub async fn set_topic_marks(
        &self,
        topic: i64,
        sticky: Option<bool>,
        locked: Option<bool>,
    ) -> Result<(), StoreError> {
        sqlx::query("UPDATE topics SET sticky = ifnull(?, sticky), locked = ifnull(?, locked) WHERE id = ?")
            .bind(sticky)
            .bind(locked)
            .bind(topic)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn rename_topic(&self, topic: i64, title: &str) -> Result<(), StoreError> {
        let title = check_title(title)?;
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        sqlx::query("UPDATE topics SET title = ? WHERE id = ?")
            .bind(&title)
            .bind(topic)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "UPDATE messages_fts SET title = ? WHERE rowid IN (SELECT id FROM messages WHERE topic_id = ?)",
        )
        .bind(&title)
        .bind(topic)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn move_topic(&self, topic: i64, forum: i64) -> Result<(), StoreError> {
        sqlx::query("UPDATE topics SET forum_id = ? WHERE id = ?")
            .bind(forum)
            .bind(topic)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    // ----- messages -----------------------------------------------------------

    /// A topic's messages, oldest first.
    pub async fn messages(&self, topic: i64) -> Result<Vec<MessageRow>, StoreError> {
        let sql = message_select!("WHERE m.topic_id = ? ORDER BY m.id");
        let rows = sqlx::query(sql).bind(topic).fetch_all(&self.pool).await?;
        Ok(rows.iter().map(message_row).collect())
    }

    pub async fn message(&self, id: i64) -> Result<Option<MessageRow>, StoreError> {
        let sql = message_select!("WHERE m.id = ?");
        let row = sqlx::query(sql).bind(id).fetch_optional(&self.pool).await?;
        Ok(row.as_ref().map(message_row))
    }

    pub async fn edit_message(&self, id: i64, body: &[u8]) -> Result<(), StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let changed = sqlx::query("UPDATE messages SET body = ?, edited_at = ? WHERE id = ? AND deleted = 0")
            .bind(body)
            .bind(now())
            .bind(id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        if changed > 0 {
            sqlx::query("UPDATE messages_fts SET body = ? WHERE rowid = ?")
                .bind(crate::search::body_text(body))
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Deletes a message: its place in the reply tree stays, its words go.
    /// A topic left with no messages goes too. Returns whether the topic went.
    pub async fn delete_message(&self, id: i64) -> Result<bool, StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let topic: Option<i64> = sqlx::query_scalar("SELECT topic_id FROM messages WHERE id = ?")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
        let Some(topic) = topic else {
            return Ok(false);
        };
        sqlx::query("UPDATE messages SET deleted = 1, body = x'' WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM messages_fts WHERE rowid = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        let left: i64 =
            sqlx::query_scalar("SELECT count(*) FROM messages WHERE topic_id = ? AND deleted = 0")
                .bind(topic)
                .fetch_one(&mut *tx)
                .await?;
        if left == 0 {
            sqlx::query("DELETE FROM topics WHERE id = ?")
                .bind(topic)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(left == 0)
    }

    /// Messages on the board, not deleted (`bbs.messages`).
    pub async fn message_count(&self) -> Result<i64, StoreError> {
        Ok(
            sqlx::query_scalar("SELECT count(*) FROM messages WHERE deleted = 0")
                .fetch_one(&self.pool)
                .await?,
        )
    }

    // ----- reading ------------------------------------------------------------

    pub async fn last_read(&self, user: i64, topic: i64) -> Result<i64, StoreError> {
        let v: Option<i64> = sqlx::query_scalar(
            "SELECT last_read_message_id FROM topic_reads WHERE user_id = ? AND topic_id = ?",
        )
        .bind(user)
        .bind(topic)
        .fetch_optional(&self.pool)
        .await?;
        Ok(v.unwrap_or(0))
    }

    /// Notes a topic read up to a message (never backwards).
    pub async fn mark_read(&self, user: i64, topic: i64, upto: i64) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO topic_reads (user_id, topic_id, last_read_message_id) VALUES (?, ?, ?)
             ON CONFLICT (user_id, topic_id) DO UPDATE
             SET last_read_message_id = max(last_read_message_id, excluded.last_read_message_id)",
        )
        .bind(user)
        .bind(topic)
        .bind(upto)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Notes every topic in a forum read.
    pub async fn mark_forum_read(&self, user: i64, forum: i64) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO topic_reads (user_id, topic_id, last_read_message_id)
             SELECT ?, t.id, (SELECT ifnull(max(id), 0) FROM messages WHERE topic_id = t.id)
             FROM topics t WHERE t.forum_id = ?
             ON CONFLICT (user_id, topic_id) DO UPDATE
             SET last_read_message_id = max(last_read_message_id, excluded.last_read_message_id)",
        )
        .bind(user)
        .bind(forum)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Unread messages for a member in some forums.
    pub async fn unread(&self, user: i64, forums: &[i64]) -> Result<i64, StoreError> {
        let mut total = 0;
        for c in forums {
            total += self.topics(*c, user).await?.iter().map(|t| t.unread).sum::<i64>();
        }
        Ok(total)
    }

    /// The oldest-posted topic in a forum with something unread.
    pub async fn first_unread_topic(&self, user: i64, forum: i64) -> Result<Option<i64>, StoreError> {
        let topics = self.topics(forum, user).await?;
        Ok(topics
            .iter()
            .filter(|t| t.unread > 0)
            .min_by_key(|t| (!t.sticky, t.last_post_at, t.id))
            .map(|t| t.id))
    }
}

async fn insert_message(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    topic: i64,
    parent: Option<i64>,
    author: i64,
    to: Option<i64>,
    body: &[u8],
    at: i64,
) -> Result<i64, StoreError> {
    let id = sqlx::query(
        "INSERT INTO messages (topic_id, parent_id, author_id, to_user_id, body, created_at)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(topic)
    .bind(parent)
    .bind(author)
    .bind(to)
    .bind(body)
    .bind(at)
    .execute(&mut **tx)
    .await?
    .last_insert_rowid();
    sqlx::query("INSERT INTO messages_fts (rowid, title, body) SELECT ?, title, ? FROM topics WHERE id = ?")
        .bind(id)
        .bind(crate::search::body_text(body))
        .bind(topic)
        .execute(&mut **tx)
        .await?;
    // Your own messages never count as unread: nothing to mark.
    Ok(id)
}
