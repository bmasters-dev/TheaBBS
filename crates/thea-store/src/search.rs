//! Search (plan-m5.md 5.6, content.md §7): forum messages and files
//! through SQLite's full-text search (FTS5), members by their profile.
//! What the member may see is decided by the board; these take the lists
//! of what is open to them.

use crate::files::{FileRow, file_row};
use crate::{Store, StoreError};
use sqlx::Row;

/// The most words of a search that count.
pub const MAX_TERMS: usize = 8;

/// A search's words as an FTS5 query: every word must be there, the last
/// one may be the start of a word. Only letters and digits count, so
/// nothing a member types is taken as FTS5's own syntax. `None` when no
/// word is left.
pub fn fts_query(words: &str) -> Option<String> {
    let terms = terms(words);
    let last = terms.len().checked_sub(1)?;
    let quoted: Vec<String> = terms
        .iter()
        .enumerate()
        .map(|(i, t)| {
            if i == last {
                format!("\"{t}\"*")
            } else {
                format!("\"{t}\"")
            }
        })
        .collect();
    Some(quoted.join(" "))
}

/// The words of a search, lower case, letters and digits only.
pub fn terms(words: &str) -> Vec<String> {
    words
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(MAX_TERMS)
        .map(str::to_lowercase)
        .collect()
}

/// The plain text of a message body, for the index.
pub(crate) fn body_text(body: &[u8]) -> String {
    thea_rtext::Doc::from_cbor(body)
        .map(|d| thea_rtext::plain(&d))
        .unwrap_or_default()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageFound {
    pub id: i64,
    pub topic_id: i64,
    pub topic: String,
    pub forum_id: i64,
    pub forum: String,
    pub author: Option<String>,
    pub at: i64,
    pub snippet: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FileFound {
    pub file: FileRow,
    pub library: String,
    pub snippet: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberFound {
    pub id: i64,
    pub username: String,
    pub location: String,
    pub about: String,
    pub since: i64,
    pub last_visit: Option<i64>,
    pub visits: i64,
    /// The profile fields this searcher may see, filled in: (label, value).
    pub fields: Vec<(String, String)>,
    /// Hidden by reports: for a searcher who may not see it, nothing of
    /// the profile is filled in, and none of it was searched.
    pub hidden: bool,
}

fn json_ids(ids: &[i64]) -> String {
    let list: Vec<String> = ids.iter().map(i64::to_string).collect();
    format!("[{}]", list.join(","))
}

impl Store {
    /// Puts messages the index lacks into it, and takes out those that
    /// are gone; returns how many were added. Run when the board opens.
    pub async fn index_messages(&self) -> Result<usize, StoreError> {
        sqlx::query(
            "DELETE FROM messages_fts WHERE rowid NOT IN (SELECT id FROM messages WHERE deleted = 0)",
        )
        .execute(&self.pool)
        .await?;
        let rows = sqlx::query(
            "SELECT m.id, t.title, m.body FROM messages m JOIN topics t ON t.id = m.topic_id
             WHERE m.deleted = 0 AND m.id NOT IN (SELECT rowid FROM messages_fts)",
        )
        .fetch_all(&self.pool)
        .await?;
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        for r in &rows {
            let body: Vec<u8> = r.get("body");
            sqlx::query("INSERT INTO messages_fts (rowid, title, body) VALUES (?, ?, ?)")
                .bind(r.get::<i64, _>("id"))
                .bind(r.get::<String, _>("title"))
                .bind(body_text(&body))
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(rows.len())
    }

    /// Empties the message index, as on a board from before search: for
    /// tests of [`Store::index_messages`].
    #[doc(hidden)]
    pub async fn empty_message_index_for_tests(&self) -> Result<(), StoreError> {
        sqlx::query("DELETE FROM messages_fts")
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Messages with all of `words`, in the forums given, best first.
    pub async fn search_messages(
        &self,
        words: &str,
        forums: &[i64],
        limit: usize,
    ) -> Result<Vec<MessageFound>, StoreError> {
        let Some(query) = fts_query(words) else {
            return Ok(Vec::new());
        };
        let rows = sqlx::query(
            "SELECT m.id, m.topic_id, t.title AS topic, t.forum_id, c.title AS forum,
                    u.username AS author, m.created_at,
                    snippet(messages_fts, 1, '', '', '…', 16) AS snippet
             FROM messages_fts
             JOIN messages m ON m.id = messages_fts.rowid
             JOIN topics t ON t.id = m.topic_id
             JOIN forums c ON c.id = t.forum_id
             LEFT JOIN users u ON u.id = m.author_id
             WHERE messages_fts MATCH ?1 AND m.deleted = 0
               AND t.forum_id IN (SELECT value FROM json_each(?2))
             ORDER BY rank LIMIT ?3",
        )
        .bind(query)
        .bind(json_ids(forums))
        .bind(i64::try_from(limit).unwrap_or(i64::MAX))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|r| MessageFound {
                id: r.get("id"),
                topic_id: r.get("topic_id"),
                topic: r.get("topic"),
                forum_id: r.get("forum_id"),
                forum: r.get("forum"),
                author: r.get("author"),
                at: r.get("created_at"),
                snippet: r.get("snippet"),
            })
            .collect())
    }

    /// Files with all of `words` in their name, title or description:
    /// approved ones in `approved_in`, waiting ones in `pending_in`, and
    /// `own` uploads wherever they can be seen at all. Missing files are
    /// left out.
    pub async fn search_files(
        &self,
        words: &str,
        approved_in: &[i64],
        pending_in: &[i64],
        own: i64,
        limit: usize,
    ) -> Result<Vec<FileFound>, StoreError> {
        let Some(query) = fts_query(words) else {
            return Ok(Vec::new());
        };
        let rows = sqlx::query(
            "SELECT f.*, COALESCE(u.username, CASE WHEN f.uploader_former = 1 THEN 'a former member' END) AS uploader, l.title AS library_title,
                    snippet(files_fts, 2, '', '', '…', 16) AS snippet
             FROM files_fts
             JOIN files f ON f.id = files_fts.rowid
             JOIN libraries l ON l.id = f.library_id
             LEFT JOIN users u ON u.id = f.uploaded_by
             WHERE files_fts MATCH ?1 AND f.missing = 0
               AND f.library_id IN (SELECT value FROM json_each(?2))
               AND (f.status = 'approved' OR f.uploaded_by = ?4
                    OR f.library_id IN (SELECT value FROM json_each(?3)))
             ORDER BY rank LIMIT ?5",
        )
        .bind(query)
        .bind(json_ids(approved_in))
        .bind(json_ids(pending_in))
        .bind(own)
        .bind(i64::try_from(limit).unwrap_or(i64::MAX))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|r| FileFound {
                file: file_row(r),
                library: r.get("library_title"),
                snippet: r.get("snippet"),
            })
            .collect())
    }

    /// Active members with every one of `words` in their handle, location
    /// or about line; handles first, then by name.
    pub async fn search_members(&self, words: &str, limit: usize) -> Result<Vec<MemberFound>, StoreError> {
        self.search_members_with(words, limit, &[], false).await
    }

    /// The same, also searching (and showing) the profile fields in
    /// `fields`, (key, label), the ones this searcher may see.
    pub async fn search_members_with(
        &self,
        words: &str,
        limit: usize,
        fields: &[(String, String)],
        sees_hidden: bool,
    ) -> Result<Vec<MemberFound>, StoreError> {
        let terms = terms(words);
        if terms.is_empty() {
            return Ok(Vec::new());
        }
        let rows = sqlx::query(
            "SELECT id, username, location, about, created_at, last_visit_at, visits FROM users
             WHERE status = 'active' AND awaiting_approval = 0 ORDER BY username_key",
        )
        .fetch_all(&self.pool)
        .await?;
        let keys: Vec<String> = fields.iter().map(|(k, _)| k.clone()).collect();
        let values = self.field_values(&keys).await?;
        let hidden = self.hidden(crate::moderation::What::Profile).await?;
        let mut found: Vec<(bool, MemberFound)> = Vec::new();
        for r in &rows {
            let id: i64 = r.get("id");
            let mut m = MemberFound {
                id,
                username: r.get("username"),
                location: r.get::<Option<String>, _>("location").unwrap_or_default(),
                about: r
                    .get::<Option<String>, _>("about")
                    .unwrap_or_default()
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .to_string(),
                since: r.get("created_at"),
                last_visit: r.get("last_visit_at"),
                visits: r.get("visits"),
                fields: {
                    fields
                        .iter()
                        .filter_map(|(k, label)| {
                            values
                                .iter()
                                .find(|(u, key, _)| *u == id && key == k)
                                .map(|(_, _, v)| (label.clone(), v.clone()))
                        })
                        .collect()
                },
                hidden: hidden.contains(&id),
            };
            if m.hidden && !sees_hidden {
                m.location.clear();
                m.about.clear();
                m.fields.clear();
            }
            let mut rest = format!("{} {}", m.location, m.about);
            for (_, v) in &m.fields {
                rest.push(' ');
                rest.push_str(v);
            }
            let (username, rest) = (m.username.to_lowercase(), rest.to_lowercase());
            if terms.iter().all(|t| username.contains(t) || rest.contains(t)) {
                let by_username = terms.iter().all(|t| username.contains(t));
                found.push((by_username, m));
            }
        }
        // Stable: handles that match come first, each part by name.
        found.sort_by_key(|(by_username, _)| !*by_username);
        Ok(found.into_iter().take(limit).map(|(_, m)| m).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn searches_become_safe_fts_queries() {
        assert_eq!(
            fts_query("Sunset  photos").as_deref(),
            Some("\"sunset\" \"photos\"*")
        );
        // FTS5's own syntax is just more separators.
        assert_eq!(
            fts_query("name:x OR \"y\" NEAR(z) -w*").as_deref(),
            Some("\"name\" \"x\" \"or\" \"y\" \"near\" \"z\" \"w\"*")
        );
        assert_eq!(fts_query("  ;;  "), None);
        assert_eq!(
            fts_query("Ünïcode café").as_deref(),
            Some("\"ünïcode\" \"café\"*")
        );
        assert_eq!(terms("a b c d e f g h i j").len(), MAX_TERMS);
    }
}
