//! The board's database: SQLite through sqlx (docs/data-model.md, D-03).
//!
//! M2 covers accounts: users, flags, passwords (Argon2id), remember-me
//! tokens and sign-in attempts. Queries are checked by the tests in
//! `tests/`; build-time checking waits for `ISSUES.md` #19.

pub mod activity;
pub mod addons;
pub mod bookmarks;
pub mod chat;
pub mod credits;
pub mod files;
pub mod forums;
pub mod jobs;
pub mod joining;
pub mod keys;
pub mod limiter;
pub mod live;
pub mod mail;
pub mod moderation;
pub mod permissions;
pub mod pictures;
pub mod profile;
pub mod removal;
pub mod search;
pub mod stats;
pub mod templates;
pub mod text;
pub mod time;
mod twostep;
pub mod username;

pub use joining::Invite;
pub use templates::{Allowance, Apply, FlagDefinition, Template, check_flag};

use argon2::Argon2;
use argon2::password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;

/// The mode for a file only the board may read (the database, keys,
/// backups): its owner's alone, `0600`, or its group's too, `0660`, when the
/// folder it is in is a shared board folder, marked by the set-group-ID bit.
/// That is the packaged board in `/var/lib/theabbs`, whose group is its
/// admins (D-86): the service and the admin's own tools both open it.
pub fn private_mode(path: &Path) -> u32 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let shared = path
            .parent()
            .map(|d| {
                if d.as_os_str().is_empty() {
                    Path::new(".")
                } else {
                    d
                }
            })
            .and_then(|d| std::fs::metadata(d).ok())
            .is_some_and(|m| m.permissions().mode() & 0o2000 != 0);
        if shared { 0o660 } else { 0o600 }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        0o600
    }
}

/// The database holds password hashes, sealed mail and the admin's
/// settings: only its owner may read it (and a shared board's group,
/// [`private_mode`]). SQLite gives its `-wal` and
/// `-shm` files the database's own permissions. Boards made before this
/// are made private at their next start.
fn private_file(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let wanted = private_mode(path);
        if path.exists() {
            // Best effort: another account (the admin running the admin
            // tool as themselves) may not own the files.
            for end in ["", "-wal", "-shm"] {
                let mut side = path.as_os_str().to_owned();
                side.push(end);
                let side = std::path::PathBuf::from(side);
                if let Ok(m) = std::fs::metadata(&side)
                    && m.permissions().mode() & 0o777 & !wanted != 0
                {
                    let _ = std::fs::set_permissions(&side, std::fs::Permissions::from_mode(wanted));
                }
            }
        } else {
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(wanted)
                .open(path)?;
        }
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

/// How long a remember-me token lasts (D-34: trusted devices up to 90 days).
pub const TOKEN_DAYS: i64 = 90;
/// Shortest and longest password accepted.
pub const PASSWORD_LEN: std::ops::RangeInclusive<usize> = 10..=1024;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("database: {0}")]
    Db(#[from] sqlx::Error),
    #[error("database migration: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
    #[error("{0}")]
    Refused(String),
    #[error("password hashing failed")]
    Hash,
    #[error("no random numbers from the system")]
    Random,
    #[error("the database file: {0}")]
    File(#[from] std::io::Error),
}

/// Why a sign-in failed. The member is only ever told "wrong handle or
/// password" or "locked"; the detail is for the log.
#[derive(Debug, PartialEq, Eq)]
pub enum SignInError {
    NoSuchUser,
    WrongPassword,
    Locked,
}

/// A line of the member list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub id: i64,
    pub username: String,
    pub template: Option<String>,
    pub approved: bool,
    pub visits: i64,
    pub last_visit_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct User {
    pub id: i64,
    pub username: String,
    /// Holds the `admin` flag.
    pub admin: bool,
    pub must_change_password: bool,
    pub visits: i64,
    pub created_at: i64,
    pub first_visit_at: Option<i64>,
    pub last_visit_at: Option<i64>,
    pub expires_at: Option<i64>,
    pub real_name: Option<String>,
    /// The membership template's name.
    pub template: Option<String>,
    pub language: Option<String>,
    /// An IANA name such as `Europe/London`.
    pub time_zone: Option<String>,
    /// `YYYY-MM-DD`.
    pub birth_date: Option<String>,
    pub uploads: i64,
    pub upload_bytes: i64,
    pub downloads: i64,
    pub download_bytes: i64,
    /// False while an account made in `approval` mode waits for an admin.
    pub approved: bool,
    /// Two-step sign-in is set up (a secret is stored).
    pub two_step: bool,
    /// The flags the user holds: their own, their template's and those
    /// granted to all. Lower case, sorted.
    pub flags: Vec<String>,
}

/// `text` cut to at most `max` characters, with `…` where it was cut:
/// one long line must not swamp a list a person reads (the end-of-M7 test
/// session's A2).
pub fn shortened(text: &str, max: usize) -> std::borrow::Cow<'_, str> {
    if text.chars().count() <= max {
        std::borrow::Cow::Borrowed(text)
    } else {
        let cut: String = text.chars().take(max.saturating_sub(1)).collect();
        std::borrow::Cow::Owned(format!("{cut}…"))
    }
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn random<const N: usize>() -> Result<[u8; N], StoreError> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).map_err(|_| StoreError::Random)?;
    Ok(b)
}

/// Hashes a password with Argon2id and a fresh salt (PHC string).
pub fn hash_password(password: &str) -> Result<String, StoreError> {
    let salt = random::<16>()?;
    Argon2::default()
        .hash_password_with_salt(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|_| StoreError::Hash)
}

fn verify_password(password: &str, phc: &str) -> bool {
    PasswordHash::new(phc).is_ok_and(|h| Argon2::default().verify_password(password.as_bytes(), &h).is_ok())
}

/// Checks a new password against the length rule.
pub fn check_password(password: &str) -> Result<(), StoreError> {
    if !PASSWORD_LEN.contains(&password.chars().count()) {
        return Err(StoreError::Refused(format!(
            "a password has {} to {} characters",
            PASSWORD_LEN.start(),
            PASSWORD_LEN.end()
        )));
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct Store {
    pool: SqlitePool,
    /// A hash of a random password, checked against when the handle does
    /// not exist, so "no such user" takes as long as "wrong password".
    decoy: String,
}

impl Store {
    /// Opens (or makes) the database and brings it up to date. Refuses a
    /// database made by a newer TheaBBS.
    pub async fn open(path: &Path) -> Result<Store, StoreError> {
        private_file(path)?;
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .foreign_keys(true)
            // What is deleted is overwritten, not left in free pages: an
            // erased member's words must not stay in the file (A11).
            .pragma("secure_delete", "ON")
            // Waits for another writer. Transactions all start with BEGIN
            // IMMEDIATE, so this wait covers them too: one that read first
            // and wrote later would fail at once if another connection wrote
            // in between (SQLITE_BUSY_SNAPSHOT, #147).
            .busy_timeout(std::time::Duration::from_secs(5));
        let pool = SqlitePoolOptions::new()
            .max_connections(8)
            .connect_with(options)
            .await?;
        sqlx::migrate!("./migrations").run(&pool).await?;
        let decoy = hash_password(&URL_SAFE_NO_PAD.encode(random::<24>()?))?;
        let store = Store { pool, decoy };
        store.index_messages().await?;
        Ok(store)
    }

    pub async fn close(&self) {
        self.pool.close().await;
    }

    /// Writes a consistent copy of the whole database to `to` (a new file),
    /// while the board keeps running: SQLite's `VACUUM INTO`.
    pub async fn snapshot(&self, to: &Path) -> Result<(), StoreError> {
        let to = to
            .to_str()
            .ok_or_else(|| StoreError::Refused("the backup path is not valid text".into()))?;
        sqlx::query("VACUUM INTO ?").bind(to).execute(&self.pool).await?;
        Ok(())
    }

    /// Makes an account. `admin` adds the `admin` flag. Reserved handles are
    /// allowed here: this is for the admin's own tools, not for joining.
    pub async fn create_user(&self, username: &str, password: &str, admin: bool) -> Result<User, StoreError> {
        username::check(username).map_err(|e| StoreError::Refused(e.into()))?;
        check_password(password)?;
        let hash = hash_password(password)?;
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let id = sqlx::query(
            "INSERT INTO users (username, username_key, password_hash, created_at) VALUES (?, ?, ?, ?)",
        )
        .bind(username)
        .bind(username::key(username))
        .bind(&hash)
        .bind(now())
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(d) if d.is_unique_violation() => {
                StoreError::Refused(format!("the username {username:?} is taken"))
            }
            other => StoreError::Db(other),
        })?
        .last_insert_rowid();
        if admin {
            sqlx::query("INSERT INTO user_flags (user_id, flag) VALUES (?, 'admin')")
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        // Each new member begins with the admin's starter bookmarks (D-118).
        bookmarks::copy(&mut tx, None, Some(id)).await?;
        tx.commit().await?;
        self.user(id)
            .await?
            .ok_or_else(|| StoreError::Refused("account vanished".into()))
    }

    pub async fn user(&self, id: i64) -> Result<Option<User>, StoreError> {
        let row = sqlx::query(
            "SELECT u.id, u.username, u.must_change_password, u.visits, u.created_at, u.first_visit_at,
                    u.last_visit_at, u.expires_at, u.real_name, t.name AS template, u.language,
                    u.time_zone, u.birth_date, u.uploads, u.upload_bytes, u.downloads, u.download_bytes,
                    u.awaiting_approval, u.totp_secret IS NOT NULL AS two_step
             FROM users u LEFT JOIN templates t ON t.id = u.template_id
             WHERE u.id = ? AND u.status = 'active'",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        let Some(r) = row else { return Ok(None) };
        let flags = self.flags_of(id).await?;
        Ok(Some(User {
            id: r.get("id"),
            username: r.get("username"),
            admin: flags.iter().any(|f| f == templates::ADMIN_FLAG),
            must_change_password: r.get::<i64, _>("must_change_password") != 0,
            visits: r.get("visits"),
            created_at: r.get("created_at"),
            first_visit_at: r.get("first_visit_at"),
            last_visit_at: r.get("last_visit_at"),
            expires_at: r.get("expires_at"),
            real_name: r.get("real_name"),
            template: r.get("template"),
            language: r.get("language"),
            time_zone: r.get("time_zone"),
            birth_date: r.get("birth_date"),
            uploads: r.get("uploads"),
            upload_bytes: r.get("upload_bytes"),
            downloads: r.get("downloads"),
            download_bytes: r.get("download_bytes"),
            approved: r.get::<i64, _>("awaiting_approval") == 0,
            two_step: r.get::<i64, _>("two_step") != 0,
            flags,
        }))
    }

    pub async fn user_by_username(&self, username: &str) -> Result<Option<User>, StoreError> {
        let id: Option<i64> = sqlx::query_scalar("SELECT id FROM users WHERE username_key = ?")
            .bind(username::key(username))
            .fetch_optional(&self.pool)
            .await?;
        match id {
            Some(id) => self.user(id).await,
            None => Ok(None),
        }
    }

    /// Active members whose handle or real name contains `search` (case
    /// ignored; empty: everyone), by handle.
    pub async fn members(&self, search: &str) -> Result<Vec<Member>, StoreError> {
        let like = format!(
            "%{}%",
            search
                .trim()
                .to_lowercase()
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        let rows = sqlx::query(
            "SELECT u.id, u.username, t.name AS template, u.awaiting_approval, u.visits, u.last_visit_at
             FROM users u LEFT JOIN templates t ON t.id = u.template_id
             WHERE u.status = 'active'
               AND (lower(u.username) LIKE ?1 ESCAPE '\\' OR lower(ifnull(u.real_name, '')) LIKE ?1 ESCAPE '\\')
             ORDER BY lower(u.username)",
        )
        .bind(like)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|r| Member {
                id: r.get("id"),
                username: r.get("username"),
                template: r.get("template"),
                approved: r.get::<i64, _>("awaiting_approval") == 0,
                visits: r.get("visits"),
                last_visit_at: r.get("last_visit_at"),
            })
            .collect())
    }

    pub async fn user_count(&self) -> Result<i64, StoreError> {
        Ok(
            sqlx::query_scalar("SELECT count(*) FROM users WHERE status = 'active'")
                .fetch_one(&self.pool)
                .await?,
        )
    }

    /// Checks a handle and password, and records the attempt. Rate limits
    /// are the member's job ([`limiter::Limiter`]).
    pub async fn sign_in(
        &self,
        username: &str,
        password: &str,
        address: &str,
    ) -> Result<User, SignInErrorOr> {
        let row = sqlx::query("SELECT id, password_hash, status FROM users WHERE username_key = ?")
            .bind(username::key(username))
            .fetch_optional(&self.pool)
            .await
            .map_err(StoreError::from)?;
        let result = match &row {
            None => {
                // Same work as a real check.
                verify_password(password, &self.decoy);
                Err(SignInError::NoSuchUser)
            }
            Some(r) => {
                let ok = verify_password(password, &r.get::<String, _>("password_hash"));
                match (ok, r.get::<String, _>("status").as_str()) {
                    (false, _) => Err(SignInError::WrongPassword),
                    (true, "active") => Ok(r.get::<i64, _>("id")),
                    (true, _) => Err(SignInError::Locked),
                }
            }
        };
        let user_id = row.as_ref().map(|r| r.get::<i64, _>("id"));
        sqlx::query("INSERT INTO sign_in_attempts (at, user_id, address, ok) VALUES (?, ?, ?, ?)")
            .bind(now())
            .bind(user_id)
            .bind(address)
            .bind(result.is_ok())
            .execute(&self.pool)
            .await
            .map_err(StoreError::from)?;
        let id = result.map_err(SignInErrorOr::SignIn)?;
        self.user(id)
            .await?
            .ok_or(SignInErrorOr::SignIn(SignInError::NoSuchUser))
    }

    /// Whether `password` is the account's password now (no attempt is
    /// recorded): a new password must differ from it.
    pub async fn is_password(&self, user_id: i64, password: &str) -> Result<bool, StoreError> {
        let hash: Option<String> = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = ?")
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await?;
        Ok(hash.is_some_and(|h| verify_password(password, &h)))
    }

    /// Records a sign-in that did not use a password (a remember-me token).
    pub async fn note_sign_in(&self, user_id: i64, address: &str) -> Result<(), StoreError> {
        sqlx::query("INSERT INTO sign_in_attempts (at, user_id, address, ok) VALUES (?, ?, ?, 1)")
            .bind(now())
            .bind(user_id)
            .bind(address)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Sign-ins that worked since `t` (Unix seconds): `{bbs.visits_today}`.
    pub async fn visits_since(&self, t: i64) -> Result<i64, StoreError> {
        Ok(
            sqlx::query_scalar("SELECT count(*) FROM sign_in_attempts WHERE ok = 1 AND at >= ?")
                .bind(t)
                .fetch_one(&self.pool)
                .await?,
        )
    }

    /// Counts a visit: first and last visit times and the visit counter.
    pub async fn record_visit(&self, user_id: i64) -> Result<(), StoreError> {
        let t = now();
        sqlx::query(
            "UPDATE users SET visits = visits + 1, last_visit_at = ?, first_visit_at = coalesce(first_visit_at, ?)
             WHERE id = ?",
        )
        .bind(t)
        .bind(t)
        .bind(user_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Sets when an account expires (`None`: never), accounts.md §5.
    pub async fn set_expires(&self, user_id: i64, at: Option<i64>) -> Result<(), StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        sqlx::query("UPDATE users SET expires_at = ? WHERE id = ?")
            .bind(at)
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        templates::bump(&mut tx).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Sets a password. `temporary` makes the user choose a new one at the
    /// next sign-in (`change_password` screen).
    pub async fn set_password(
        &self,
        user_id: i64,
        password: &str,
        temporary: bool,
    ) -> Result<(), StoreError> {
        check_password(password)?;
        let hash = hash_password(password)?;
        let n = sqlx::query("UPDATE users SET password_hash = ?, must_change_password = ? WHERE id = ?")
            .bind(hash)
            .bind(temporary)
            .bind(user_id)
            .execute(&self.pool)
            .await?
            .rows_affected();
        if n == 0 {
            return Err(StoreError::Refused("no such user".into()));
        }
        if temporary {
            // An admin reset also signs the user out everywhere.
            self.revoke_tokens(user_id).await?;
        }
        Ok(())
    }

    /// Issues a remember-me token; only its hash is stored.
    pub async fn issue_token(&self, user_id: i64, label: &str, trusted: bool) -> Result<String, StoreError> {
        let token = URL_SAFE_NO_PAD.encode(random::<32>()?);
        let t = now();
        sqlx::query(
            "INSERT INTO auth_tokens (user_id, hash, created_at, last_used_at, expires_at, trusted, label)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(user_id)
        .bind(blake3::hash(token.as_bytes()).as_bytes().as_slice())
        .bind(t)
        .bind(t)
        .bind(t + TOKEN_DAYS * 86_400)
        .bind(trusted)
        .bind(label)
        .execute(&self.pool)
        .await?;
        Ok(token)
    }

    /// The user a token belongs to, if it is valid and the account active.
    /// A token is single-use: the member is given a fresh one each sign-in.
    pub async fn use_token(&self, token: &str) -> Result<Option<(User, bool)>, StoreError> {
        let hash = blake3::hash(token.as_bytes());
        let row = sqlx::query(
            "DELETE FROM auth_tokens WHERE hash = ? AND expires_at > ? RETURNING user_id, trusted",
        )
        .bind(hash.as_bytes().as_slice())
        .bind(now())
        .fetch_optional(&self.pool)
        .await?;
        let Some(r) = row else { return Ok(None) };
        let user = self.user(r.get("user_id")).await?;
        Ok(user.map(|u| (u, r.get::<i64, _>("trusted") != 0)))
    }

    /// Whether `token` still remembers someone, without using it up.
    pub async fn token_alive(&self, token: &str) -> Result<bool, StoreError> {
        let hash = blake3::hash(token.as_bytes());
        Ok(
            sqlx::query("SELECT 1 FROM auth_tokens WHERE hash = ? AND expires_at > ?")
                .bind(hash.as_bytes().as_slice())
                .bind(now())
                .fetch_optional(&self.pool)
                .await?
                .is_some(),
        )
    }

    /// The computers that remember a member (their live tokens), the
    /// most recently used first: what the terminal called itself, and
    /// when it last signed in (each sign-in replaces its token).
    pub async fn remembered(&self, user_id: i64) -> Result<Vec<(String, i64)>, StoreError> {
        Ok(sqlx::query_as(
            "SELECT label, created_at FROM auth_tokens WHERE user_id = ? AND expires_at > ?
             ORDER BY created_at DESC, id DESC",
        )
        .bind(user_id)
        .bind(now())
        .fetch_all(&self.pool)
        .await?)
    }

    /// [`Store::remembered`], each marked if it is the computer holding
    /// `this` (the token of the call asking).
    pub async fn remembered_marked(
        &self,
        user_id: i64,
        this: Option<&str>,
    ) -> Result<Vec<(String, i64, bool)>, StoreError> {
        let this = this
            .map(|t| blake3::hash(t.as_bytes()).as_bytes().to_vec())
            .unwrap_or_default();
        Ok(sqlx::query_as(
            "SELECT label, created_at, hash = ? FROM auth_tokens WHERE user_id = ? AND expires_at > ?
             ORDER BY created_at DESC, id DESC",
        )
        .bind(this)
        .bind(user_id)
        .bind(now())
        .fetch_all(&self.pool)
        .await?)
    }

    /// Forgets every computer that remembers a member but the one holding
    /// `keep`; says how many were forgotten.
    pub async fn revoke_tokens_except(&self, user_id: i64, keep: Option<&str>) -> Result<u64, StoreError> {
        let keep = keep
            .map(|t| blake3::hash(t.as_bytes()).as_bytes().to_vec())
            .unwrap_or_default();
        Ok(
            sqlx::query("DELETE FROM auth_tokens WHERE user_id = ? AND hash <> ?")
                .bind(user_id)
                .bind(keep)
                .execute(&self.pool)
                .await?
                .rows_affected(),
        )
    }

    /// Where a member is and their line about themselves (empty if unset).
    pub async fn profile(&self, user_id: i64) -> Result<(String, String), StoreError> {
        let r: Option<(Option<String>, Option<String>)> =
            sqlx::query_as("SELECT location, about FROM users WHERE id = ?")
                .bind(user_id)
                .fetch_optional(&self.pool)
                .await?;
        let (l, a) = r.unwrap_or_default();
        Ok((l.unwrap_or_default(), a.unwrap_or_default()))
    }

    /// Sets them; empty clears. Lengths are the member's to check.
    /// Direction marks and invisible characters are taken out (S4).
    pub async fn set_profile(&self, user_id: i64, location: &str, about: &str) -> Result<(), StoreError> {
        let blank = |s: &str| {
            let s = text::plain(s);
            let s = s.trim();
            (!s.is_empty()).then(|| s.to_string())
        };
        sqlx::query("UPDATE users SET location = ?, about = ? WHERE id = ?")
            .bind(blank(location))
            .bind(blank(about))
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn revoke_tokens(&self, user_id: i64) -> Result<u64, StoreError> {
        Ok(sqlx::query("DELETE FROM auth_tokens WHERE user_id = ?")
            .bind(user_id)
            .execute(&self.pool)
            .await?
            .rows_affected())
    }

    /// A board setting as JSON text, if set.
    pub async fn setting(&self, key: &str) -> Result<Option<String>, StoreError> {
        Ok(sqlx::query_scalar("SELECT value FROM settings WHERE key = ?")
            .bind(key)
            .fetch_optional(&self.pool)
            .await?)
    }

    pub async fn set_setting(&self, key: &str, json: &str) -> Result<(), StoreError> {
        sqlx::query("INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value")
            .bind(key)
            .bind(json)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

/// A sign-in that failed, or a database error on the way.
#[derive(Debug)]
pub enum SignInErrorOr {
    SignIn(SignInError),
    Store(StoreError),
}

impl From<StoreError> for SignInErrorOr {
    fn from(e: StoreError) -> SignInErrorOr {
        SignInErrorOr::Store(e)
    }
}
