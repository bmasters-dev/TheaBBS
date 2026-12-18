//! File libraries (data-model.md §3.7, M5 step 5.1): libraries, the files
//! in them, who downloaded what, and what each member has seen. The bytes
//! live in each library's folder; the store keeps the records. Who may see
//! or download is the server's business (permissions at library scope).

use crate::forums::{MAX_TITLE, check_title, valid_forum_name};
use crate::{Store, StoreError, now};
use sqlx::Row;
use sqlx::sqlite::SqliteRow;

/// A query over files with the uploader's handle: the shared start plus
/// the rest, still a literal.
macro_rules! file_select {
    ($rest:literal) => {
        concat!(
            "SELECT f.*, COALESCE(u.username, CASE WHEN f.uploader_former = 1 THEN 'a former member' END) AS uploader, \
             (SELECT 1.0 * sum(stars * stars) / sum(stars) FROM file_ratings WHERE file_id = f.id) AS rating, \
             (SELECT count(*) FROM file_ratings WHERE file_id = f.id) AS ratings \
             FROM files f LEFT JOIN users u ON u.id = f.uploaded_by ",
            $rest
        )
    };
}

/// The longest file name, in bytes, as most file systems allow.
pub const MAX_FILE_NAME: usize = 255;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Library {
    pub id: i64,
    pub forum_id: i64,
    /// The short name screens and the admin tool use.
    pub name: String,
    pub title: String,
    pub description: String,
    /// The folder, as the admin gave it (relative ones are under the board
    /// folder).
    pub path: String,
    /// Members may upload into it.
    pub writable: bool,
    /// Members' uploads wait for a moderator (D-61, D-62).
    pub moderated: bool,
    pub sort_order: i64,
    /// How it shows at first: a list, or a gallery (D-54).
    pub view: View,
    /// Credits per download for files without their own price (Q7).
    pub price: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Details,
    Thumbnails,
}

impl View {
    pub fn word(self) -> &'static str {
        match self {
            View::Details => "details",
            View::Thumbnails => "thumbnails",
        }
    }

    pub fn from_word(w: &str) -> Option<View> {
        match w {
            "details" | "list" => Some(View::Details),
            "thumbnails" | "gallery" => Some(View::Thumbnails),
            _ => None,
        }
    }
}

/// What a file is, for galleries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Media {
    Picture,
    Video,
    /// Music (D-103), kept in `files.music`.
    Music,
}

impl Media {
    fn word(self) -> &'static str {
        match self {
            Media::Picture => "picture",
            Media::Video => "video",
            Media::Music => "music",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileStatus {
    /// Waiting for the admin (shown with a "new" mark).
    Pending,
    Approved,
}

impl FileStatus {
    fn word(self) -> &'static str {
        match self {
            FileStatus::Pending => "pending",
            FileStatus::Approved => "approved",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FileRow {
    pub id: i64,
    pub library_id: i64,
    pub name: String,
    pub title: String,
    /// Rich text in CBOR, or empty.
    pub description: Vec<u8>,
    pub size: i64,
    /// BLAKE3 of the bytes.
    pub hash: Vec<u8>,
    /// The file's own date (modified), Unix seconds.
    pub file_date: i64,
    pub uploaded_at: i64,
    pub uploaded_by: Option<i64>,
    /// The uploader's handle, while the account exists.
    pub uploader: Option<String>,
    pub status: FileStatus,
    pub download_count: i64,
    pub thumbnail: Option<Vec<u8>>,
    pub listing: Option<Vec<u8>>,
    /// The bytes are no longer in the folder.
    pub missing: bool,
    pub media: Option<Media>,
    /// The hash of the large copy pictures are viewed in.
    pub preview: Option<Vec<u8>>,
    /// A video's length in seconds.
    pub duration: Option<f64>,
    /// The thumbnail's "looks like" fingerprint, once worked out (D-61).
    pub look: Option<i64>,
    /// Credits per download; 0 takes the library's price (Q7).
    pub price: i64,
    /// Its star rating, if anyone rated it (D-105): the average with each
    /// rating weighted by its own stars, so a 1-star counts a fifth of a
    /// 5-star and a few 1-star "bandits" can't drag a liked file down.
    pub rating: Option<f64>,
    /// How many members rated it.
    pub ratings: i64,
}

/// The fewest and most stars a rating gives (D-105).
pub const STARS: std::ops::RangeInclusive<u8> = 1..=5;

/// A file to record.
#[derive(Debug, Clone)]
pub struct NewFile<'a> {
    pub library: i64,
    pub name: &'a str,
    pub title: &'a str,
    pub description: &'a [u8],
    /// The description as plain text, for search.
    pub description_text: &'a str,
    pub size: i64,
    pub hash: [u8; 32],
    pub file_date: i64,
    pub uploaded_by: Option<i64>,
    pub status: FileStatus,
}

/// Why a file name can't be used, if it can't: no folders, no `..`, no
/// control characters, not empty and not too long (protocol.md §11).
pub fn file_name_problem(name: &str) -> Option<&'static str> {
    if name.is_empty() || name.trim().is_empty() {
        Some("an empty name")
    } else if name.len() > MAX_FILE_NAME {
        Some("a name longer than 255 bytes")
    } else if name.contains(['/', '\\']) {
        Some("a name with / or \\ in it")
    } else if name == "." || name == ".." || name.starts_with("..") {
        Some("a name starting with ..")
    } else if name.chars().any(char::is_control) {
        Some("a name with control characters")
    } else if name.starts_with(' ') || name.ends_with(' ') || name.ends_with('.') {
        Some("a name starting or ending with a space, or ending with a dot")
    } else {
        None
    }
}

impl Store {
    // ----- libraries -----------------------------------------------------

    pub async fn create_library(
        &self,
        forum: i64,
        name: &str,
        title: &str,
        path: &str,
        writable: bool,
    ) -> Result<Library, StoreError> {
        if !valid_forum_name(name) {
            return Err(refused(format!(
                "{name:?} is not a library name: up to 32 letters, digits, _ and -"
            )));
        }
        let title = check_title(title)?;
        if path.trim().is_empty() {
            return Err(refused("a library needs a folder"));
        }
        let order: i64 = sqlx::query_scalar("SELECT ifnull(max(sort_order), 0) + 10 FROM libraries")
            .fetch_one(&self.pool)
            .await?;
        sqlx::query(
            "INSERT INTO libraries (forum_id, name, title, path, writable, sort_order) VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(forum)
        .bind(name)
        .bind(&title)
        .bind(path)
        .bind(writable)
        .bind(order)
        .execute(&self.pool)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(d) if d.is_unique_violation() => {
                refused(format!("there is already a library called {name:?}"))
            }
            sqlx::Error::Database(d) if d.is_foreign_key_violation() => refused("there is no such forum"),
            other => StoreError::Db(other),
        })?;
        // Open Files windows show the change (#73).
        self.bump_accounts_version().await?;
        self.library_by_name(name)
            .await?
            .ok_or_else(|| refused("the library vanished"))
    }

    /// Libraries in the admin's order: all, or one forum's.
    pub async fn libraries(&self, forum: Option<i64>) -> Result<Vec<Library>, StoreError> {
        let rows =
            sqlx::query("SELECT * FROM libraries WHERE ?1 IS NULL OR forum_id = ?1 ORDER BY sort_order, id")
                .bind(forum)
                .fetch_all(&self.pool)
                .await?;
        Ok(rows.iter().map(library_row).collect())
    }

    pub async fn library(&self, id: i64) -> Result<Option<Library>, StoreError> {
        let row = sqlx::query("SELECT * FROM libraries WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.as_ref().map(library_row))
    }

    pub async fn library_by_name(&self, name: &str) -> Result<Option<Library>, StoreError> {
        let row = sqlx::query("SELECT * FROM libraries WHERE name = ?")
            .bind(name)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.as_ref().map(library_row))
    }

    /// Changes what is given of a library's title, description, folder and
    /// whether members may upload.
    pub async fn set_library(
        &self,
        id: i64,
        title: Option<&str>,
        description: Option<&str>,
        path: Option<&str>,
        writable: Option<bool>,
    ) -> Result<(), StoreError> {
        let title = title.map(check_title).transpose()?;
        if path.is_some_and(|p| p.trim().is_empty()) {
            return Err(refused("a library needs a folder"));
        }
        let done = sqlx::query(
            "UPDATE libraries SET title = ifnull(?, title), description = ifnull(?, description),
             path = ifnull(?, path), writable = ifnull(?, writable) WHERE id = ?",
        )
        .bind(title)
        .bind(description)
        .bind(path)
        .bind(writable)
        .bind(id)
        .execute(&self.pool)
        .await?;
        if done.rows_affected() == 0 {
            return Err(refused("there is no such library"));
        }
        // Open Files windows show the change (#73).
        self.bump_accounts_version().await?;
        Ok(())
    }

    /// Sets how a library shows at first.
    pub async fn set_library_view(&self, id: i64, view: View) -> Result<(), StoreError> {
        sqlx::query("UPDATE libraries SET view = ? WHERE id = ?")
            .bind(view.word())
            .bind(id)
            .execute(&self.pool)
            .await?;
        // Open Files windows show the change (#73).
        self.bump_accounts_version().await?;
        Ok(())
    }

    /// Moves a library to another forum (the guide test's A1): its files,
    /// titles, counts, ratings and its own permissions go with it; the
    /// permissions it leaves unset now follow the new forum.
    pub async fn set_library_forum(&self, id: i64, forum: i64) -> Result<(), StoreError> {
        let known: Option<i64> = sqlx::query_scalar("SELECT id FROM forums WHERE id = ?")
            .bind(forum)
            .fetch_optional(&self.pool)
            .await?;
        if known.is_none() {
            return Err(refused("there is no such forum"));
        }
        let done = sqlx::query("UPDATE libraries SET forum_id = ? WHERE id = ?")
            .bind(forum)
            .bind(id)
            .execute(&self.pool)
            .await?;
        if done.rows_affected() == 0 {
            return Err(refused("there is no such library"));
        }
        // Open Files windows show the change (#73).
        self.bump_accounts_version().await?;
        Ok(())
    }

    /// Whether members' uploads into a library wait for a moderator (D-62).
    pub async fn set_library_moderated(&self, id: i64, moderated: bool) -> Result<(), StoreError> {
        let done = sqlx::query("UPDATE libraries SET moderated = ? WHERE id = ?")
            .bind(moderated)
            .bind(id)
            .execute(&self.pool)
            .await?;
        if done.rows_affected() == 0 {
            return Err(refused("there is no such library"));
        }
        // Open Files windows show the change (#73).
        self.bump_accounts_version().await?;
        Ok(())
    }

    /// A library's price per download in credits (Q7).
    pub async fn set_library_price(&self, id: i64, price: i64) -> Result<(), StoreError> {
        if price < 0 {
            return Err(refused("a price cannot be below 0"));
        }
        let done = sqlx::query("UPDATE libraries SET price = ? WHERE id = ?")
            .bind(price)
            .bind(id)
            .execute(&self.pool)
            .await?;
        if done.rows_affected() == 0 {
            return Err(refused("there is no such library"));
        }
        // Open Files windows show the change (#73).
        self.bump_accounts_version().await?;
        Ok(())
    }

    /// Who a file counts as uploaded by (a file found on disk has nobody):
    /// they earn its upload credit and credit shares, and never pay for it.
    pub async fn set_uploader(&self, id: i64, user: Option<i64>) -> Result<(), StoreError> {
        let done = sqlx::query("UPDATE files SET uploaded_by = ?, uploader_former = 0 WHERE id = ?")
            .bind(user)
            .bind(id)
            .execute(&self.pool)
            .await?;
        if done.rows_affected() == 0 {
            return Err(refused("there is no such file"));
        }
        Ok(())
    }

    /// A file's own price in credits; 0 takes its library's (Q7).
    pub async fn set_file_price(&self, id: i64, price: i64) -> Result<(), StoreError> {
        if price < 0 {
            return Err(refused("a price cannot be below 0"));
        }
        let done = sqlx::query("UPDATE files SET price = ? WHERE id = ?")
            .bind(price)
            .bind(id)
            .execute(&self.pool)
            .await?;
        if done.rows_affected() == 0 {
            return Err(refused("there is no such file"));
        }
        Ok(())
    }

    /// Forgets a library and its file records; the folder is not touched.
    pub async fn remove_library(&self, id: i64) -> Result<(), StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        sqlx::query("DELETE FROM files_fts WHERE rowid IN (SELECT id FROM files WHERE library_id = ?)")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM permissions WHERE scope = 'library' AND scope_id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        let done = sqlx::query("DELETE FROM libraries WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        if done.rows_affected() == 0 {
            return Err(refused("there is no such library"));
        }
        tx.commit().await?;
        // Open Files windows show the change (#73).
        self.bump_accounts_version().await?;
        Ok(())
    }

    // ----- files ---------------------------------------------------------

    /// Records a file. Its name must be new in its library.
    pub async fn add_file(&self, f: &NewFile<'_>) -> Result<FileRow, StoreError> {
        if let Some(why) = file_name_problem(f.name) {
            return Err(refused(format!("{:?} has {why}", f.name)));
        }
        if f.title.chars().count() > MAX_TITLE {
            return Err(refused(format!("a title has at most {MAX_TITLE} characters")));
        }
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO files (library_id, name, title, description, size, hash, file_date, uploaded_at,
             uploaded_by, status) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
        )
        .bind(f.library)
        .bind(f.name)
        .bind(f.title)
        .bind(f.description)
        .bind(f.size)
        .bind(&f.hash[..])
        .bind(f.file_date)
        .bind(now())
        .bind(f.uploaded_by)
        .bind(f.status.word())
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(d) if d.is_unique_violation() => refused(format!(
                "there is already a file called {:?} in that library",
                f.name
            )),
            sqlx::Error::Database(d) if d.is_foreign_key_violation() => refused("there is no such library"),
            other => StoreError::Db(other),
        })?;
        sqlx::query("INSERT INTO files_fts (rowid, name, title, body) VALUES (?, ?, ?, ?)")
            .bind(id)
            .bind(f.name)
            .bind(f.title)
            .bind(f.description_text)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        self.file(id).await?.ok_or_else(|| refused("the file vanished"))
    }

    /// A library's files by name. Pending ones only with `pending`, or
    /// those `own` uploaded.
    pub async fn files(
        &self,
        library: i64,
        pending: bool,
        own: Option<i64>,
    ) -> Result<Vec<FileRow>, StoreError> {
        let rows = sqlx::query(file_select!(
            "WHERE f.library_id = ? AND (f.status = 'approved' OR ? OR f.uploaded_by = ?)
             ORDER BY f.name COLLATE NOCASE"
        ))
        .bind(library)
        .bind(pending)
        .bind(own)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.iter().map(file_row).collect())
    }

    pub async fn file(&self, id: i64) -> Result<Option<FileRow>, StoreError> {
        let row = sqlx::query(file_select!("WHERE f.id = ?"))
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.as_ref().map(file_row))
    }

    pub async fn file_by_name(&self, library: i64, name: &str) -> Result<Option<FileRow>, StoreError> {
        let row = sqlx::query(file_select!("WHERE f.library_id = ? AND f.name = ?"))
            .bind(library)
            .bind(name)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.as_ref().map(file_row))
    }

    /// A file anywhere on the board with these bytes (to refuse duplicate
    /// uploads).
    pub async fn file_with_hash(&self, hash: &[u8; 32]) -> Result<Option<FileRow>, StoreError> {
        let row = sqlx::query(file_select!("WHERE f.hash = ? ORDER BY f.id LIMIT 1"))
            .bind(&hash[..])
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.as_ref().map(file_row))
    }

    /// Marks a file's bytes as gone from the folder, or back.
    pub async fn set_file_missing(&self, id: i64, missing: bool) -> Result<(), StoreError> {
        sqlx::query("UPDATE files SET missing = ? WHERE id = ?")
            .bind(missing)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Notes new bytes for a file already recorded (it changed on disk).
    pub async fn set_file_bytes(
        &self,
        id: i64,
        size: i64,
        hash: &[u8; 32],
        file_date: i64,
    ) -> Result<(), StoreError> {
        sqlx::query("UPDATE files SET size = ?, hash = ?, file_date = ?, missing = 0 WHERE id = ?")
            .bind(size)
            .bind(&hash[..])
            .bind(file_date)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Approves a pending file (D-61). Returns whether it was pending. A
    /// moderator's `bonus` (bytes) goes to the uploader as download
    /// allowance at once (a negative charge); `letter` (subject, rich-text
    /// body) waits for the uploader as system mail. Running boards hear of
    /// it.
    pub async fn approve_file(
        &self,
        id: i64,
        bonus: i64,
        letter: Option<(&str, &[u8])>,
    ) -> Result<bool, StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let done = sqlx::query("UPDATE files SET status = 'approved' WHERE id = ? AND status = 'pending'")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        if done.rows_affected() != 1 {
            return Ok(false);
        }
        if bonus > 0 {
            sqlx::query(
                "INSERT INTO file_downloads (file_id, user_id, at, bytes)
                 SELECT id, uploaded_by, ?, -? FROM files WHERE id = ? AND uploaded_by IS NOT NULL",
            )
            .bind(now())
            .bind(bonus)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        }
        if let Some((subject, body)) = letter {
            letter_to_uploader(&mut tx, id, subject, body).await?;
        }
        crate::templates::bump(&mut tx).await?;
        tx.commit().await?;
        Ok(true)
    }

    /// Turns down a pending upload (D-61): forgets its record and leaves
    /// the uploader `letter`. The bytes on disk are the member's to remove.
    /// Returns whether it was pending.
    pub async fn reject_file(&self, id: i64, letter: Option<(&str, &[u8])>) -> Result<bool, StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let status: Option<String> = sqlx::query_scalar("SELECT status FROM files WHERE id = ?")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
        if status.as_deref() != Some("pending") {
            return Ok(false);
        }
        if let Some((subject, body)) = letter {
            letter_to_uploader(&mut tx, id, subject, body).await?;
        }
        sqlx::query("DELETE FROM files_fts WHERE rowid = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM files WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        crate::templates::bump(&mut tx).await?;
        tx.commit().await?;
        Ok(true)
    }

    /// Credit for a finished download of an approved file (D-61): the
    /// uploader earns `percent` of its size, once per downloading member,
    /// for at most `cap` members. Nothing for the uploader's own downloads,
    /// for members still waiting for approval, or for files the admin put
    /// in the folder. Returns the uploader and the bytes credited.
    pub async fn earn_credit(
        &self,
        file: i64,
        downloader: i64,
        percent: u32,
        cap: u32,
    ) -> Result<Option<(i64, i64)>, StoreError> {
        if percent == 0 || cap == 0 {
            return Ok(None);
        }
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let row: Option<(Option<i64>, i64, String)> =
            sqlx::query_as("SELECT uploaded_by, size, status FROM files WHERE id = ?")
                .bind(file)
                .fetch_optional(&mut *tx)
                .await?;
        let Some((Some(uploader), size, status)) = row else {
            return Ok(None);
        };
        let waiting: Option<i64> = sqlx::query_scalar("SELECT awaiting_approval FROM users WHERE id = ?")
            .bind(downloader)
            .fetch_optional(&mut *tx)
            .await?;
        if uploader == downloader || status != "approved" || waiting != Some(0) {
            return Ok(None);
        }
        let earned: i64 = sqlx::query_scalar("SELECT count(*) FROM upload_credits WHERE file_id = ?")
            .bind(file)
            .fetch_one(&mut *tx)
            .await?;
        if earned >= i64::from(cap) {
            return Ok(None);
        }
        let bytes = size.saturating_mul(i64::from(percent)) / 100;
        if bytes <= 0 {
            return Ok(None);
        }
        let at = now();
        let new = sqlx::query(
            "INSERT OR IGNORE INTO upload_credits (file_id, downloader_id, at, bytes) VALUES (?, ?, ?, ?)",
        )
        .bind(file)
        .bind(downloader)
        .bind(at)
        .bind(bytes)
        .execute(&mut *tx)
        .await?;
        if new.rows_affected() == 0 {
            return Ok(None);
        }
        sqlx::query("INSERT INTO file_downloads (file_id, user_id, at, bytes) VALUES (?, ?, ?, ?)")
            .bind(file)
            .bind(uploader)
            .bind(at)
            .bind(-bytes)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(Some((uploader, bytes)))
    }

    /// How many members earned the uploader credit on a file, and the
    /// bytes credited.
    pub async fn credits_earned(&self, file: i64) -> Result<(i64, i64), StoreError> {
        Ok(
            sqlx::query_as("SELECT count(*), ifnull(sum(bytes), 0) FROM upload_credits WHERE file_id = ?")
                .bind(file)
                .fetch_one(&self.pool)
                .await?,
        )
    }

    /// Notes a file's "looks like" fingerprint.
    pub async fn set_file_look(&self, id: i64, look: i64) -> Result<(), StoreError> {
        sqlx::query("UPDATE files SET look = ? WHERE id = ?")
            .bind(look)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Every file with a thumbnail, for "looks like" comparisons.
    pub async fn files_with_thumbnails(&self) -> Result<Vec<FileRow>, StoreError> {
        let rows = sqlx::query(file_select!("WHERE f.thumbnail IS NOT NULL ORDER BY f.id"))
            .fetch_all(&self.pool)
            .await?;
        Ok(rows.iter().map(file_row).collect())
    }

    /// Of these files, those approved now.
    pub async fn approved_among(&self, ids: &[i64]) -> Result<Vec<FileRow>, StoreError> {
        let mut out = Vec::new();
        for id in ids {
            if let Some(f) = self.file(*id).await?
                && f.status == FileStatus::Approved
            {
                out.push(f);
            }
        }
        Ok(out)
    }

    /// Changes a file's title and description.
    pub async fn set_file_text(
        &self,
        id: i64,
        title: &str,
        description: &[u8],
        description_text: &str,
    ) -> Result<(), StoreError> {
        if title.chars().count() > MAX_TITLE {
            return Err(refused(format!("a title has at most {MAX_TITLE} characters")));
        }
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let done = sqlx::query("UPDATE files SET title = ?, description = ? WHERE id = ?")
            .bind(title)
            .bind(description)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        if done.rows_affected() == 0 {
            return Err(refused("there is no such file"));
        }
        sqlx::query("UPDATE files_fts SET title = ?, body = ? WHERE rowid = ?")
            .bind(title)
            .bind(description_text)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Forgets a file's record (the bytes on disk are the member's to
    /// remove).
    pub async fn remove_file(&self, id: i64) -> Result<(), StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        sqlx::query("DELETE FROM files_fts WHERE rowid = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        let done = sqlx::query("DELETE FROM files WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        if done.rows_affected() == 0 {
            return Err(refused("there is no such file"));
        }
        tx.commit().await?;
        Ok(())
    }

    /// Files waiting for the admin, oldest first.
    pub async fn pending_files(&self) -> Result<Vec<FileRow>, StoreError> {
        let rows = sqlx::query(file_select!(
            "WHERE f.status = 'pending' ORDER BY f.uploaded_at, f.id"
        ))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.iter().map(file_row).collect())
    }

    /// Approved files whose bytes are there: `{bbs.files}`.
    pub async fn file_count(&self) -> Result<i64, StoreError> {
        Ok(
            sqlx::query_scalar("SELECT count(*) FROM files WHERE status = 'approved' AND missing = 0")
                .fetch_one(&self.pool)
                .await?,
        )
    }

    /// Approved files present in one library.
    pub async fn library_file_count(&self, library: i64) -> Result<i64, StoreError> {
        Ok(sqlx::query_scalar(
            "SELECT count(*) FROM files WHERE library_id = ? AND status = 'approved' AND missing = 0",
        )
        .bind(library)
        .fetch_one(&self.pool)
        .await?)
    }

    // ----- what each member has seen ---------------------------------------

    /// Approved files in a library added since the member last opened it
    /// (all of them, the first time).
    pub async fn new_files(&self, user: i64, library: i64) -> Result<i64, StoreError> {
        Ok(sqlx::query_scalar(
            "SELECT count(*) FROM files f WHERE f.library_id = ?1 AND f.status = 'approved' AND f.missing = 0
             AND f.uploaded_at > ifnull((SELECT seen_until FROM library_seen WHERE user_id = ?2 AND library_id = ?1), 0)",
        )
        .bind(library)
        .bind(user)
        .fetch_one(&self.pool)
        .await?)
    }

    // ----- galleries ---------------------------------------------------------

    /// Notes what a file is, and its thumbnail's hash (and a video's length).
    pub async fn set_file_media(
        &self,
        id: i64,
        media: Option<Media>,
        thumbnail: Option<&[u8]>,
        duration: Option<f64>,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "UPDATE files SET media = ?, music = ?, thumbnail = ?, duration = ?, preview = NULL, look = NULL
             WHERE id = ?",
        )
        .bind(media.filter(|m| *m != Media::Music).map(Media::word))
        .bind(media == Some(Media::Music))
        .bind(thumbnail)
        .bind(duration)
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Keeps what an archive holds (CBOR), or forgets it.
    pub async fn set_file_listing(&self, id: i64, listing: Option<&[u8]>) -> Result<(), StoreError> {
        sqlx::query("UPDATE files SET listing = ? WHERE id = ?")
            .bind(listing)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Notes the hash of a picture's large copy, once made.
    pub async fn set_file_preview(&self, id: i64, preview: &[u8]) -> Result<(), StoreError> {
        sqlx::query("UPDATE files SET preview = ? WHERE id = ?")
            .bind(preview)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Pictures viewed (`view`), or bytes streamed of videos (`stream`) or
    /// music (`music`), by a user since
    /// `since` (D-57).
    pub async fn media_used_since(&self, user: i64, kind: &str, since: i64) -> Result<i64, StoreError> {
        Ok(sqlx::query_scalar(
            "SELECT ifnull(sum(amount), 0) FROM media_charges WHERE user_id = ? AND kind = ? AND at >= ?",
        )
        .bind(user)
        .bind(kind)
        .bind(since)
        .fetch_one(&self.pool)
        .await?)
    }

    pub async fn charge_media(
        &self,
        user: i64,
        file: i64,
        kind: &str,
        amount: i64,
    ) -> Result<(), StoreError> {
        sqlx::query("INSERT INTO media_charges (user_id, file_id, at, kind, amount) VALUES (?, ?, ?, ?, ?)")
            .bind(user)
            .bind(file)
            .bind(now())
            .bind(kind)
            .bind(amount)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    // ----- star ratings (D-105) ---------------------------------------------

    /// Sets a member's stars for a file, or takes their rating back
    /// (`None`). Who may rate what is the server's business.
    pub async fn rate_file(&self, file: i64, user: i64, stars: Option<u8>) -> Result<(), StoreError> {
        match stars {
            Some(n) if STARS.contains(&n) => {
                sqlx::query(
                    "INSERT INTO file_ratings (file_id, user_id, stars, at) VALUES (?, ?, ?, ?)
                     ON CONFLICT (file_id, user_id) DO UPDATE SET stars = excluded.stars, at = excluded.at",
                )
                .bind(file)
                .bind(user)
                .bind(i64::from(n))
                .bind(now())
                .execute(&self.pool)
                .await?;
            }
            Some(n) => {
                return Err(StoreError::Refused(format!(
                    "{n} stars: a rating is 1 to 5 stars"
                )));
            }
            None => {
                sqlx::query("DELETE FROM file_ratings WHERE file_id = ? AND user_id = ?")
                    .bind(file)
                    .bind(user)
                    .execute(&self.pool)
                    .await?;
            }
        }
        Ok(())
    }

    /// The stars a member gave each file they rated, by file id.
    pub async fn my_ratings(&self, user: i64) -> Result<std::collections::HashMap<i64, u8>, StoreError> {
        let rows: Vec<(i64, i64)> =
            sqlx::query_as("SELECT file_id, stars FROM file_ratings WHERE user_id = ?")
                .bind(user)
                .fetch_all(&self.pool)
                .await?;
        Ok(rows
            .into_iter()
            .map(|(f, s)| (f, u8::try_from(s).unwrap_or(0)))
            .collect())
    }

    /// Who rated a file, how, and when (Unix seconds), newest first.
    pub async fn file_ratings(&self, file: i64) -> Result<Vec<(String, u8, i64)>, StoreError> {
        let rows: Vec<(String, i64, i64)> = sqlx::query_as(
            "SELECT u.username, r.stars, r.at FROM file_ratings r JOIN users u ON u.id = r.user_id
             WHERE r.file_id = ? ORDER BY r.at DESC",
        )
        .bind(file)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(u, s, at)| (u, u8::try_from(s).unwrap_or(0), at))
            .collect())
    }

    /// Takes away every rating of a file; says how many went.
    pub async fn clear_ratings(&self, file: i64) -> Result<u64, StoreError> {
        Ok(sqlx::query("DELETE FROM file_ratings WHERE file_id = ?")
            .bind(file)
            .execute(&self.pool)
            .await?
            .rows_affected())
    }

    // ----- downloads -------------------------------------------------------

    /// Bytes charged and whole files downloaded by a user since `since`
    /// (Unix seconds).
    pub async fn downloads_since(&self, user: i64, since: i64) -> Result<(i64, i64), StoreError> {
        let row = sqlx::query(
            "SELECT ifnull(sum(bytes), 0) AS bytes, ifnull(sum(whole), 0) AS files
             FROM file_downloads WHERE user_id = ? AND at >= ?",
        )
        .bind(user)
        .bind(since)
        .fetch_one(&self.pool)
        .await?;
        Ok((row.get("bytes"), row.get("files")))
    }

    /// The furthest a user's download of a file was confirmed, so a
    /// resumed one is not charged twice (0: none under way).
    pub async fn transfer_confirmed(&self, user: i64, file: i64) -> Result<i64, StoreError> {
        Ok(
            sqlx::query_scalar("SELECT confirmed FROM transfer_progress WHERE user_id = ? AND file_id = ?")
                .bind(user)
                .bind(file)
                .fetch_optional(&self.pool)
                .await?
                .unwrap_or(0),
        )
    }

    /// Charges what a member confirmed of a download up to `offset`:
    /// only bytes past what was confirmed before, on this call's row
    /// (`row`, made when `None`). Returns the row and the bytes charged.
    pub async fn charge_download(
        &self,
        row: Option<i64>,
        user: i64,
        file: i64,
        offset: i64,
    ) -> Result<(i64, i64), StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let before: i64 =
            sqlx::query_scalar("SELECT confirmed FROM transfer_progress WHERE user_id = ? AND file_id = ?")
                .bind(user)
                .bind(file)
                .fetch_optional(&mut *tx)
                .await?
                .unwrap_or(0);
        let add = (offset - before).max(0);
        let row = match row {
            Some(r) => r,
            None => {
                sqlx::query_scalar(
                    "INSERT INTO file_downloads (file_id, user_id, at) VALUES (?, ?, ?) RETURNING id",
                )
                .bind(file)
                .bind(user)
                .bind(now())
                .fetch_one(&mut *tx)
                .await?
            }
        };
        if add > 0 {
            sqlx::query("UPDATE file_downloads SET bytes = bytes + ? WHERE id = ?")
                .bind(add)
                .bind(row)
                .execute(&mut *tx)
                .await?;
            sqlx::query(
                "INSERT INTO transfer_progress (user_id, file_id, confirmed) VALUES (?, ?, ?)
                 ON CONFLICT (user_id, file_id) DO UPDATE SET confirmed = excluded.confirmed",
            )
            .bind(user)
            .bind(file)
            .bind(offset)
            .execute(&mut *tx)
            .await?;
            sqlx::query("UPDATE users SET download_bytes = download_bytes + ? WHERE id = ?")
                .bind(add)
                .bind(user)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok((row, add))
    }

    /// A member's approved uploads still on the board: (bytes, files),
    /// what their download ratio is measured against (D-72).
    pub async fn approved_uploads(&self, user: i64) -> Result<(i64, i64), StoreError> {
        let (bytes, files): (Option<i64>, i64) = sqlx::query_as(
            "SELECT SUM(size), COUNT(*) FROM files WHERE uploaded_by = ? AND status = 'approved'",
        )
        .bind(user)
        .fetch_one(&self.pool)
        .await?;
        Ok((bytes.unwrap_or(0), files))
    }

    /// An upload arrived: the uploader's totals go up.
    pub async fn count_upload(&self, user: i64, bytes: i64) -> Result<(), StoreError> {
        sqlx::query("UPDATE users SET uploads = uploads + 1, upload_bytes = upload_bytes + ? WHERE id = ?")
            .bind(bytes)
            .bind(user)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// The last byte was confirmed: the file counts once, and a later
    /// download of it starts afresh.
    pub async fn finish_download(&self, row: i64, user: i64, file: i64) -> Result<(), StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        sqlx::query("UPDATE file_downloads SET whole = 1 WHERE id = ?")
            .bind(row)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM transfer_progress WHERE user_id = ? AND file_id = ?")
            .bind(user)
            .bind(file)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE files SET download_count = download_count + 1 WHERE id = ?")
            .bind(file)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE users SET downloads = downloads + 1 WHERE id = ?")
            .bind(user)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// When the member last opened the library (0: never).
    pub async fn library_seen_until(&self, user: i64, library: i64) -> Result<i64, StoreError> {
        Ok(
            sqlx::query_scalar("SELECT seen_until FROM library_seen WHERE user_id = ? AND library_id = ?")
                .bind(user)
                .bind(library)
                .fetch_optional(&self.pool)
                .await?
                .unwrap_or(0),
        )
    }

    /// The member has seen the library as it is now.
    pub async fn mark_library_seen(&self, user: i64, library: i64) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO library_seen (user_id, library_id, seen_until) VALUES (?, ?, ?)
             ON CONFLICT (user_id, library_id) DO UPDATE SET seen_until = excluded.seen_until",
        )
        .bind(user)
        .bind(library)
        .bind(now())
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

fn refused(s: impl Into<String>) -> StoreError {
    StoreError::Refused(s.into())
}

fn library_row(r: &SqliteRow) -> Library {
    Library {
        id: r.get("id"),
        forum_id: r.get("forum_id"),
        name: r.get("name"),
        title: r.get("title"),
        description: r.get("description"),
        path: r.get("path"),
        writable: r.get("writable"),
        moderated: r.get("moderated"),
        sort_order: r.get("sort_order"),
        view: View::from_word(r.get::<&str, _>("view")).unwrap_or(View::Details),
        price: r.try_get("price").unwrap_or(0),
    }
}

/// Leaves the uploader of `file` board-written mail, delivered at their
/// next call or sooner (D-61).
async fn letter_to_uploader(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    file: i64,
    subject: &str,
    body: &[u8],
) -> Result<(), StoreError> {
    sqlx::query(
        "INSERT INTO mail_waiting (user_id, created_at, subject, body)
         SELECT uploaded_by, ?, ?, ? FROM files WHERE id = ? AND uploaded_by IS NOT NULL",
    )
    .bind(now())
    .bind(subject)
    .bind(body)
    .bind(file)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub(crate) fn file_row(r: &SqliteRow) -> FileRow {
    let status: String = r.get("status");
    FileRow {
        id: r.get("id"),
        library_id: r.get("library_id"),
        name: r.get("name"),
        title: r.get("title"),
        description: r.get("description"),
        size: r.get("size"),
        hash: r.get("hash"),
        file_date: r.get("file_date"),
        uploaded_at: r.get("uploaded_at"),
        uploaded_by: r.get("uploaded_by"),
        uploader: r.get("uploader"),
        status: if status == "pending" {
            FileStatus::Pending
        } else {
            FileStatus::Approved
        },
        download_count: r.get("download_count"),
        thumbnail: r.get("thumbnail"),
        listing: r.get("listing"),
        missing: r.get("missing"),
        media: match r.get::<Option<&str>, _>("media") {
            Some("picture") => Some(Media::Picture),
            Some("video") => Some(Media::Video),
            _ if r.try_get::<i64, _>("music").unwrap_or(0) != 0 => Some(Media::Music),
            _ => None,
        },
        preview: r.get("preview"),
        duration: r.get("duration"),
        look: r.get("look"),
        price: r.try_get("price").unwrap_or(0),
        rating: r.try_get("rating").unwrap_or(None),
        ratings: r.try_get("ratings").unwrap_or(0),
    }
}
