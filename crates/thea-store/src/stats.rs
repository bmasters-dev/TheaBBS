//! What the admin's statistics are made from (D-60): every download,
//! picture view and stretch of streaming the board has charged, with who,
//! which file and when. Counting (once per member, file and day) is done
//! by the member, which knows the board's time zone.

use crate::{Store, StoreError};

/// What a row records.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Use {
    View,
    Stream,
    /// A song played in the music bar (D-103).
    Music,
    Download,
}

/// One charge: a download (possibly unfinished), a picture view, or bytes
/// streamed.
#[derive(Debug, Clone)]
pub struct UseRow {
    pub user: Option<i64>,
    /// None once the account is gone.
    pub username: Option<String>,
    pub file: Option<i64>,
    /// None once the file is gone.
    pub file_name: Option<String>,
    pub library: Option<String>,
    pub at: i64,
    pub kind: Use,
    /// Bytes downloaded or streamed; 0 for a view.
    pub bytes: i64,
    /// A download whose last byte arrived.
    pub whole: bool,
}

/// Which rows to read.
#[derive(Debug, Clone, Copy, Default)]
pub struct UseFilter {
    /// Only rows at or after this time.
    pub since: i64,
    pub user: Option<i64>,
    pub file: Option<i64>,
}

type Raw = (
    Option<i64>,
    Option<String>,
    Option<i64>,
    Option<String>,
    Option<String>,
    i64,
    String,
    i64,
    i64,
);

impl Store {
    /// Every charge matching `filter`, oldest first. Upload credits (stored
    /// as downloads of negative size) are left out.
    pub async fn file_use(&self, filter: UseFilter) -> Result<Vec<UseRow>, StoreError> {
        let rows: Vec<Raw> = sqlx::query_as(
            "SELECT d.user_id, u.username, d.file_id, f.name, l.name, d.at, 'download', d.bytes, d.whole
             FROM file_downloads d
             LEFT JOIN users u ON u.id = d.user_id
             LEFT JOIN files f ON f.id = d.file_id
             LEFT JOIN libraries l ON l.id = f.library_id
             WHERE d.at >= ?1 AND d.bytes >= 0
               AND (?2 IS NULL OR d.user_id = ?2) AND (?3 IS NULL OR d.file_id = ?3)
             UNION ALL
             SELECT m.user_id, u.username, m.file_id, f.name, l.name, m.at, m.kind,
                    CASE WHEN m.kind IN ('stream', 'music') THEN m.amount ELSE 0 END, 0
             FROM media_charges m
             LEFT JOIN users u ON u.id = m.user_id
             LEFT JOIN files f ON f.id = m.file_id
             LEFT JOIN libraries l ON l.id = f.library_id
             WHERE m.at >= ?1
               AND (?2 IS NULL OR m.user_id = ?2) AND (?3 IS NULL OR m.file_id = ?3)
             ORDER BY 6",
        )
        .bind(filter.since)
        .bind(filter.user)
        .bind(filter.file)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(
                |(user, username, file, file_name, library, at, kind, bytes, whole)| {
                    let kind = match kind.as_str() {
                        "view" => Use::View,
                        "stream" => Use::Stream,
                        "music" => Use::Music,
                        "download" => Use::Download,
                        _ => return None,
                    };
                    Some(UseRow {
                        user,
                        username,
                        file,
                        file_name,
                        library,
                        at,
                        kind,
                        bytes,
                        whole: whole != 0,
                    })
                },
            )
            .collect())
    }
}
