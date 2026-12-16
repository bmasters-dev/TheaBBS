//! The Cloud Nine BBS demo: fills a board made with `thea-admin init`
//! with six months of made-up but lively life, as if a busy board had
//! been running all that while. Everything goes in through `thea_store`
//! and the server's own rules (`thea_server`), and where the store has no
//! way to say "this happened in March", the times are set afterwards with
//! SQL of our own against the board's schema.
//!
//! Deterministic: the same seed makes the same board (apart from the
//! passwords nobody needs, and the codes of invitations).

pub mod chat;
pub mod extras;
pub mod files;
pub mod forums;
pub mod media;
pub mod members;
pub mod people;
pub mod rng;
pub mod words;

use people::{Role, Spec};
use rng::Rng;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePool, SqlitePoolOptions};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use thea_server::config::Config;
use thea_store::Store;
use thea_store::activity::Kind;

pub type R<T> = Result<T, String>;

/// The default seed: the same board every time.
pub const SEED: u64 = 9;
/// The board setting that says the demo has filled the board.
pub const FILLED: &str = "demo.cloud_nine";
/// How long the board has been running, in days.
pub const HISTORY_DAYS: i64 = 184;

pub(crate) fn db(e: sqlx::Error) -> String {
    format!("database: {e}")
}

pub(crate) fn st(e: thea_store::StoreError) -> String {
    e.to_string()
}

#[derive(Debug, Clone)]
pub struct Options {
    pub board: PathBuf,
    pub media: Option<PathBuf>,
    pub seed: u64,
    /// Say what is being done, step by step.
    pub verbose: bool,
    /// The moment the board's history ends: now, unless a test says.
    pub now: Option<i64>,
}

/// One member, as the demo made them.
#[derive(Debug, Clone)]
pub struct Person {
    pub spec: Spec,
    pub id: i64,
    pub joined_at: i64,
    /// Each visit's start and end, oldest first.
    pub visits: Vec<(i64, i64)>,
    pub address: String,
    pub has_picture: bool,
}

impl Person {
    pub fn name(&self) -> &'static str {
        self.spec.username
    }

    /// Approved and able to do things: not waiting, not the spammer.
    pub fn active(&self) -> bool {
        matches!(self.spec.role, Role::Admin | Role::Demo | Role::Member)
    }
}

/// An activity-log entry, written at the end in time order.
#[derive(Debug, Clone)]
pub struct LogRow {
    pub at: i64,
    pub user: Option<i64>,
    pub connection: Option<i64>,
    pub kind: Kind,
    pub related: Option<i64>,
    pub text: String,
}

/// What a run made: counts by what, for the summary.
pub type Summary = BTreeMap<String, i64>;

#[derive(Debug)]
pub struct Demo {
    pub store: Store,
    pub db: SqlitePool,
    pub config: Config,
    pub rng: Rng,
    pub now: i64,
    pub start: i64,
    /// The start of today in the board's time zone (the computer's).
    pub today: i64,
    pub people: Vec<Person>,
    pub log: Vec<LogRow>,
    pub counts: Summary,
    pub media: Option<PathBuf>,
    pub verbose: bool,
}

impl Demo {
    pub fn say(&self, what: &str) {
        if self.verbose {
            println!("thea-demo: {what}");
        }
    }

    pub fn count(&mut self, what: &str, n: i64) {
        *self.counts.entry(what.to_string()).or_default() += n;
    }

    pub fn person(&self, username: &str) -> &Person {
        self.people
            .iter()
            .find(|p| p.name().eq_ignore_ascii_case(username))
            .unwrap_or(&self.people[0])
    }

    pub fn index(&self, username: &str) -> usize {
        self.people
            .iter()
            .position(|p| p.name().eq_ignore_ascii_case(username))
            .unwrap_or(0)
    }

    pub fn admin(&self) -> &Person {
        &self.people[0]
    }

    pub fn note(
        &mut self,
        at: i64,
        kind: Kind,
        user: Option<i64>,
        related: Option<i64>,
        text: impl Into<String>,
    ) {
        self.log.push(LogRow {
            at,
            user,
            connection: None,
            kind,
            related,
            text: text.into(),
        });
    }

    /// An entry by a member on a visit: with a connection number, as the
    /// board writes them.
    pub fn note_on(&mut self, at: i64, kind: Kind, p: usize, related: Option<i64>, text: impl Into<String>) {
        let connection = self.connection_at(p, at);
        self.log.push(LogRow {
            at,
            user: Some(self.people[p].id),
            connection,
            kind,
            related,
            text: text.into(),
        });
    }

    /// The connection number of member `p`'s visit at `at`: the same all
    /// visit long.
    fn connection_at(&self, p: usize, at: i64) -> Option<i64> {
        let v = self.people[p]
            .visits
            .iter()
            .position(|(s, e)| *s <= at && at <= *e)?;
        Some(1 + ((self.people[p].id * 7 + v as i64 * 3) % 6))
    }

    /// A moment in one of member `p`'s visits between `after` and
    /// `before`, if they visited then.
    pub fn moment(&mut self, p: usize, after: i64, before: i64) -> Option<i64> {
        let fits: Vec<(i64, i64)> = self.people[p]
            .visits
            .iter()
            .filter(|(s, e)| *e > after && *s < before)
            .map(|(s, e)| ((*s).max(after), (*e).min(before)))
            .filter(|(s, e)| e > s)
            .collect();
        if fits.is_empty() {
            return None;
        }
        let (s, e) = fits[self.rng.below(fits.len())];
        Some(self.rng.range(s + 30, (e - 30).max(s + 30)))
    }

    /// The first moment member `p` was on at or after `after`.
    pub fn next_moment(&mut self, p: usize, after: i64) -> Option<i64> {
        let (s, e) = *self.people[p].visits.iter().find(|(_, e)| *e > after)?;
        let s = s.max(after);
        Some(self.rng.range(s + 30, (e - 30).max(s + 30)))
    }

    /// A member chosen by how busy they are, more often those who like
    /// `likes`; never one of `not`.
    pub fn someone(&mut self, likes: Option<words::Topic>, not: &[usize]) -> usize {
        let weights: Vec<f64> = self
            .people
            .iter()
            .enumerate()
            .map(|(i, p)| {
                if !p.active() || not.contains(&i) {
                    0.0
                } else if likes.is_some_and(|t| t == p.spec.likes) {
                    p.spec.weight * 3.0
                } else {
                    p.spec.weight
                }
            })
            .collect();
        self.rng.weighted(&weights)
    }

    /// Someone who was on between `after` and `before`, and the moment.
    pub fn someone_on(
        &mut self,
        likes: Option<words::Topic>,
        not: &[usize],
        after: i64,
        before: i64,
    ) -> Option<(usize, i64)> {
        for _ in 0..40 {
            let p = self.someone(likes, not);
            if let Some(t) = self.moment(p, after, before) {
                return Some((p, t));
            }
        }
        None
    }

    /// Sets a column of one row to a time, with our own SQL (the store
    /// stamps rows with the moment they are written).
    pub async fn set_time(&self, table: &'static str, column: &'static str, id: i64, at: i64) -> R<()> {
        let sql = format!("UPDATE {table} SET {column} = ? WHERE id = ?");
        // Only our own table and column names go in, never anything read.
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(at)
            .bind(id)
            .execute(&self.db)
            .await
            .map_err(db)?;
        Ok(())
    }

    /// Writes the activity log, oldest first, so ids follow time.
    async fn write_log(&mut self) -> R<()> {
        self.log.sort_by_key(|r| r.at);
        let mut tx = self.db.begin().await.map_err(db)?;
        for r in &self.log {
            let text: String = r.text.chars().take(thea_store::activity::MAX_TEXT).collect();
            sqlx::query(
                "INSERT INTO activity_log (at, user_id, connection, kind, related_id, text) VALUES (?, ?, ?, ?, ?, ?)",
            )
            .bind(r.at)
            .bind(r.user)
            .bind(r.connection)
            .bind(r.kind.name())
            .bind(r.related)
            .bind(text)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        let n = self.log.len() as i64;
        self.count("activity-log entries", n);
        Ok(())
    }
}

/// The start of the day `t` is in, in this computer's time zone (the
/// board's, unless its admin set another).
pub fn local_midnight(t: i64) -> i64 {
    let offset = jiff::Timestamp::from_second(t)
        .map(|ts| jiff::tz::TimeZone::system().to_offset(ts).seconds())
        .unwrap_or(0);
    let local = t + i64::from(offset);
    local - local.rem_euclid(86_400) - i64::from(offset)
}

/// Opens our own connection to the board's database, beside the store's.
async fn pool(path: &Path) -> R<SqlitePool> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .foreign_keys(true)
        .busy_timeout(std::time::Duration::from_secs(10));
    SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .map_err(db)
}

/// Fills the board in `o.board`. Refuses a board already filled, and one
/// that is running.
pub async fn run(o: &Options) -> R<Summary> {
    let toml = o.board.join("thea-server.toml");
    if !toml.exists() {
        return Err(format!(
            "{} is not a board folder (there is no thea-server.toml): make one with `thea-admin init` first",
            o.board.display()
        ));
    }
    let _lock = thea_server::lock::hold(&o.board)?;
    let config = Config::load(&toml)?;
    let database = config.path(&config.paths.database);
    if !database.exists() {
        return Err(format!("there is no database at {}", database.display()));
    }
    let store = Store::open(&database)
        .await
        .map_err(|e| format!("database: {e}"))?;
    if store.setting(FILLED).await.map_err(st)?.is_some() {
        return Err(format!(
            "the board in {} is a Cloud Nine demo already: thea-demo fills a board once. Make a new one with `thea-admin init` to run it again.",
            o.board.display()
        ));
    }
    if let Some(u) = store.user_by_username(people::ADMIN).await.map_err(st)? {
        return Err(format!(
            "the board in {} has a member called {} already: thea-demo fills a new, empty board only",
            o.board.display(),
            u.username
        ));
    }
    if store.user_count().await.map_err(st)? > 0 {
        return Err(format!(
            "the board in {} has members already: thea-demo fills a new, empty board only",
            o.board.display()
        ));
    }
    let db = pool(&database).await?;
    let now = o.now.unwrap_or_else(thea_store::now);
    let mut d = Demo {
        store,
        db,
        config,
        rng: Rng::new(o.seed),
        now,
        start: now - HISTORY_DAYS * 86_400,
        today: local_midnight(now),
        people: Vec::new(),
        log: Vec::new(),
        counts: Summary::new(),
        media: o.media.clone(),
        verbose: o.verbose,
    };
    if let Some(m) = &o.media
        && !m.is_dir()
    {
        return Err(format!("the media folder {} isn't there", m.display()));
    }
    d.say("settings, templates, flags and profile fields");
    members::board_settings(&mut d).await?;
    d.say("members and their visits");
    members::make(&mut d).await?;
    d.say("forums");
    forums::fill(&mut d).await?;
    d.say("file libraries");
    files::fill(&mut d).await?;
    d.say("chat rooms");
    chat::fill(&mut d).await?;
    d.say("reports, mail, credits, add-ons and documents");
    extras::fill(&mut d).await?;
    members::finish(&mut d).await?;
    d.write_log().await?;
    d.store
        .set_setting(FILLED, &format!("{{\"seed\": {}, \"at\": {now}}}", o.seed))
        .await
        .map_err(st)?;
    d.db.close().await;
    d.store.close().await;
    Ok(d.counts)
}
