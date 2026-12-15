//! The scheduler (M6 step 6.6, Q5): the board's own jobs, each on a plain
//! timetable (hourly, daily, weekly or monthly, in the board's time zone).
//! A job that was due while the board was stopped runs once when it
//! starts again. Each run is written to the job's row and to the activity
//! log; `thea-conf` and `thea-admin` turn jobs off, change their
//! timetables and run them at once. Add-ons' jobs come in M7.

use crate::activity::{self, Entry, Kind};
use crate::board::Board;
use crate::config::Config;
use crate::expiry::{self, Expiry};
use crate::facts;
use crate::removal::attachment_path;
use jiff::Timestamp;
use jiff::civil::Weekday;
use jiff::tz::TimeZone;
use std::path::Path;
use std::sync::{Arc, Weak};
use std::time::Duration;
use thea_store::Store;
use thea_store::jobs::{Every, JobState, Timetable};
use tracing::{info, warn};

/// One of the board's jobs.
#[derive(Debug, Clone, Copy)]
pub struct Job {
    /// Stored, and typed in `thea-admin job run <name>`: never changes.
    pub name: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    /// The timetable it starts with.
    pub first: Timetable,
}

/// Minute records older than this are folded into days.
pub const FOLD_DAYS: i64 = 100;
/// Uploads for letters never sent go after this long.
pub const UNSENT_SECONDS: i64 = 86_400;
/// Uploads left half done go after this long.
pub const PARTIAL_DAYS: i64 = 7;

pub const JOBS: [Job; 6] = [
    Job {
        name: "activity-log",
        title: "Prune the activity log",
        about: "Deletes activity log entries older than the log keeps (90 days unless set on the Activity log page).",
        first: Timetable::daily(3, 10),
    },
    Job {
        name: "time-records",
        title: "Fold old time records",
        about: "Members' time is counted a minute at a time; after 100 days the minutes are folded into one record a day. Totals stay the same.",
        first: Timetable::daily(3, 20),
    },
    Job {
        name: "end-dates",
        title: "Apply end dates",
        about: "Moves members past their end date to the template the board names for it, as their next sign-in would. Nothing happens when the board refuses them or does nothing.",
        first: Timetable::daily(0, 5),
    },
    Job {
        name: "attachments",
        title: "Clear unsent attachments",
        about: "Deletes files uploaded for letters not sent within a day, sealed files no letter needs, and uploads left half done for a week.",
        first: Timetable::daily(3, 30),
    },
    Job {
        name: "records",
        title: "Clear expired records",
        about: "Deletes remember-me tokens past their date, sign-in attempts older than the activity log keeps, used-up invitations, and holds on removed members' usernames that ran out.",
        first: Timetable::daily(3, 40),
    },
    Job {
        name: "backup",
        title: "Back up the board",
        about: "Makes a backup of the whole board, as Back up now does, and keeps the newest (7 unless set on the Backups page). Backups made by hand are never deleted.",
        first: Timetable::daily(4, 0),
    },
];

pub fn job(name: &str) -> Option<&'static Job> {
    JOBS.iter().find(|j| j.name == name)
}

/// The board's time zone, else the server's.
pub async fn board_time_zone(store: &Store) -> TimeZone {
    let name = facts::json_string(store.setting(facts::TIME_ZONE).await.ok().flatten().as_deref());
    facts::time_zone(None, name.as_deref())
}

/// The first time after `after` that `t` names, in `tz`.
pub fn next_run(t: Timetable, after: i64, tz: &TimeZone) -> i64 {
    let fallback = after + 3600;
    let Ok(start) = Timestamp::from_second(after).map(|s| s.to_zoned_datetime(tz.clone())) else {
        return fallback;
    };
    if t.every == Every::Hour {
        let Ok(hour) = start.with().minute(0).second(0).subsec_nanosecond(0).build() else {
            return fallback;
        };
        for h in 0..3 {
            let Ok(at) = hour.checked_add(jiff::Span::new().hours(h).minutes(i64::from(t.minute))) else {
                continue;
            };
            if at.timestamp().as_second() > after {
                return at.timestamp().as_second();
            }
        }
        return fallback;
    }
    let (hour, minute) = (t.minute / 60, t.minute % 60);
    let mut date = start.date();
    for _ in 0..70 {
        let fits = match t.every {
            Every::Hour | Every::Day => true,
            Every::Week => weekday_index(date.weekday()) == t.day,
            Every::Month => u32::try_from(date.day()).ok() == Some(t.day),
        };
        if fits {
            let at = date
                .at(
                    i8::try_from(hour).unwrap_or(0),
                    i8::try_from(minute).unwrap_or(0),
                    0,
                    0,
                )
                .to_zoned_datetime(tz.clone());
            if let Ok(at) = at
                && at.timestamp().as_second() > after
            {
                return at.timestamp().as_second();
            }
        }
        match date.tomorrow() {
            Ok(d) => date = d,
            Err(_) => break,
        }
    }
    fallback
}

fn weekday_index(w: Weekday) -> u32 {
    u32::try_from(w.to_monday_zero_offset()).unwrap_or(0)
}

/// A time as the admin reads it: "2026-12-17 03:10 CST".
pub fn when(t: i64, tz: &TimeZone) -> String {
    Timestamp::from_second(t)
        .map(|s| {
            s.to_zoned_datetime(tz.clone())
                .strftime("%Y-%m-%d %H:%M %Z")
                .to_string()
        })
        .unwrap_or_else(|_| t.to_string())
}

/// When `j` runs next.
pub fn next_of(j: &JobState, tz: &TimeZone) -> i64 {
    next_run(j.timetable, j.last_run.unwrap_or(j.since).max(j.since), tz)
}

/// Makes a row for every job the board does not know yet.
pub async fn ensure(store: &Store, now: i64) {
    for j in JOBS {
        if let Err(e) = store.ensure_job(j.name, j.first, now).await {
            warn!("scheduler: noting the job {}: {e}", j.name);
        }
    }
}

/// Runs every job that is on and due at `now`; says what each did.
pub async fn tick(store: &Store, config: &Config, now: i64) -> Vec<(&'static str, Result<String, String>)> {
    ensure(store, now).await;
    let tz = board_time_zone(store).await;
    let states = match store.jobs().await {
        Ok(s) => s,
        Err(e) => {
            warn!("scheduler: reading the jobs: {e}");
            return Vec::new();
        }
    };
    let mut ran = Vec::new();
    for j in JOBS {
        let Some(s) = states.iter().find(|s| s.name == j.name) else {
            continue;
        };
        if s.enabled && next_of(s, &tz) <= now {
            ran.push((j.name, run_job(store, config, j.name, now).await));
        }
    }
    ran
}

/// Runs one job now, whether on or off, and writes down how it went.
pub async fn run_job(store: &Store, config: &Config, name: &str, now: i64) -> Result<String, String> {
    let Some(j) = job(name) else {
        return Err(format!("There is no job called {name}."));
    };
    ensure(store, now).await;
    let r = match j.name {
        "activity-log" => prune_activity(store, now).await,
        "time-records" => fold_time(store, now).await,
        "end-dates" => end_dates(store, now).await,
        "attachments" => attachments(store, config, now).await,
        "records" => records(store, now).await,
        "backup" => crate::backup::scheduled(store, config).await,
        _ => Err("this job does nothing yet".to_string()),
    };
    let (ok, text) = match &r {
        Ok(t) => (true, t.clone()),
        Err(e) => (false, format!("Failed: {e}")),
    };
    if let Err(e) = store.record_job_run(j.name, now, ok, &text).await {
        warn!("scheduler: writing down {}: {e}", j.name);
    }
    if ok {
        info!(job = j.name, "{text}");
    } else {
        warn!(job = j.name, "{text}");
    }
    activity::log(store, Entry::new(Kind::Job, None, format!("{}: {text}", j.title))).await;
    r
}

fn words(e: thea_store::StoreError) -> String {
    e.to_string()
}

fn plural(n: u64, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

async fn prune_activity(store: &Store, now: i64) -> Result<String, String> {
    let days = store.activity_keep_days().await.map_err(words)?;
    let n = store.prune_activity(now - days * 86_400).await.map_err(words)?;
    Ok(match n {
        0 => format!("Nothing older than {days} days."),
        n => format!(
            "Deleted {} older than {days} days.",
            plural(n, "entry", "entries")
        ),
    })
}

async fn fold_time(store: &Store, now: i64) -> Result<String, String> {
    let n = store.fold_time(now - FOLD_DAYS * 86_400).await.map_err(words)?;
    Ok(match n {
        0 => "Nothing to fold.".into(),
        n => format!(
            "Folded {} into days.",
            plural(n, "old minute record", "old minute records")
        ),
    })
}

async fn end_dates(store: &Store, now: i64) -> Result<String, String> {
    let (mut moved, mut refused) = (Vec::new(), 0_u64);
    for id in store.users_past_end(now).await.map_err(words)? {
        let Some(u) = store.user(id).await.map_err(words)? else {
            continue;
        };
        match expiry::expire(store, &u, now, false).await {
            Expiry::Moved(t) => moved.push(format!("{} to {t}", u.username)),
            Expiry::Refused => refused += 1,
            Expiry::Carries => {}
        }
    }
    let mut said = match moved.len() {
        0 => "Nobody moved.".to_string(),
        _ => format!("Moved {}.", moved.join(", ")),
    };
    if refused > 0 {
        said.push_str(&format!(
            " {} past the end date, refused at sign-in.",
            plural(refused, "member is", "members are")
        ));
    }
    Ok(said)
}

/// A file's age at `now`, in seconds (0 when it cannot be told).
fn age(path: &Path, now: i64) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| now - i64::try_from(d.as_secs()).unwrap_or(now))
}

fn remove(path: &Path, problems: &mut Vec<String>) -> bool {
    match std::fs::remove_file(path) {
        Ok(()) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => {
            problems.push(format!("{}: {e}", path.display()));
            false
        }
    }
}

async fn attachments(store: &Store, config: &Config, now: i64) -> Result<String, String> {
    let mut problems = Vec::new();
    let mut gone = 0_u64;
    // Uploads for letters never sent, and the files only they needed.
    for h in store
        .clear_unsent_attachments(now - UNSENT_SECONDS)
        .await
        .map_err(words)?
    {
        gone += u64::from(remove(&attachment_path(config, &h), &mut problems));
    }
    // Sealed files no letter names: left by a removal or a crash.
    let folder = config.path(&config.paths.attachments);
    let mut found = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&folder) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.len() == 64
                && let Some(hash) = unhex(&name)
                && age(&e.path(), now) > UNSENT_SECONDS
            {
                found.push(hash);
            }
        }
    }
    for h in store.unused_attachments(found).await.map_err(words)? {
        gone += u64::from(remove(&attachment_path(config, &h), &mut problems));
    }
    // Uploads left half done, of files and of attachments.
    let mut partial = 0_u64;
    for dir in [
        folder.join(".incoming"),
        config.path(Path::new("files/.incoming")),
    ] {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "part") && age(&p, now) > PARTIAL_DAYS * 86_400 {
                partial += u64::from(remove(&p, &mut problems));
            }
        }
    }
    if !problems.is_empty() {
        return Err(format!("could not delete {}", problems.join("; ")));
    }
    Ok(match (gone, partial) {
        (0, 0) => "Nothing to clear.".into(),
        (g, 0) => format!(
            "Deleted {}.",
            plural(g, "unsent attachment", "unsent attachments")
        ),
        (0, p) => format!("Deleted {}.", plural(p, "half-done upload", "half-done uploads")),
        (g, p) => format!(
            "Deleted {} and {}.",
            plural(g, "unsent attachment", "unsent attachments"),
            plural(p, "half-done upload", "half-done uploads")
        ),
    })
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    (0..s.len())
        .step_by(2)
        .map(|i| s.get(i..i + 2).and_then(|b| u8::from_str_radix(b, 16).ok()))
        .collect()
}

async fn records(store: &Store, now: i64) -> Result<String, String> {
    let days = store.activity_keep_days().await.map_err(words)?;
    let c = store
        .clear_expired(now, now - days * 86_400)
        .await
        .map_err(words)?;
    if c.total() == 0 {
        return Ok("Nothing to clear.".into());
    }
    let mut parts = Vec::new();
    if c.tokens > 0 {
        parts.push(plural(c.tokens, "remember-me token", "remember-me tokens"));
    }
    if c.attempts > 0 {
        parts.push(plural(c.attempts, "sign-in attempt", "sign-in attempts"));
    }
    if c.invites > 0 {
        parts.push(plural(c.invites, "invitation", "invitations"));
    }
    if c.usernames > 0 {
        parts.push(plural(c.usernames, "held username", "held usernames"));
    }
    Ok(format!("Deleted {}.", parts.join(", ")))
}

/// How often the scheduler looks at the clock.
const EVERY: Duration = Duration::from_secs(30);

/// Runs the scheduler for as long as the board is there.
pub async fn run(board: Weak<Board>) {
    let mut tick_ = tokio::time::interval(EVERY);
    loop {
        tick_.tick().await;
        let Some(b) = board.upgrade() else {
            return;
        };
        let b: Arc<Board> = b;
        let now = thea_store::now();
        tick(&b.store, &b.config, now).await;
        addon_tick(&b, now).await;
        crate::publish::publish_due(&b.store, &b.config, now).await;
    }
}

/// The longest an add-on job's own words are kept.
const MAX_JOB_TEXT: usize = 300;

/// Runs the add-ons' jobs that are due, and every job asked for from
/// thea-conf or thea-admin (M7 step 7.4). Only the running board can run
/// an add-on's job; one whose add-on is not running fails and says so.
pub async fn addon_tick(board: &Arc<Board>, now: i64) {
    let store = &board.store;
    let jobs = board.addons.jobs();
    for (addon, _, j) in &jobs {
        let first = Timetable::parse(&j.when).unwrap_or(Timetable::daily(4, 0));
        if let Err(e) = store.ensure_job(&format!("{addon}.{}", j.name), first, now).await {
            warn!("scheduler: noting {addon}.{}: {e}", j.name);
        }
    }
    let tz = board_time_zone(store).await;
    let (Ok(states), Ok(asked)) = (store.jobs().await, store.asked_jobs().await) else {
        return;
    };
    for (addon, title, j) in &jobs {
        let name = format!("{addon}.{}", j.name);
        let Some(s) = states.iter().find(|s| s.name == name) else {
            continue;
        };
        if (s.enabled && next_of(s, &tz) <= now) || asked.contains(&name) {
            run_addon_job(board, addon, title, j, now).await;
        }
    }
    for name in asked {
        if job(&name).is_some() {
            let _ = run_job(store, &board.config, &name, now).await;
        } else if !jobs.iter().any(|(a, _, j)| format!("{a}.{}", j.name) == name) {
            let text = "Failed: its add-on is not running.";
            let _ = store.record_job_run(&name, now, false, text).await;
            activity::log(store, Entry::new(Kind::Job, None, format!("{name}: {text}"))).await;
        }
    }
}

async fn run_addon_job(board: &Arc<Board>, addon: &str, title: &str, j: &thea_addon::JobDecl, now: i64) {
    let short = j.name.clone();
    let r = match board.addons.act(board, addon, move |i| i.run_job(&short)).await {
        Some(Ok(text)) => Ok(text.chars().take(MAX_JOB_TEXT).collect::<String>()),
        Some(Err(e)) => Err(e.to_string()),
        None => Err("its add-on stopped working".into()),
    };
    let (ok, text) = match r {
        Ok(t) => (true, t),
        Err(e) => (false, format!("Failed: {e}")),
    };
    let name = format!("{addon}.{}", j.name);
    if let Err(e) = board.store.record_job_run(&name, now, ok, &text).await {
        warn!("scheduler: writing down {name}: {e}");
    }
    if ok {
        info!(job = %name, "{text}");
    } else {
        warn!(job = %name, "{text}");
    }
    let what = format!("{title}: {}: {text}", j.title);
    activity::log(&board.store, Entry::new(Kind::Job, None, what)).await;
}

/// A job as the admin sees it: the board's own, or an add-on's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Described {
    pub name: String,
    pub title: String,
    pub about: String,
    /// An add-on's: only the running board runs it.
    pub addon: bool,
}

/// Every job: the board's own in order, then the add-ons' the board has
/// met (their rows are made when the add-on runs), by name.
pub async fn described(store: &Store, config: &Config) -> Vec<Described> {
    let mut all: Vec<Described> = JOBS
        .iter()
        .map(|j| Described {
            name: j.name.into(),
            title: j.title.into(),
            about: j.about.into(),
            addon: false,
        })
        .collect();
    for s in store.jobs().await.unwrap_or_default() {
        let Some((addon, short)) = s.name.split_once('.') else {
            continue;
        };
        let manifest = crate::addons::manifest(config, addon).ok();
        let decl = manifest
            .as_ref()
            .and_then(|m| m.jobs.iter().find(|j| j.name == short));
        all.push(Described {
            title: match (&manifest, decl) {
                (Some(m), Some(j)) => format!("{}: {}", m.title, j.title),
                _ => s.name.clone(),
            },
            about: decl.map_or_else(|| "Its add-on is not installed now.".into(), |j| j.about.clone()),
            name: s.name,
            addon: true,
        });
    }
    all
}

/// Asks the running board to run a job now (thea-conf's Run now,
/// `thea-admin job run`). Jobs run only inside the open board, never
/// without it (the admin's rule: nothing of the board runs while its window
/// is closed), so this is refused while the board is stopped.
pub async fn ask_running(store: &Store, config: &Config, name: &str, now: i64) -> Result<String, String> {
    if !crate::lock::running(&config.dir) {
        return Err(
            "The board isn't running, and jobs run only inside it. Start the board, then try again.".into(),
        );
    }
    ask(store, name, now).await
}

/// Asks the running board to run a job now: the only way for an add-on's
/// job, whose add-on runs inside the board.
pub async fn ask(store: &Store, name: &str, now: i64) -> Result<String, String> {
    if store.ask_job_run(name, now).await.map_err(words)? {
        Ok("Asked the board to run it; it does within a minute.".into())
    } else {
        Err(format!("There is no job called {name}."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> i64 {
        s.parse::<Timestamp>().expect("time").as_second()
    }

    #[test]
    fn the_next_run_follows_the_timetable_in_the_board_time_zone() {
        let chicago = TimeZone::get("America/Chicago").expect("zone");
        // 2026-12-16 is a Wednesday; Chicago is six hours behind UTC.
        let wed_noon = at("2026-12-16T18:00:00Z");
        let daily = Timetable::daily(3, 10);
        assert_eq!(next_run(daily, wed_noon, &chicago), at("2026-12-17T09:10:00Z"));
        let just_before = at("2026-12-17T09:09:59Z");
        assert_eq!(next_run(daily, just_before, &chicago), at("2026-12-17T09:10:00Z"));
        assert_eq!(
            next_run(daily, at("2026-12-17T09:10:00Z"), &chicago),
            at("2026-12-18T09:10:00Z")
        );
        assert_eq!(
            next_run(Timetable::hourly(5), wed_noon, &chicago),
            at("2026-12-16T18:05:00Z")
        );
        assert_eq!(
            next_run(Timetable::hourly(5), at("2026-12-16T18:05:00Z"), &chicago),
            at("2026-12-16T19:05:00Z")
        );
        let sunday = Timetable::parse("weekly on Sunday at 04:00").expect("t");
        assert_eq!(next_run(sunday, wed_noon, &chicago), at("2026-12-20T10:00:00Z"));
        let first = Timetable::parse("monthly on day 1 at 02:30").expect("t");
        assert_eq!(next_run(first, wed_noon, &chicago), at("2027-01-01T08:30:00Z"));
    }

    #[test]
    fn every_job_has_a_valid_first_timetable_and_a_unique_name() {
        let mut names: Vec<&str> = JOBS.iter().map(|j| j.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), JOBS.len());
        assert!(JOBS.iter().all(|j| j.first.valid()));
    }
}
