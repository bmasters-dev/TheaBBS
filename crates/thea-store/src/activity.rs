//! The activity log (data-model.md §3.11, M6 step 6.1): what happened on
//! the board, for the admin. Which kinds are kept is a board setting,
//! [`KINDS_SETTING`]; old rows are pruned after [`KEEP_DAYS_SETTING`] days.

use crate::{Store, StoreError, now};

/// The longest text an activity entry keeps.
pub const MAX_TEXT: usize = 1000;

/// What an entry records. The names are stored, so they never change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    SignIn,
    SignOut,
    LostConnection,
    BadSignIn,
    NewMember,
    Approved,
    Upload,
    FileApproved,
    FileRejected,
    Download,
    Post,
    Reply,
    MailSent,
    ChatRequest,
    AdminChatRequest,
    Kicked,
    OutOfTime,
    Credit,
    Setting,
    /// An account past its end date (accounts.md §5).
    Expired,
    /// A scheduled job ran (M6 step 6.6).
    Job,
    /// A member reported something, or reports hid it.
    Report,
    /// A member's picture changed, or was removed.
    Picture,
    /// An add-on was installed, granted, started or stopped, or wrote to
    /// the log itself (M7).
    Addon,
    /// A screen was published, put back or set to publish later (M10).
    Screen,
}

impl Kind {
    pub const ALL: [Kind; 25] = [
        Kind::SignIn,
        Kind::SignOut,
        Kind::LostConnection,
        Kind::BadSignIn,
        Kind::NewMember,
        Kind::Approved,
        Kind::Upload,
        Kind::FileApproved,
        Kind::FileRejected,
        Kind::Download,
        Kind::Post,
        Kind::Reply,
        Kind::MailSent,
        Kind::ChatRequest,
        Kind::AdminChatRequest,
        Kind::Kicked,
        Kind::OutOfTime,
        Kind::Credit,
        Kind::Setting,
        Kind::Expired,
        Kind::Job,
        Kind::Report,
        Kind::Picture,
        Kind::Addon,
        Kind::Screen,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::SignIn => "sign_in",
            Kind::SignOut => "sign_out",
            Kind::LostConnection => "lost_connection",
            Kind::BadSignIn => "bad_sign_in",
            Kind::NewMember => "new_member",
            Kind::Approved => "approved",
            Kind::Upload => "upload",
            Kind::FileApproved => "file_approved",
            Kind::FileRejected => "file_rejected",
            Kind::Download => "download",
            Kind::Post => "post",
            Kind::Reply => "reply",
            Kind::MailSent => "mail_sent",
            Kind::ChatRequest => "chat_request",
            Kind::AdminChatRequest => "admin_chat_request",
            Kind::Kicked => "kicked",
            Kind::OutOfTime => "out_of_time",
            Kind::Credit => "credit",
            Kind::Setting => "setting",
            Kind::Expired => "expired",
            Kind::Job => "job",
            Kind::Report => "report",
            Kind::Picture => "picture",
            Kind::Addon => "addon",
            Kind::Screen => "screen",
        }
    }

    /// The kind by its name, or by its name before D-83 (`sign_in`, `invite_to_chat`, ...).
    pub fn from_name(name: &str) -> Option<Kind> {
        let name = match name {
            "login" => "sign_in",
            "logout" => "sign_out",
            "bad_login" => "bad_sign_in",
            "new_user" => "new_member",
            "page_user" => "chat_request",
            "page_sysop" => "admin_chat_request",
            other => other,
        };
        Kind::ALL.into_iter().find(|k| k.name() == name)
    }
}

/// The kinds kept, as a JSON list of names; not set means every kind.
pub const KINDS_SETTING: &str = "activity.kinds";
/// How many days entries are kept (Q4); not set means [`KEEP_DAYS`].
pub const KEEP_DAYS_SETTING: &str = "activity.keep_days";
pub const KEEP_DAYS: i64 = 90;
/// The most days an admin may keep entries: ten years.
pub const MAX_KEEP_DAYS: i64 = 3650;

/// One event to write.
#[derive(Debug, Clone)]
pub struct Entry {
    pub user: Option<i64>,
    pub connection: Option<u32>,
    pub kind: Kind,
    pub related: Option<i64>,
    pub text: String,
}

impl Entry {
    pub fn new(kind: Kind, user: Option<i64>, text: impl Into<String>) -> Entry {
        Entry {
            user,
            connection: None,
            kind,
            related: None,
            text: text.into(),
        }
    }

    pub fn connection(mut self, connection: Option<u32>) -> Entry {
        self.connection = connection;
        self
    }

    pub fn about(mut self, related: i64) -> Entry {
        self.related = Some(related);
        self
    }
}

/// One entry as read back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub id: i64,
    pub at: i64,
    pub user: Option<i64>,
    /// "a former member" once the account is gone; None for an entry
    /// without one.
    pub username: Option<String>,
    pub connection: Option<u32>,
    /// The stored name: a kind from a newer board reads back as itself.
    pub kind: String,
    pub related: Option<i64>,
    pub text: String,
}

/// Which entries to read.
#[derive(Debug, Clone, Default)]
pub struct Filter {
    /// Only entries at or after this time.
    pub since: i64,
    pub user: Option<i64>,
    pub kind: Option<Kind>,
    /// The newest this many; 0 means all.
    pub limit: i64,
    /// Only entries written after the one with this id (0: all).
    pub after: i64,
}

/// The names in a JSON list of short lowercase names, such as the kinds
/// setting: `["sign_in", "sign_out"]`.
fn names(json: &str) -> Vec<&str> {
    json.split('"')
        .skip(1)
        .step_by(2)
        .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'))
        .collect()
}

impl Store {
    /// The kinds the board keeps.
    pub async fn activity_kinds(&self) -> Result<Vec<Kind>, StoreError> {
        Ok(match self.setting(KINDS_SETTING).await? {
            None => Kind::ALL.to_vec(),
            Some(json) => names(&json).into_iter().filter_map(Kind::from_name).collect(),
        })
    }

    /// Keeps only these kinds from now on.
    pub async fn set_activity_kinds(&self, kinds: &[Kind]) -> Result<(), StoreError> {
        let list: Vec<String> = kinds.iter().map(|k| format!("\"{}\"", k.name())).collect();
        self.set_setting(KINDS_SETTING, &format!("[{}]", list.join(", ")))
            .await
    }

    /// How many days entries are kept (at least 1).
    pub async fn activity_keep_days(&self) -> Result<i64, StoreError> {
        Ok(self
            .setting(KEEP_DAYS_SETTING)
            .await?
            .and_then(|v| v.trim().parse::<i64>().ok())
            .map_or(KEEP_DAYS, |d| d.clamp(1, MAX_KEEP_DAYS)))
    }

    pub async fn set_activity_keep_days(&self, days: i64) -> Result<(), StoreError> {
        self.set_setting(KEEP_DAYS_SETTING, &days.clamp(1, MAX_KEEP_DAYS).to_string())
            .await
    }

    /// Writes an entry, if its kind is kept. Says whether it was written.
    /// Writes an entry, its text cut to [`MAX_TEXT`] characters.
    pub async fn log_activity(&self, e: &Entry) -> Result<bool, StoreError> {
        if !self.activity_kinds().await?.contains(&e.kind) {
            return Ok(false);
        }
        sqlx::query(
            "INSERT INTO activity_log (at, user_id, connection, kind, related_id, text)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(now())
        .bind(e.user)
        .bind(e.connection.map(i64::from))
        .bind(e.kind.name())
        .bind(e.related)
        .bind(crate::shortened(&e.text, MAX_TEXT).as_ref())
        .execute(&self.pool)
        .await?;
        Ok(true)
    }

    /// The entries matching `filter`, oldest first.
    pub async fn activity(&self, filter: &Filter) -> Result<Vec<Row>, StoreError> {
        type Raw = (
            i64,
            i64,
            Option<i64>,
            Option<String>,
            Option<i64>,
            String,
            Option<i64>,
            String,
        );
        let limit = if filter.limit > 0 { filter.limit } else { -1 };
        let rows: Vec<Raw> = sqlx::query_as(
            "SELECT * FROM (
                 SELECT a.id, a.at, a.user_id,
                        COALESCE(u.username, CASE WHEN a.former = 1 THEN 'a former member' END) AS username,
                        a.connection, a.kind, a.related_id, a.text
                 FROM activity_log a LEFT JOIN users u ON u.id = a.user_id
                 WHERE a.at >= ?1 AND (?2 IS NULL OR a.user_id = ?2) AND (?3 IS NULL OR a.kind = ?3)
                   AND a.id > ?5
                 ORDER BY a.id DESC LIMIT ?4
             ) ORDER BY id",
        )
        .bind(filter.since)
        .bind(filter.user)
        .bind(filter.kind.map(Kind::name))
        .bind(limit)
        .bind(filter.after)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, at, user, username, connection, kind, related, text)| Row {
                id,
                at,
                user,
                username,
                connection: connection.and_then(|n| u32::try_from(n).ok()),
                kind,
                related,
                text,
            })
            .collect())
    }

    /// The newest entry's id (0: none yet), so a watcher can tell when
    /// the log grows, whoever wrote to it.
    pub async fn last_activity_id(&self) -> Result<i64, StoreError> {
        Ok(
            sqlx::query_scalar("SELECT COALESCE(MAX(id), 0) FROM activity_log")
                .fetch_one(&self.pool)
                .await?,
        )
    }

    /// Deletes entries older than `before`; says how many went.
    pub async fn prune_activity(&self, before: i64) -> Result<u64, StoreError> {
        Ok(sqlx::query("DELETE FROM activity_log WHERE at < ?")
            .bind(before)
            .execute(&self.pool)
            .await?
            .rows_affected())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_one_name() {
        for k in Kind::ALL {
            assert_eq!(Kind::from_name(k.name()), Some(k));
        }
        let mut names: Vec<&str> = Kind::ALL.iter().map(|k| k.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), Kind::ALL.len());
    }

    #[test]
    fn the_kinds_setting_is_read_leniently() {
        assert_eq!(names(r#"["login", "logout"]"#), ["login", "logout"]);
        assert_eq!(names(r#"[]"#), Vec::<&str>::new());
        assert_eq!(names(r#"["login", "Bad Name", "post"]"#), ["login", "post"]);
    }
}
