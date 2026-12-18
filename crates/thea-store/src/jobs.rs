//! The scheduler's jobs (M6 step 6.6, Q5): each job's timetable, whether it
//! is on, and how its last run went. Which jobs there are, and what they
//! do, is the server's business (`thea_server::scheduler`).

use crate::{Store, StoreError};
use sqlx::Row;
use std::fmt;

/// How often a job runs: plain choices, not cron lines (Q5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Every {
    Hour,
    Day,
    Week,
    Month,
}

impl Every {
    pub const ALL: [Every; 4] = [Every::Hour, Every::Day, Every::Week, Every::Month];

    pub fn name(self) -> &'static str {
        match self {
            Every::Hour => "hour",
            Every::Day => "day",
            Every::Week => "week",
            Every::Month => "month",
        }
    }

    /// "hourly", "daily", "weekly", "monthly".
    pub fn adverb(self) -> &'static str {
        match self {
            Every::Hour => "hourly",
            Every::Day => "daily",
            Every::Week => "weekly",
            Every::Month => "monthly",
        }
    }

    fn from_name(n: &str) -> Option<Every> {
        Every::ALL.into_iter().find(|e| e.name() == n || e.adverb() == n)
    }
}

/// The days of the week, Monday first (as `Timetable::day` counts).
pub const WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

/// The last day of the month a job may name: every month has it.
pub const LAST_MONTH_DAY: u32 = 28;

/// When a job runs, in the board's time zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timetable {
    pub every: Every,
    /// The minute of the hour (hourly) or of the day (the rest).
    pub minute: u32,
    /// The weekday, 0 being Monday (weekly), or the day of the month,
    /// 1 to 28 (monthly); 0 otherwise.
    pub day: u32,
}

impl Timetable {
    pub const fn daily(hour: u32, minute: u32) -> Timetable {
        Timetable {
            every: Every::Day,
            minute: hour * 60 + minute,
            day: 0,
        }
    }

    pub const fn hourly(minute: u32) -> Timetable {
        Timetable {
            every: Every::Hour,
            minute,
            day: 0,
        }
    }

    /// Whether the numbers fit the kind.
    pub fn valid(&self) -> bool {
        match self.every {
            Every::Hour => self.minute < 60 && self.day == 0,
            Every::Day => self.minute < 1440 && self.day == 0,
            Every::Week => self.minute < 1440 && self.day < 7,
            Every::Month => self.minute < 1440 && (1..=LAST_MONTH_DAY).contains(&self.day),
        }
    }

    /// Reads what [`Display`](fmt::Display) writes, leniently: "daily at
    /// 3:15", "weekly on Sunday at 04:00", "monthly on day 1 at 02:30",
    /// "hourly at :05" (or "hourly at 5").
    pub fn parse(text: &str) -> Result<Timetable, String> {
        let lower = text.trim().to_lowercase();
        let words: Vec<&str> = lower.split_whitespace().collect();
        let help = "Write it like \"daily at 03:15\", \"weekly on Sunday at 04:00\", \"monthly on day 1 at 02:30\" or \"hourly at :05\".";
        let Some(every) = words.first().and_then(|w| Every::from_name(w)) else {
            return Err(help.into());
        };
        let mut rest = &words[1..];
        let mut day = 0;
        if rest.first() == Some(&"on") {
            match every {
                Every::Week => {
                    let w = rest.get(1).ok_or(help)?;
                    let n = WEEKDAYS
                        .iter()
                        .position(|d| d.to_lowercase().starts_with(w) && w.len() >= 3)
                        .ok_or_else(|| format!("\"{w}\" is not a day of the week."))?;
                    day = u32::try_from(n).unwrap_or(0);
                    rest = &rest[2..];
                }
                Every::Month => {
                    let mut i = 1;
                    if rest.get(1) == Some(&"day") {
                        i = 2;
                    }
                    let w = rest.get(i).ok_or(help)?;
                    let n: u32 = w
                        .trim_end_matches(|c: char| c.is_ascii_alphabetic())
                        .parse()
                        .map_err(|_| help.to_string())?;
                    if !(1..=LAST_MONTH_DAY).contains(&n) {
                        return Err(format!(
                            "A monthly job runs on a day from 1 to {LAST_MONTH_DAY}, which every month has."
                        ));
                    }
                    day = n;
                    rest = &rest[i + 1..];
                }
                _ => return Err(help.into()),
            }
        } else if matches!(every, Every::Week) {
            return Err("Say which day: \"weekly on Sunday at 04:00\".".into());
        } else if matches!(every, Every::Month) {
            return Err("Say which day: \"monthly on day 1 at 02:30\".".into());
        }
        let minute = match rest {
            [] if every == Every::Hour => 0,
            [] => return Err("Say what time: \"daily at 03:15\".".into()),
            ["at", t] => read_time(t, every)?,
            _ => return Err(help.into()),
        };
        Ok(Timetable { every, minute, day })
    }
}

/// "03:15" or "3:15" (a time of day), or for hourly jobs ":05" or "5".
fn read_time(t: &str, every: Every) -> Result<u32, String> {
    let bad = || format!("\"{t}\" is not a time: write it as 24-hour hh:mm, like 03:15 or 21:30.");
    if every == Every::Hour {
        let m: u32 = t
            .trim_start_matches(':')
            .parse()
            .map_err(|_| format!("\"{t}\" is not a minute of the hour: write it like :05."))?;
        return if m < 60 {
            Ok(m)
        } else {
            Err(format!("\"{t}\" is not a minute of the hour: write it like :05."))
        };
    }
    let (h, m) = t.split_once(':').ok_or_else(bad)?;
    let h: u32 = h.parse().map_err(|_| bad())?;
    let m: u32 = m.parse().map_err(|_| bad())?;
    if h < 24 && m < 60 && t.len() <= 5 {
        Ok(h * 60 + m)
    } else {
        Err(bad())
    }
}

impl fmt::Display for Timetable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let time = format!("{:02}:{:02}", self.minute / 60, self.minute % 60);
        match self.every {
            Every::Hour => write!(f, "hourly at :{:02}", self.minute),
            Every::Day => write!(f, "daily at {time}"),
            Every::Week => {
                let d = WEEKDAYS.get(self.day as usize).copied().unwrap_or("Monday");
                write!(f, "weekly on {d} at {time}")
            }
            Every::Month => write!(f, "monthly on day {} at {time}", self.day),
        }
    }
}

/// One job's row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobState {
    pub name: String,
    pub enabled: bool,
    pub timetable: Timetable,
    /// When the board first knew the job, or its timetable last changed,
    /// or it was last turned on: runs are counted from here at the
    /// earliest, so nothing runs at once.
    pub since: i64,
    pub last_run: Option<i64>,
    pub last_ok: bool,
    pub last_text: String,
}

fn job_state(r: &sqlx::sqlite::SqliteRow) -> JobState {
    let every = Every::from_name(&r.get::<String, _>("every")).unwrap_or(Every::Day);
    JobState {
        name: r.get("name"),
        enabled: r.get::<i64, _>("enabled") != 0,
        timetable: Timetable {
            every,
            minute: u32::try_from(r.get::<i64, _>("minute")).unwrap_or(0),
            day: u32::try_from(r.get::<i64, _>("day")).unwrap_or(0),
        },
        since: r.get("since"),
        last_run: r.get("last_run"),
        last_ok: r.get::<i64, _>("last_ok") != 0,
        last_text: r.get("last_text"),
    }
}

impl Store {
    /// Makes a job's row with its first timetable, unless it is there.
    pub async fn ensure_job(&self, name: &str, first: Timetable, now: i64) -> Result<(), StoreError> {
        sqlx::query("INSERT OR IGNORE INTO jobs (name, every, minute, day, since) VALUES (?, ?, ?, ?, ?)")
            .bind(name)
            .bind(first.every.name())
            .bind(i64::from(first.minute))
            .bind(i64::from(first.day))
            .bind(now)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Every job's row, by name.
    pub async fn jobs(&self) -> Result<Vec<JobState>, StoreError> {
        let rows = sqlx::query("SELECT * FROM jobs ORDER BY name")
            .fetch_all(&self.pool)
            .await?;
        Ok(rows.iter().map(job_state).collect())
    }

    pub async fn job(&self, name: &str) -> Result<Option<JobState>, StoreError> {
        let row = sqlx::query("SELECT * FROM jobs WHERE name = ?")
            .bind(name)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.as_ref().map(job_state))
    }

    /// Turns a job on or off; false if there is no such job.
    pub async fn set_job_enabled(&self, name: &str, on: bool, now: i64) -> Result<bool, StoreError> {
        // Turned on, it counts from now: a job off for a month does not
        // run the moment it is back.
        let r = sqlx::query(
            "UPDATE jobs SET since = CASE WHEN ?1 AND enabled = 0 THEN ?2 ELSE since END, enabled = ?1 WHERE name = ?3",
        )
            .bind(on)
            .bind(now)
            .bind(name)
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected() == 1)
    }

    /// Sets a job's timetable; false if there is no such job.
    pub async fn set_job_timetable(&self, name: &str, t: Timetable, now: i64) -> Result<bool, StoreError> {
        if !t.valid() {
            return Ok(false);
        }
        // The next run counts from now, not from the last one under the
        // old timetable, which could put it in the past (the guide test's A24).
        let r = sqlx::query("UPDATE jobs SET every = ?, minute = ?, day = ?, since = ? WHERE name = ?")
            .bind(t.every.name())
            .bind(i64::from(t.minute))
            .bind(i64::from(t.day))
            .bind(now)
            .bind(name)
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected() == 1)
    }

    /// Writes down a run.
    /// Asks the running board to run a job at once (an add-on's, which
    /// only the board can run); false if there is no such job.
    pub async fn ask_job_run(&self, name: &str, now: i64) -> Result<bool, StoreError> {
        let r = sqlx::query("UPDATE jobs SET asked = ? WHERE name = ?")
            .bind(now)
            .bind(name)
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected() > 0)
    }

    /// Jobs asked to run at once, oldest request first.
    pub async fn asked_jobs(&self) -> Result<Vec<String>, StoreError> {
        let rows = sqlx::query("SELECT name FROM jobs WHERE asked IS NOT NULL ORDER BY asked")
            .fetch_all(&self.pool)
            .await?;
        Ok(rows.iter().map(|r| r.get("name")).collect())
    }

    /// Forgets the jobs whose names start with `prefix` (a removed
    /// add-on's, `trivia.`).
    /// Removes one job (an add-on's new version no longer has it).
    pub async fn remove_job(&self, name: &str) -> Result<bool, StoreError> {
        let r = sqlx::query("DELETE FROM jobs WHERE name = ?")
            .bind(name)
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected() > 0)
    }

    pub async fn remove_jobs(&self, prefix: &str) -> Result<u64, StoreError> {
        let pattern = format!("{}%", prefix.replace('%', "").replace('_', "\\_"));
        let r = sqlx::query("DELETE FROM jobs WHERE name LIKE ? ESCAPE '\\'")
            .bind(pattern)
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected())
    }

    /// Notes a run; its text cut to 300 characters.
    pub async fn record_job_run(&self, name: &str, at: i64, ok: bool, text: &str) -> Result<(), StoreError> {
        let text = crate::shortened(text, 300);
        let text = text.as_ref();
        sqlx::query("UPDATE jobs SET last_run = ?, last_ok = ?, last_text = ?, asked = NULL WHERE name = ?")
            .bind(at)
            .bind(ok)
            .bind(text)
            .bind(name)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

/// What [`Store::clear_expired`] took away.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cleared {
    /// Remember-me tokens past their date.
    pub tokens: u64,
    /// Sign-in attempts older than the activity log keeps (they hold
    /// addresses, which are not kept longer than the log).
    pub attempts: u64,
    /// Handles of removed members whose hold ran out.
    pub usernames: u64,
    /// Invitations used up or past their date.
    pub invites: u64,
}

impl Cleared {
    pub fn total(&self) -> u64 {
        self.tokens + self.attempts + self.usernames + self.invites
    }
}

impl Store {
    /// Takes away records nothing needs any more: see [`Cleared`].
    pub async fn clear_expired(&self, now: i64, attempts_before: i64) -> Result<Cleared, StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let mut run = async |sql: &'static str, t: i64| -> Result<u64, StoreError> {
            Ok(sqlx::query(sql).bind(t).execute(&mut *tx).await?.rows_affected())
        };
        let c = Cleared {
            tokens: run("DELETE FROM auth_tokens WHERE expires_at <= ?", now).await?,
            attempts: run("DELETE FROM sign_in_attempts WHERE at < ?", attempts_before).await?,
            usernames: run("DELETE FROM retired_usernames WHERE until <= ?", now).await?,
            // The newest row stays, so the next invitation never takes
            // a number the admin has already seen.
            invites: run(
                "DELETE FROM invites WHERE (uses_left <= 0 OR (expires_at IS NOT NULL AND expires_at <= ?))
                 AND id < (SELECT MAX(id) FROM invites)",
                now,
            )
            .await?,
        };
        tx.commit().await?;
        Ok(c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timetables_read_back_what_they_write() {
        let cases = [
            "hourly at :05",
            "daily at 03:15",
            "weekly on Sunday at 04:00",
            "monthly on day 28 at 23:59",
        ];
        for c in cases {
            let t = Timetable::parse(c).expect(c);
            assert!(t.valid(), "{c}");
            assert_eq!(t.to_string(), c);
        }
        assert_eq!(Timetable::parse("Daily at 3:15"), Ok(Timetable::daily(3, 15)));
        assert_eq!(Timetable::parse("hourly"), Ok(Timetable::hourly(0)));
        assert_eq!(Timetable::parse("hourly at 7"), Ok(Timetable::hourly(7)));
        let sun = Timetable::parse("weekly on sun at 4:00").expect("sun");
        assert_eq!(sun.day, 6);
        assert_eq!(Timetable::parse("monthly on 1st at 02:30").expect("1st").day, 1);
        for bad in [
            "",
            "now and then",
            "daily",
            "daily at 25:00",
            "daily at 3",
            "weekly at 04:00",
            "weekly on Funday at 04:00",
            "monthly on day 31 at 02:00",
            "hourly at :75",
        ] {
            assert!(Timetable::parse(bad).is_err(), "{bad}");
        }
    }
}
