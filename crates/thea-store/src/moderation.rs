//! Reports, and what they hide (community moderation). A member reports
//! something once, with a reason; when [`Store::report_limit`] members
//! have, it is hidden from members until the admin looks at it and says
//! it is fine, which clears the reports. Profiles are the first kind of
//! thing reported; [`What`] grows as others follow.

use crate::{Store, StoreError, now};
use sqlx::Row;

/// How many reports hide something; 0: none, the admin decides alone.
pub const LIMIT_SETTING: &str = "moderation.report_limit";
pub const REPORT_LIMIT: i64 = 3;
pub const MAX_REPORT_LIMIT: i64 = 100;
/// The longest reason.
pub const MAX_REASON: usize = 200;

/// What kind of thing is reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    /// A member's profile: their picture and what they wrote about
    /// themselves. The target is the member's id.
    Profile,
}

impl What {
    pub fn name(self) -> &'static str {
        match self {
            What::Profile => "profile",
        }
    }

    pub fn from_name(name: &str) -> Option<What> {
        (name == "profile").then_some(What::Profile)
    }
}

/// One report, as the admin reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// Their handle (a removed member's reports go with them).
    pub reporter: String,
    pub reason: String,
    pub at: i64,
}

/// Something reported or hidden.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reported {
    pub what: What,
    pub target: i64,
    /// What it is called: the member's handle for a profile.
    pub name: String,
    /// Hidden since, if it is.
    pub hidden: Option<i64>,
    /// Oldest first.
    pub reports: Vec<Report>,
}

/// What a report did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filed {
    /// Taken; `hidden` when this report was the one that hid it.
    Taken { count: i64, hidden: bool },
    /// This member had already reported it.
    Already,
}

impl Store {
    /// How many reports hide something (0: never by reports alone).
    pub async fn report_limit(&self) -> Result<i64, StoreError> {
        Ok(self
            .setting(LIMIT_SETTING)
            .await?
            .and_then(|v| v.trim().parse::<i64>().ok())
            .map_or(REPORT_LIMIT, |n| n.clamp(0, MAX_REPORT_LIMIT)))
    }

    pub async fn set_report_limit(&self, n: i64) -> Result<(), StoreError> {
        self.set_setting(LIMIT_SETTING, &n.clamp(0, MAX_REPORT_LIMIT).to_string())
            .await
    }

    /// Files a report; the reason is trimmed and checked by the member.
    pub async fn report(
        &self,
        what: What,
        target: i64,
        reporter: i64,
        reason: &str,
    ) -> Result<Filed, StoreError> {
        let limit = self.report_limit().await?;
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let at = now();
        let new = sqlx::query(
            "INSERT OR IGNORE INTO reports (what, target, reporter, reason, at) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(what.name())
        .bind(target)
        .bind(reporter)
        .bind(reason)
        .bind(at)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if new == 0 {
            return Ok(Filed::Already);
        }
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM reports WHERE what = ? AND target = ?")
            .bind(what.name())
            .bind(target)
            .fetch_one(&mut *tx)
            .await?;
        let mut hidden = false;
        if limit > 0 && count >= limit {
            hidden = sqlx::query("INSERT OR IGNORE INTO hidden (what, target, since) VALUES (?, ?, ?)")
                .bind(what.name())
                .bind(target)
                .bind(at)
                .execute(&mut *tx)
                .await?
                .rows_affected()
                > 0;
        }
        tx.commit().await?;
        Ok(Filed::Taken { count, hidden })
    }

    pub async fn is_hidden(&self, what: What, target: i64) -> Result<bool, StoreError> {
        Ok(
            sqlx::query_scalar::<_, i64>("SELECT 1 FROM hidden WHERE what = ? AND target = ?")
                .bind(what.name())
                .bind(target)
                .fetch_optional(&self.pool)
                .await?
                .is_some(),
        )
    }

    /// Every hidden target of this kind.
    pub async fn hidden(&self, what: What) -> Result<Vec<i64>, StoreError> {
        Ok(sqlx::query_scalar("SELECT target FROM hidden WHERE what = ?")
            .bind(what.name())
            .fetch_all(&self.pool)
            .await?)
    }

    /// Hides it now, whatever the reports (the admin's own choice).
    pub async fn hide(&self, what: What, target: i64) -> Result<bool, StoreError> {
        Ok(
            sqlx::query("INSERT OR IGNORE INTO hidden (what, target, since) VALUES (?, ?, ?)")
                .bind(what.name())
                .bind(target)
                .bind(now())
                .execute(&self.pool)
                .await?
                .rows_affected()
                > 0,
        )
    }

    /// Everything reported or hidden, the most reported first.
    pub async fn reported(&self) -> Result<Vec<Reported>, StoreError> {
        let rows = sqlx::query(
            "SELECT r.what, r.target, u.username AS reporter, r.reason, r.at FROM reports r
             JOIN users u ON u.id = r.reporter ORDER BY r.at",
        )
        .fetch_all(&self.pool)
        .await?;
        let mut out: Vec<Reported> = Vec::new();
        let hidden = sqlx::query("SELECT what, target, since FROM hidden")
            .fetch_all(&self.pool)
            .await?;
        for r in &rows {
            let Some(what) = What::from_name(r.get("what")) else {
                continue;
            };
            let i = entry(&mut out, what, r.get("target"));
            out[i].reports.push(Report {
                reporter: r.get("reporter"),
                reason: r.get("reason"),
                at: r.get("at"),
            });
        }
        for h in &hidden {
            let Some(what) = What::from_name(h.get("what")) else {
                continue;
            };
            let i = entry(&mut out, what, h.get("target"));
            out[i].hidden = Some(h.get("since"));
        }
        for r in &mut out {
            r.name = match r.what {
                What::Profile => self
                    .user(r.target)
                    .await?
                    .map_or_else(|| format!("member {}", r.target), |u| u.username),
            };
        }
        out.sort_by_key(|r| (std::cmp::Reverse(r.reports.len()), r.name.to_lowercase()));
        Ok(out)
    }

    /// The admin has looked: the reports go and it is shown again. Says
    /// how many reports there were.
    pub async fn clear_reports(&self, what: What, target: i64) -> Result<u64, StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let n = sqlx::query("DELETE FROM reports WHERE what = ? AND target = ?")
            .bind(what.name())
            .bind(target)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        sqlx::query("DELETE FROM hidden WHERE what = ? AND target = ?")
            .bind(what.name())
            .bind(target)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(n)
    }
}

/// Where this target is in `out`, added if new.
fn entry(out: &mut Vec<Reported>, what: What, target: i64) -> usize {
    if let Some(i) = out.iter().position(|r| r.what == what && r.target == target) {
        return i;
    }
    out.push(Reported {
        what,
        target,
        name: String::new(),
        hidden: None,
        reports: Vec::new(),
    });
    out.len() - 1
}

/// "1 report", "3 reports".
pub fn reports_words(n: u64) -> String {
    if n == 1 {
        "1 report".into()
    } else {
        format!("{n} reports")
    }
}
