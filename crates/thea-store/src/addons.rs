//! Add-ons (M7, D-80): what the board knows of each, what the admin
//! granted it, its settings and its notes. Loading and running them is the
//! server's business (`thea_server::addons`).

use crate::{Store, StoreError};
use sqlx::Row;
use std::collections::BTreeMap;

/// One add-on's row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddonRow {
    pub name: String,
    pub version: String,
    /// The capabilities granted, by name.
    pub granted: Vec<String>,
    pub enabled: bool,
    pub installed: i64,
    /// Why it is not running ('' when it runs, or is off).
    pub problem: String,
}

fn row(r: &sqlx::sqlite::SqliteRow) -> AddonRow {
    AddonRow {
        name: r.get("name"),
        version: r.get("version"),
        granted: r
            .get::<String, _>("granted")
            .split_whitespace()
            .map(str::to_string)
            .collect(),
        enabled: r.get::<i64, _>("enabled") != 0,
        installed: r.get("installed"),
        problem: r.get("problem"),
    }
}

impl Store {
    /// Every add-on the board knows, by name.
    pub async fn addons(&self) -> Result<Vec<AddonRow>, StoreError> {
        let rows = sqlx::query("SELECT * FROM addons ORDER BY name")
            .fetch_all(&self.pool)
            .await?;
        Ok(rows.iter().map(row).collect())
    }

    pub async fn addon(&self, name: &str) -> Result<Option<AddonRow>, StoreError> {
        let r = sqlx::query("SELECT * FROM addons WHERE name = ?")
            .bind(name)
            .fetch_optional(&self.pool)
            .await?;
        Ok(r.as_ref().map(row))
    }

    /// Notes an add-on installed (or a new version of it): a new one is
    /// off with nothing granted; one already known keeps its grants,
    /// switch and settings.
    pub async fn note_addon(&self, name: &str, version: &str, now: i64) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO addons (name, version, installed) VALUES (?, ?, ?)
             ON CONFLICT (name) DO UPDATE SET version = excluded.version, installed = excluded.installed",
        )
        .bind(name)
        .bind(version)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn set_addon_granted(&self, name: &str, granted: &[String]) -> Result<bool, StoreError> {
        let r = sqlx::query("UPDATE addons SET granted = ? WHERE name = ?")
            .bind(granted.join(" "))
            .bind(name)
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected() > 0)
    }

    pub async fn set_addon_enabled(&self, name: &str, on: bool) -> Result<bool, StoreError> {
        let r = sqlx::query("UPDATE addons SET enabled = ? WHERE name = ?")
            .bind(i64::from(on))
            .bind(name)
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected() > 0)
    }

    /// Says why it is not running ('' when it is).
    pub async fn set_addon_problem(&self, name: &str, problem: &str) -> Result<(), StoreError> {
        let problem = crate::shortened(problem, 300);
        let problem = problem.as_ref();
        sqlx::query("UPDATE addons SET problem = ? WHERE name = ? AND problem != ?")
            .bind(problem)
            .bind(name)
            .bind(problem)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Forgets an add-on: its grants, settings and notes go with it.
    pub async fn remove_addon(&self, name: &str) -> Result<bool, StoreError> {
        let r = sqlx::query("DELETE FROM addons WHERE name = ?")
            .bind(name)
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected() > 0)
    }

    /// Starts an add-on afresh, as when another author's takes its place
    /// (S5): off, nothing granted, and none of the old one's settings or
    /// notes (the board's or members').
    pub async fn start_addon_afresh(&self, name: &str) -> Result<(), StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        for sql in [
            "DELETE FROM addon_settings WHERE addon = ?",
            "DELETE FROM addon_notes WHERE addon = ?",
            "DELETE FROM addon_member_notes WHERE addon = ?",
        ] {
            sqlx::query(sql).bind(name).execute(&mut *tx).await?;
        }
        sqlx::query("UPDATE addons SET granted = '', enabled = 0, problem = '' WHERE name = ?")
            .bind(name)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// The settings the admin changed (the rest keep their defaults).
    pub async fn addon_settings(&self, name: &str) -> Result<BTreeMap<String, String>, StoreError> {
        let rows = sqlx::query("SELECT key, value FROM addon_settings WHERE addon = ?")
            .bind(name)
            .fetch_all(&self.pool)
            .await?;
        Ok(rows.iter().map(|r| (r.get("key"), r.get("value"))).collect())
    }

    pub async fn set_addon_setting(&self, name: &str, key: &str, value: &str) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO addon_settings (addon, key, value) VALUES (?, ?, ?)
             ON CONFLICT (addon, key) DO UPDATE SET value = excluded.value",
        )
        .bind(name)
        .bind(key)
        .bind(value)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// An add-on's note: the board's (`user` none) or a member's.
    pub async fn addon_note(
        &self,
        name: &str,
        user: Option<i64>,
        key: &str,
    ) -> Result<Option<String>, StoreError> {
        Ok(match user {
            None => {
                sqlx::query_scalar("SELECT value FROM addon_notes WHERE addon = ? AND key = ?")
                    .bind(name)
                    .bind(key)
                    .fetch_optional(&self.pool)
                    .await?
            }
            Some(u) => {
                sqlx::query_scalar(
                    "SELECT value FROM addon_member_notes WHERE addon = ? AND user_id = ? AND key = ?",
                )
                .bind(name)
                .bind(u)
                .bind(key)
                .fetch_optional(&self.pool)
                .await?
            }
        })
    }

    /// Writes a note; a member's needs the member to be there.
    /// How many bytes an add-on's notes take, keys and values, for the
    /// board and for members.
    pub async fn addon_notes_size(&self, name: &str) -> Result<i64, StoreError> {
        let n: i64 = sqlx::query_scalar(
            "SELECT (SELECT COALESCE(SUM(length(CAST(key AS BLOB)) + length(CAST(value AS BLOB))), 0)
                     FROM addon_notes WHERE addon = ?1)
                  + (SELECT COALESCE(SUM(length(CAST(key AS BLOB)) + length(CAST(value AS BLOB))), 0)
                     FROM addon_member_notes WHERE addon = ?1)",
        )
        .bind(name)
        .fetch_one(&self.pool)
        .await?;
        Ok(n)
    }

    pub async fn set_addon_note(
        &self,
        name: &str,
        user: Option<i64>,
        key: &str,
        value: &str,
    ) -> Result<(), StoreError> {
        match user {
            None => {
                sqlx::query(
                    "INSERT INTO addon_notes (addon, key, value) VALUES (?, ?, ?)
                     ON CONFLICT (addon, key) DO UPDATE SET value = excluded.value",
                )
                .bind(name)
                .bind(key)
                .bind(value)
                .execute(&self.pool)
                .await?;
            }
            Some(u) => {
                sqlx::query(
                    "INSERT INTO addon_member_notes (addon, user_id, key, value)
                     SELECT ?1, id, ?3, ?4 FROM users WHERE id = ?2
                     ON CONFLICT (addon, user_id, key) DO UPDATE SET value = excluded.value",
                )
                .bind(name)
                .bind(u)
                .bind(key)
                .bind(value)
                .execute(&self.pool)
                .await?;
            }
        }
        Ok(())
    }

    pub async fn delete_addon_note(
        &self,
        name: &str,
        user: Option<i64>,
        key: &str,
    ) -> Result<(), StoreError> {
        match user {
            None => {
                sqlx::query("DELETE FROM addon_notes WHERE addon = ? AND key = ?")
                    .bind(name)
                    .bind(key)
                    .execute(&self.pool)
                    .await?;
            }
            Some(u) => {
                sqlx::query("DELETE FROM addon_member_notes WHERE addon = ? AND user_id = ? AND key = ?")
                    .bind(name)
                    .bind(u)
                    .bind(key)
                    .execute(&self.pool)
                    .await?;
            }
        }
        Ok(())
    }

    /// The board's note keys starting with `prefix`, in order (at most
    /// 1000).
    pub async fn addon_note_keys(&self, name: &str, prefix: &str) -> Result<Vec<String>, StoreError> {
        Ok(sqlx::query_scalar(
            "SELECT key FROM addon_notes WHERE addon = ? AND substr(key, 1, length(?2)) = ?2
             ORDER BY key LIMIT 1000",
        )
        .bind(name)
        .bind(prefix)
        .fetch_all(&self.pool)
        .await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn install_grant_settings_and_notes() {
        let d = tempfile::tempdir().expect("dir");
        let s = Store::open(&d.path().join("board.db")).await.expect("open");
        let ann = s.create_user("Ann", "a good password", false).await.expect("ann");
        s.note_addon("trivia", "0.1.0", 10).await.expect("note");
        let t = s.addon("trivia").await.expect("read").expect("row");
        assert_eq!((t.enabled, t.granted.len(), t.installed), (false, 0, 10));

        assert!(
            s.set_addon_granted("trivia", &["ui".into(), "users.credits".into()])
                .await
                .expect("grant")
        );
        assert!(s.set_addon_enabled("trivia", true).await.expect("on"));
        s.set_addon_setting("trivia", "seconds", "15")
            .await
            .expect("setting");
        s.note_addon("trivia", "0.2.0", 20).await.expect("again");
        let t = s.addon("trivia").await.expect("read").expect("row");
        assert_eq!(t.version, "0.2.0");
        assert!(t.enabled, "a new version keeps the switch");
        assert_eq!(t.granted, vec!["ui", "users.credits"]);
        assert_eq!(
            s.addon_settings("trivia").await.expect("settings")["seconds"],
            "15"
        );

        s.set_addon_note("trivia", None, "round", "3")
            .await
            .expect("note");
        s.set_addon_note("trivia", None, "score:ann", "40")
            .await
            .expect("note");
        s.set_addon_note("trivia", Some(ann.id), "best", "40")
            .await
            .expect("note");
        s.set_addon_note("trivia", Some(9999), "best", "1")
            .await
            .expect("nobody");
        assert_eq!(
            s.addon_note("trivia", Some(9999), "best").await.expect("read"),
            None
        );
        assert_eq!(
            s.addon_note_keys("trivia", "score:").await.expect("keys"),
            vec!["score:ann"]
        );
        assert_eq!(
            s.addon_note("trivia", Some(ann.id), "best")
                .await
                .expect("read")
                .as_deref(),
            Some("40")
        );
        s.delete_addon_note("trivia", None, "round")
            .await
            .expect("delete");
        assert_eq!(s.addon_note("trivia", None, "round").await.expect("read"), None);

        assert!(s.remove_addon("trivia").await.expect("remove"));
        assert!(s.addon_settings("trivia").await.expect("settings").is_empty());
        assert_eq!(
            s.addon_note("trivia", Some(ann.id), "best").await.expect("read"),
            None
        );
    }
}
