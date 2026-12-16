//! Chat rooms and their optional logs (data-model.md §3.13). Who is in a
//! room is the server's business, kept in memory.

use crate::forums::valid_forum_name;
use crate::{Store, StoreError, now};
use sqlx::Row;
use sqlx::sqlite::SqliteRow;

/// The longest room title and topic.
pub const MAX_ROOM_TITLE: usize = 60;
pub const MAX_TOPIC: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Room {
    pub id: i64,
    /// The short name screens use: letters, digits, `_` and `-`.
    pub name: String,
    pub title: String,
    pub topic: String,
    /// Who may come in, as an expression; `None` is every member.
    pub access: Option<String>,
    pub keep_log: bool,
    pub sort_order: i64,
}

/// A logged line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoggedLine {
    pub at: i64,
    pub username: String,
    pub action: bool,
    pub text: String,
}

fn room(r: &SqliteRow) -> Room {
    Room {
        id: r.get("id"),
        name: r.get("name"),
        title: r.get("title"),
        topic: r.get("topic"),
        access: r.get("access"),
        keep_log: r.get::<i64, _>("keep_log") != 0,
        sort_order: r.get("sort_order"),
    }
}

fn check_text(what: &str, s: &str, max: usize) -> Result<String, StoreError> {
    // Direction marks and invisible characters are taken out (S4).
    let s = crate::text::plain(s);
    let s = s.trim();
    if s.chars().count() > max || s.chars().any(char::is_control) {
        return Err(StoreError::Refused(format!(
            "a {what} has at most {max} characters, on one line"
        )));
    }
    Ok(s.to_string())
}

impl Store {
    pub async fn create_room(&self, name: &str, title: &str) -> Result<Room, StoreError> {
        if !valid_forum_name(name) {
            return Err(StoreError::Refused(
                "a room name has 1 to 32 letters, digits, _ or -".into(),
            ));
        }
        let title = check_text("title", title, MAX_ROOM_TITLE)?;
        if title.is_empty() {
            return Err(StoreError::Refused("a room needs a title".into()));
        }
        if self.room_by_name(name).await?.is_some() {
            return Err(StoreError::Refused(format!(
                "there is already a room called {name}"
            )));
        }
        let order: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(sort_order), 0) + 1 FROM chat_rooms")
            .fetch_one(&self.pool)
            .await?;
        let id = sqlx::query("INSERT INTO chat_rooms (name, title, sort_order) VALUES (?, ?, ?)")
            .bind(name)
            .bind(&title)
            .bind(order)
            .execute(&self.pool)
            .await?
            .last_insert_rowid();
        self.room(id)
            .await?
            .ok_or_else(|| StoreError::Refused("the room vanished".into()))
    }

    /// Removes a chat room and the lines it kept (#62).
    pub async fn remove_room(&self, id: i64) -> Result<(), StoreError> {
        let done = sqlx::query("DELETE FROM chat_rooms WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::Refused("there is no such room".into()));
        }
        Ok(())
    }

    pub async fn rooms(&self) -> Result<Vec<Room>, StoreError> {
        let rows = sqlx::query(concat!(
            "SELECT id, name, title, topic, access, keep_log, sort_order FROM chat_rooms",
            " ORDER BY sort_order, name"
        ))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.iter().map(room).collect())
    }

    pub async fn room(&self, id: i64) -> Result<Option<Room>, StoreError> {
        let r = sqlx::query(concat!(
            "SELECT id, name, title, topic, access, keep_log, sort_order FROM chat_rooms",
            " WHERE id = ?"
        ))
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(r.as_ref().map(room))
    }

    pub async fn room_by_name(&self, name: &str) -> Result<Option<Room>, StoreError> {
        let r = sqlx::query(concat!(
            "SELECT id, name, title, topic, access, keep_log, sort_order FROM chat_rooms",
            " WHERE name = ?"
        ))
        .bind(name)
        .fetch_optional(&self.pool)
        .await?;
        Ok(r.as_ref().map(room))
    }

    async fn named_room(&self, name: &str) -> Result<Room, StoreError> {
        self.room_by_name(name)
            .await?
            .ok_or_else(|| StoreError::Refused(format!("there is no room called {name}")))
    }

    pub async fn set_room_topic(&self, name: &str, topic: &str) -> Result<Room, StoreError> {
        let r = self.named_room(name).await?;
        let topic = check_text("topic", topic, MAX_TOPIC)?;
        sqlx::query("UPDATE chat_rooms SET topic = ? WHERE id = ?")
            .bind(topic)
            .bind(r.id)
            .execute(&self.pool)
            .await?;
        self.named_room(name).await
    }

    /// Who may come in: an expression, or `None` for every member. The
    /// member checks the expression first.
    pub async fn set_room_access(&self, name: &str, access: Option<&str>) -> Result<Room, StoreError> {
        let r = self.named_room(name).await?;
        sqlx::query("UPDATE chat_rooms SET access = ? WHERE id = ?")
            .bind(access)
            .bind(r.id)
            .execute(&self.pool)
            .await?;
        self.named_room(name).await
    }

    /// Turns the sign in or off; off forgets the lines kept so far.
    pub async fn set_room_log(&self, name: &str, on: bool) -> Result<Room, StoreError> {
        let r = self.named_room(name).await?;
        sqlx::query("UPDATE chat_rooms SET keep_log = ? WHERE id = ?")
            .bind(i64::from(on))
            .bind(r.id)
            .execute(&self.pool)
            .await?;
        if !on {
            sqlx::query("DELETE FROM chat_lines WHERE room_id = ?")
                .bind(r.id)
                .execute(&self.pool)
                .await?;
        }
        self.named_room(name).await
    }

    /// Keeps a line in a logged room.
    pub async fn log_line(
        &self,
        room: i64,
        user: Option<i64>,
        username: &str,
        action: bool,
        text: &str,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO chat_lines (room_id, at, user_id, username, action, text) VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(room)
        .bind(now())
        .bind(user)
        .bind(username)
        .bind(i64::from(action))
        .bind(text)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The last `n` lines of a room's log, oldest first.
    pub async fn last_lines(&self, room: i64, n: i64) -> Result<Vec<LoggedLine>, StoreError> {
        let rows = sqlx::query(concat!(
            "SELECT at, username, action, text FROM",
            " (SELECT id, at, username, action, text FROM chat_lines WHERE room_id = ? ORDER BY id DESC LIMIT ?)",
            " ORDER BY id"
        ))
        .bind(room)
        .bind(n)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|r| LoggedLine {
                at: r.get("at"),
                username: r.get("username"),
                action: r.get::<i64, _>("action") != 0,
                text: r.get("text"),
            })
            .collect())
    }
}
