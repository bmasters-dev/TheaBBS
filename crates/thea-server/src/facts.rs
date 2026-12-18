//! What a screen may know about the member (docs/expressions.md §3).
//!
//! A table of typed values and the member's flags is built before each
//! resolve by [`build`]. Conditions are evaluated against it with
//! `thea-expr`, and placeholders show its values as text, with an
//! optional format. Times are in the member's time zone: their own if they
//! set one, else the board's ([`TIME_ZONE`]), else the server's.

use crate::session::Visitor;
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use thea_expr::check::{Type, builtin};
use thea_expr::{Env, Value, format};
use thea_screen::placeholder::Values;
use thea_screen::resolve::Facts;
use thea_screen::types::{Fit, Item};
use thea_store::permissions::{ADMIN_POWERS, default_expression};
use thea_store::{Allowance, User};

/// Board setting: the board's time zone, a JSON string such as
/// `"Europe/London"`. Without it, the server's own zone is used.
pub const TIME_ZONE: &str = "board.time_zone";
/// Board setting: the age at which `session.adult` is true (JSON number).
pub const ADULT_AGE: &str = "board.adult_age";
pub const DEFAULT_ADULT_AGE: i64 = 18;

#[derive(Debug, Clone)]
pub struct Table {
    pub values: BTreeMap<String, Value>,
    /// The member's flags, lower case.
    pub flags: BTreeSet<String>,
    pub now: i64,
    pub tz: TimeZone,
    /// Images made for this member, by name (`generated:<name>`).
    pub generated: BTreeMap<String, Arc<Vec<u8>>>,
    /// What the board's add-ons declare (M7 step 7.3).
    pub schema: Arc<thea_expr::Declared>,
    /// Add-on functions' answers, by [`call_key`], asked before resolving.
    pub calls: BTreeMap<String, Value>,
    /// Items add-ons made for `Generated(plugin, args)`, asked before.
    pub made: BTreeMap<(String, String), Vec<Item>>,
}

/// How an add-on function's answer is found again: `trivia.rank(["Bob"])`.
pub fn call_key(name: &str, args: &[Value]) -> String {
    format!("{name}{args:?}")
}

impl Default for Table {
    fn default() -> Table {
        Table {
            values: BTreeMap::new(),
            flags: BTreeSet::new(),
            now: 0,
            tz: TimeZone::UTC,
            generated: BTreeMap::new(),
            schema: Arc::default(),
            calls: BTreeMap::new(),
            made: BTreeMap::new(),
        }
    }
}

/// Everything the session knows that screens may ask about.
#[derive(Debug)]
pub struct Inputs<'a> {
    pub now: i64,
    pub tz: TimeZone,
    pub board_name: &'a str,
    pub board_admin: &'a str,
    pub join_mode: &'a str,
    /// The board takes guests.
    pub guests: bool,
    /// Locked things are hidden rather than grayed out.
    pub hide_locked: bool,
    /// This call is a guest's.
    pub guest: bool,
    pub adult_age: i64,
    pub min_terminal: &'a str,
    pub online: usize,
    pub users: i64,
    pub visits_today: i64,
    pub visitor: &'a Visitor,
    pub new_member: bool,
    pub minutes_on: u64,
    /// Time ran out (M6 step 6.2).
    pub out_of_time: bool,
    /// Credits (M6 step 6.3).
    pub balance: i64,
    /// The connection number, once signed in.
    pub connection: Option<u32>,
    pub user: Option<&'a User>,
    /// When the member last visited before this visit.
    pub previous_visit: Option<i64>,
    pub form: &'a BTreeMap<String, String>,
    /// The member's effective allowances (missing ones are unlimited).
    pub allowances: &'a [Allowance],
    /// What the member used in each period of
    /// [`thea_store::templates::PERIODS`], in that order.
    pub used: [Usage; 5],
    /// Download bytes carried over from the last day, week and month
    /// (D-72), in the order of the periods; 0 for the others.
    pub carried: [i64; 5],
    /// The member's approved uploads: (bytes, files), for ratios.
    pub uploaded: (i64, i64),
    /// Custom profile fields, `user.field.<key>`.
    pub fields: &'a [(String, String)],
    /// The admin powers' expressions (`admin.users` → `admin`); a power
    /// not listed has its default.
    pub powers: &'a [(String, String)],
}

/// Fills a table with every name of expressions.md §3 that the board knows.
/// Allowances are blank (unlimited) and credits 0 until M6; mail is 0
/// until M4 step 4.8. Message counts are filled in by the session, which
/// knows which forums the member may read.
pub fn build(i: &Inputs) -> Table {
    let mut t = Table {
        tz: i.tz.clone(),
        ..Table::default()
    };
    t.clock(i.now);
    t.set("bbs.name", i.board_name);
    t.set("bbs.admin", i.board_admin);
    t.set("bbs.join_mode", i.join_mode);
    t.set("bbs.guests", i.guests);
    t.set("bbs.hide_locked", i.hide_locked);
    t.set("bbs.online", i.online);
    t.set("bbs.users", i.users);
    t.set("bbs.visits_today", i.visits_today);
    t.set("bbs.files", 0i64);
    t.set("bbs.messages", 0i64);
    // Filled in by the session, which knows who's online (paging, M4 4.5).
    t.set("bbs.admin_available", false);

    let c = i.visitor;
    let version = c.terminal.split_whitespace().last().unwrap_or("");
    t.set("client.version", version);
    t.set("client.os", &c.os);
    t.set("client.current", at_least(version, i.min_terminal));
    t.set("client.window_width", c.window.0);
    t.set("client.window_height", c.window.1);

    t.set("session.new_member", i.new_member);
    t.set("session.guest", i.guest);
    t.set("session.local", c.local);
    t.set("session.minutes_on", i.minutes_on);
    if let Some(n) = i.connection {
        t.set("session.connection", n);
    }
    t.set("session.out_of_time", i.out_of_time);
    t.set("session.new_mail", false);
    for (k, v) in i.form {
        t.set(k, v);
    }
    let Some(u) = i.user else {
        t.set("session.expired", false);
        t.set("session.adult", false);
        for p in ADMIN_POWERS {
            t.set(&format!("user.may.{p}"), false);
        }
        return t;
    };

    for f in &u.flags {
        t.add_flag(f);
    }
    t.set(
        "user.flags",
        Value::List(u.flags.iter().map(|f| Value::Text(f.clone())).collect()),
    );
    t.set("user.id", u.id);
    t.set("user.username", &u.username);
    t.set("user.approved", u.approved);
    t.set("user.two_step", u.two_step);
    t.set("user.real_name", u.real_name.as_deref());
    t.set("user.language", u.language.as_deref());
    t.set("user.template", u.template.as_deref());
    t.set("user.time_zone", u.time_zone.as_deref());
    t.set("user.visits", u.visits);
    t.set("user.created_at", Value::Time(u.created_at));
    t.set("user.first_visit_at", u.first_visit_at.map(Value::Time));
    t.set("user.last_visit_at", i.previous_visit.map(Value::Time));
    t.set("user.expires_at", u.expires_at.map(Value::Time));
    t.set(
        "user.days_left",
        u.expires_at
            .map(|e| Value::Int(((e - i.now).max(0) + 86_399) / 86_400)),
    );
    let age = u.birth_date.as_deref().and_then(|b| age(b, i.now, &i.tz));
    t.set("user.age", age);
    t.set("user.balance", i.balance);
    // Allowances (blank is unlimited), less what was used in each period.
    for r in thea_store::templates::RESOURCES {
        let mut least: Option<i64> = None;
        for (n, p) in thea_store::templates::PERIODS.into_iter().enumerate() {
            let amount = i
                .allowances
                .iter()
                .find(|a| a.resource == r && a.period == p)
                .and_then(|a| a.amount);
            let u = &i.used[n];
            let used = used_of(u, r);
            let carried = if r == "download_bytes" { i.carried[n] } else { 0 };
            let amount_left = amount.map(|a| (a.saturating_add(carried) - used).max(0));
            t.set(&format!("user.allow.{r}.{p}"), amount);
            t.set(&format!("user.left.{r}.{p}"), amount_left);
            if let Some(a) = amount_left {
                least = Some(least.map_or(a, |l| l.min(a)));
            }
        }
        t.set(&format!("user.left.{r}"), least);
        if r == "minutes" {
            // Words for a footer, which ticks (the guide test's C20).
            let words = least.map_or_else(|| "no time limit".to_string(), |m| format!("{m} min left"));
            t.set("session.time_left", words);
        }
    }
    // Ratios (D-72): everything downloaded against approved uploads, after
    // the free start; what they leave also bounds `user.left.download_*`.
    let ever = |r: &str| {
        i.allowances
            .iter()
            .find(|a| a.resource == r && a.period == "ever")
            .and_then(|a| a.amount)
    };
    let ratios = [
        ("bytes", i.used[4].download_bytes, i.uploaded.0),
        ("files", i.used[4].download_files, i.uploaded.1),
    ];
    for (what, downloaded, uploaded) in ratios {
        let ratio = ever(&format!("ratio_{what}")).filter(|_| !i.guest);
        let free = ever(&format!("ratio_free_{what}")).unwrap_or(0);
        let left = ratio.map(|n| (free.saturating_add(n.saturating_mul(uploaded)) - downloaded).max(0));
        t.set(&format!("user.ratio.{what}"), ratio);
        t.set(&format!("user.left.ratio_{what}"), left);
        if let Some(l) = left {
            let key = format!("user.left.download_{what}");
            let before = match t.values.get(&key) {
                Some(Value::Int(n)) => Some(*n),
                _ => None,
            };
            t.set(&key, before.map_or(l, |b| b.min(l)));
        }
    }
    for (k, v) in i.fields {
        t.set(&format!("user.field.{k}"), v);
    }
    t.set("user.uploads", u.uploads);
    t.set("user.upload_bytes", u.upload_bytes);
    t.set("user.downloads", u.downloads);
    t.set("user.download_bytes", u.download_bytes);
    for n in ["user.new.mail", "user.new.files", "user.new.messages"] {
        t.set(n, 0i64);
    }
    // Filled in by the session for members (#77).
    for n in ["user.location", "user.about", "user.remembered.list"] {
        t.set(n, "");
    }
    t.set("user.remembered", 0i64);
    t.set("session.remembered", false);
    t.set("session.expired", u.expires_at.is_some_and(|e| e <= i.now));
    t.set("session.adult", age.is_some_and(|a| a >= i.adult_age));
    // The powers last: their expressions may test anything above.
    for p in ADMIN_POWERS {
        let expr = i
            .powers
            .iter()
            .find(|(name, _)| name == p)
            .map_or(default_expression(p), |(_, e)| e.as_str());
        let may = condition(&t, expr);
        t.set(&format!("user.may.{p}"), may);
    }
    if t.values.get("user.may.admin.monitor") == Some(&Value::Bool(true)) {
        t.set("session.address", &c.address);
    }
    t
}

/// What a member used of the counted allowances in one period (D-57).
#[derive(Debug, Clone, Copy, Default)]
pub struct Usage {
    pub minutes: i64,
    pub download_bytes: i64,
    pub download_files: i64,
    pub stream_bytes: i64,
    pub music_bytes: i64,
    pub view_files: i64,
}

/// What a member used since `since` (an error counts as nothing used).
pub async fn usage_since(store: &thea_store::Store, user: i64, since: i64) -> Usage {
    let (download_bytes, download_files) = store.downloads_since(user, since).await.unwrap_or((0, 0));
    Usage {
        minutes: store.time_used_since(user, since).await.unwrap_or(0) / 60,
        download_bytes,
        download_files,
        stream_bytes: store.media_used_since(user, "stream", since).await.unwrap_or(0),
        music_bytes: store.media_used_since(user, "music", since).await.unwrap_or(0),
        view_files: store.media_used_since(user, "view", since).await.unwrap_or(0),
    }
}

/// The amount of `resource` in `u`, for the resources counted per period.
pub fn used_of(u: &Usage, resource: &str) -> i64 {
    match resource {
        "download_bytes" => u.download_bytes,
        "download_files" => u.download_files,
        "stream_bytes" => u.stream_bytes,
        "music_bytes" => u.music_bytes,
        "view_files" => u.view_files,
        "minutes" => u.minutes,
        _ => 0,
    }
}

/// Whether version `have` is at least `want` (dotted numbers; anything
/// that does not parse counts as 0).
pub fn at_least(have: &str, want: &str) -> bool {
    let parts = |v: &str| -> Vec<u64> {
        let mut p: Vec<u64> = v
            .split(['.', '-', '+'])
            .take(3)
            .map(|p| p.parse().unwrap_or(0))
            .collect();
        p.resize(3, 0);
        p
    };
    parts(have) >= parts(want)
}

/// Whole years from `birth` (`YYYY-MM-DD`) to today in `tz`.
pub fn age(birth: &str, now: i64, tz: &TimeZone) -> Option<i64> {
    let b: Date = birth.trim().parse().ok()?;
    let today = zoned(now, tz)?.date();
    let mut years = i64::from(today.year()) - i64::from(b.year());
    if (today.month(), today.day()) < (b.month(), b.day()) {
        years -= 1;
    }
    (years >= 0).then_some(years)
}

/// The time zone for a member: theirs, else the board's, else the server's.
pub fn time_zone(user: Option<&str>, board: Option<&str>) -> TimeZone {
    [user, board]
        .into_iter()
        .flatten()
        .find_map(|name| TimeZone::get(name.trim()).ok())
        .unwrap_or_else(TimeZone::system)
}

/// Whether `name` is a time zone this machine knows (`Europe/London`).
pub fn known_time_zone(name: &str) -> bool {
    TimeZone::get(name.trim()).is_ok()
}

/// Reads a JSON string setting without escapes (`"Europe/London"`).
pub fn json_string(v: Option<&str>) -> Option<String> {
    let v = v?.trim().strip_prefix('"')?.strip_suffix('"')?;
    (!v.contains(['"', '\\'])).then(|| v.to_string())
}

fn zoned(t: i64, tz: &TimeZone) -> Option<jiff::ZonedDateTime> {
    Some(Timestamp::from_second(t).ok()?.to_zoned_datetime(tz.clone()))
}

/// When each allowance period began (accounts.md §5): this call, today,
/// this week (weeks start on Sunday), this month, ever; in the board's
/// time zone. In the order of [`thea_store::templates::PERIODS`].
pub fn period_starts(now: i64, tz: &TimeZone, visit_started: i64) -> [i64; 5] {
    let day = midnight(now, tz);
    let (week, month) = zoned(now, tz)
        .and_then(|z| {
            let back = i64::from(z.weekday().to_sunday_zero_offset());
            let week = z
                .start_of_day()
                .ok()?
                .checked_sub(jiff::Span::new().days(back))
                .ok()?;
            let month = z.first_of_month().ok()?.start_of_day().ok()?;
            Some((week.timestamp().as_second(), month.timestamp().as_second()))
        })
        .unwrap_or((day, day));
    [visit_started, day, week, month, 0]
}

/// An account's last day as typed (`2027-06-30`, or `never`): when it
/// ends, the midnight after that day in `tz`; `None` for never.
pub fn last_day(text: &str, tz: &TimeZone) -> Result<Option<i64>, String> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("never") || text.is_empty() {
        return Ok(None);
    }
    let day: Date = text
        .parse()
        .map_err(|_| format!("{text:?} is not a date such as 2027-06-30, or \"never\""))?;
    let next = day
        .tomorrow()
        .and_then(|d| d.to_zoned_datetime(tz.clone()))
        .map_err(|e| format!("{text}: {e}"))?;
    Ok(Some(next.timestamp().as_second()))
}

/// The Unix time of midnight today in `tz`.
/// A day as people say it: "December 14, 2026".
pub fn day_words(t: i64, tz: &TimeZone) -> String {
    zoned(t, tz).map_or_else(|| t.to_string(), |z| z.strftime("%B %-d, %Y").to_string())
}

pub fn midnight(now: i64, tz: &TimeZone) -> i64 {
    zoned(now, tz)
        .and_then(|z| z.start_of_day().ok())
        .map_or(now - now.rem_euclid(86_400), |z| z.timestamp().as_second())
}

/// Monday first, as jiff counts.
const WEEKDAYS: [(&str, &str); 7] = [
    ("mon", "Monday"),
    ("tue", "Tuesday"),
    ("wed", "Wednesday"),
    ("thu", "Thursday"),
    ("fri", "Friday"),
    ("sat", "Saturday"),
    ("sun", "Sunday"),
];

impl Table {
    pub fn set(&mut self, name: &str, value: impl Into<Value>) {
        self.values.insert(name.to_string(), value.into());
    }

    pub fn add_flag(&mut self, name: &str) {
        self.flags
            .insert(thea_expr::modern_flag(&name.to_ascii_lowercase()).to_string());
    }

    /// Fills in `time.*` and `date.*` for `now` (Unix seconds) in `self.tz`.
    pub fn clock(&mut self, now: i64) {
        self.now = now;
        let Some(z) = zoned(now, &self.tz) else {
            return;
        };
        self.set("time.now", Value::Time(now));
        self.set("time.hour", i64::from(z.hour()));
        self.set("time.minute", i64::from(z.minute()));
        self.set("date.today", Value::Time(midnight(now, &self.tz)));
        let day = z.weekday().to_monday_zero_offset();
        self.set("date.weekday", WEEKDAYS[day as usize % 7].0);
        self.set("date.day", i64::from(z.day()));
        self.set("date.month", i64::from(z.month()));
        self.set("date.year", i64::from(z.year()));
    }

    /// `2027-01-20 19:30` in the member's zone.
    pub fn date_time(&self, t: i64) -> String {
        zoned(t, &self.tz).map_or_else(String::new, |z| z.strftime("%Y-%m-%d %H:%M").to_string())
    }

    /// "3 hours ago", "just now", "yesterday".
    pub fn relative(&self, then: i64) -> String {
        let ago = self.now - then;
        let plural = |n: i64, unit: &str| format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" });
        match ago {
            i64::MIN..60 => "just now".into(),
            60..3600 => plural(ago / 60, "minute"),
            3600..86_400 => plural(ago / 3600, "hour"),
            86_400..172_800 => "yesterday".into(),
            172_800..2_592_000 => plural(ago / 86_400, "day"),
            _ => format!("on {}", self.date_time(then).get(..10).unwrap_or("")),
        }
    }

    /// A value as placeholder text.
    fn show(&self, name: &str, v: &Value, fmt: Option<&str>) -> Option<String> {
        let fmt = fmt.map(str::trim);
        if let Value::Time(t) = v {
            let fmt = fmt.or(match name {
                "time.now" => Some("time"),
                "date.today" => Some("date"),
                _ => None,
            });
            let full = self.date_time(*t);
            return Some(match fmt {
                None => full,
                Some("date") => full.get(..10).unwrap_or("").to_string(),
                Some("time") => full.get(11..).unwrap_or("").to_string(),
                Some("relative") => self.relative(*t),
                Some(other) => format::apply(&full, other)?,
            });
        }
        let raw = match v {
            Value::Bool(b) => if *b { "yes" } else { "no" }.to_string(),
            Value::Int(i) => i.to_string(),
            Value::Text(t) if name == "date.weekday" => WEEKDAYS
                .iter()
                .find(|w| w.0 == t)
                .map_or(t.clone(), |w| w.1.to_string()),
            Value::Text(t) => t.clone(),
            Value::Duration(s) => crate::words::count(s / 60, "minute", "minutes"),
            Value::List(items) => items
                .iter()
                .map(|i| self.show("", i, None).unwrap_or_default())
                .collect::<Vec<_>>()
                .join(", "),
            Value::Time(t) => self.date_time(*t),
            Value::Blank => blank_text(name).to_string(),
        };
        match fmt {
            None => Some(raw),
            Some(f) if format::TIME_FORMATS.contains(&f) => Some(raw),
            Some(f) => Some(format::apply(&raw, f).unwrap_or(raw)),
        }
    }
}

/// What "no value" looks like on screen.
fn blank_text(name: &str) -> &'static str {
    if name.starts_with("user.left.") || name.starts_with("user.allow.") {
        "\u{221e}"
    } else if builtin(name) == Some(Type::Time) {
        "never"
    } else {
        ""
    }
}

impl Values for Table {
    fn value(&self, name: &str, fmt: Option<&str>) -> Option<String> {
        let name = &*thea_expr::modern(name);
        if let Some(v) = self.values.get(name) {
            return self.show(name, v, fmt);
        }
        // A known name with no value (an allowance before M6, a time that
        // never happened) shows as blank; an unknown one stays as written.
        if (builtin(name).is_some() && !name.starts_with("form.")) || self.schema.names.contains_key(name) {
            return self.show(name, &Value::Blank, fmt);
        }
        // An add-on's value, from one that is not running (removed, off or
        // stopped): blank for members, not the name as typed (S10). The
        // admin hears of it from `screen check` and the board's log.
        if let Some((first, _)) = name.split_once('.')
            && !thea_expr::check::RESERVED.contains(&first)
            && thea_addon::manifest::check_name(first).is_ok()
        {
            return Some(String::new());
        }
        None
    }
}

impl Env for Table {
    fn value(&self, name: &str) -> Value {
        self.values.get(name).cloned().unwrap_or(Value::Blank)
    }
    fn flag(&self, name: &str) -> bool {
        self.flags.contains(&name.to_ascii_lowercase())
    }
    fn call(&self, name: &str, args: &[Value]) -> Option<Value> {
        self.calls.get(&call_key(name, args)).cloned()
    }
}

/// The server's own generators for `Generated(plugin: …)` (ISSUES.md #16).
pub const QR: &str = "totp_qr";

impl Facts for Table {
    /// `Generated(plugin: "totp_qr", args: "x y w h")`: the set-up QR code
    /// in that rectangle, when there is one for this member.
    fn generate(&self, plugin: &str, args: &str) -> Vec<Item> {
        if plugin != QR {
            return self
                .made
                .get(&(plugin.to_string(), args.to_string()))
                .cloned()
                .unwrap_or_default();
        }
        if !self.generated.contains_key(QR) {
            return Vec::new();
        }
        let n: Vec<i32> = args.split_whitespace().filter_map(|a| a.parse().ok()).collect();
        let &[x, y, w, h] = n.as_slice() else {
            tracing::warn!("Generated(plugin: {QR:?}) needs args: \"x y width height\", not {args:?}");
            return Vec::new();
        };
        vec![Item::Image {
            id: None,
            note: None,
            rect: (x, y, w, h),
            src: format!("generated:{QR}"),
            fit: Fit::Contain,
            radius: 0,
            opacity: None,
            animate: Default::default(),
            alt: Some("A QR code for two-step sign-in".into()),
        }]
    }

    fn generated_asset(&self, name: &str) -> Option<Arc<Vec<u8>>> {
        self.generated.get(name).cloned()
    }

    fn schema(&self) -> &dyn thea_expr::Schema {
        &*self.schema
    }
}

/// Decides a condition for this member; a failure is false and logged.
pub fn condition(t: &Table, when: &str) -> bool {
    let (holds, error) = thea_screen::resolve::decide_with(when, t, &*t.schema);
    if let Some(e) = error {
        tracing::warn!("{e}");
    }
    holds
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(t: &Table, name: &str, fmt: Option<&str>) -> Option<String> {
        Values::value(t, name, fmt)
    }

    /// 2025-12-13 03:07 UTC, a Saturday.
    const SAT: i64 = 1_765_584_000 + 3 * 3600 + 7 * 60;

    #[test]
    fn clock_in_a_time_zone() {
        let mut t = Table::default();
        t.clock(SAT);
        assert_eq!(text(&t, "date.today", None).as_deref(), Some("2025-12-13"));
        assert_eq!(text(&t, "time.now", None).as_deref(), Some("03:07"));
        assert_eq!(text(&t, "date.weekday", None).as_deref(), Some("Saturday"));
        assert!(condition(
            &t,
            r#"date.weekday in ["sat", "sun"] and time.hour < 4"#
        ));
        assert!(condition(&t, r#"date.today == date("2025-12-13")"#));

        // In New York it is still Friday evening (#21).
        let mut ny = Table {
            tz: TimeZone::get("America/New_York").expect("tzdb"),
            ..Table::default()
        };
        ny.clock(SAT);
        assert_eq!(text(&ny, "date.weekday", None).as_deref(), Some("Friday"));
        assert_eq!(text(&ny, "time.now", None).as_deref(), Some("22:07"));
        assert_eq!(text(&ny, "date.today", None).as_deref(), Some("2025-12-12"));
        assert!(condition(&ny, "time.hour == 22 and date.day == 12"));
    }

    #[test]
    fn relative_times() {
        let t = Table {
            now: 100 * 86_400,
            ..Table::default()
        };
        let ago = |s: i64| t.relative(t.now - s);
        assert_eq!(ago(30), "just now");
        assert_eq!(ago(60), "1 minute ago");
        assert_eq!(ago(7200), "2 hours ago");
        assert_eq!(ago(90_000), "yesterday");
        assert_eq!(ago(5 * 86_400), "5 days ago");
        assert_eq!(t.relative(0), "on 1970-01-01");
    }

    #[test]
    fn placeholders() {
        let mut t = Table::default();
        t.clock(86_400 * 10);
        t.set("bbs.users", 1i64);
        t.set("bbs.visits_today", 12_345i64);
        t.set("user.last_visit_at", Value::Time(86_400 * 9));
        t.set("user.username", "Ann");
        assert_eq!(
            text(&t, "bbs.users", Some("count(member)")).as_deref(),
            Some("1 member")
        );
        assert_eq!(
            text(&t, "bbs.visits_today", Some("thousands")).as_deref(),
            Some("12,345")
        );
        assert_eq!(
            text(&t, "user.last_visit_at", Some("relative")).as_deref(),
            Some("yesterday")
        );
        assert_eq!(
            text(&t, "user.last_visit_at", Some("date")).as_deref(),
            Some("1970-01-10")
        );
        assert_eq!(text(&t, "user.username", Some("upper")).as_deref(), Some("ANN"));
        assert_eq!(text(&t, "user.left.minutes", None).as_deref(), Some("\u{221e}"));
        assert_eq!(text(&t, "user.first_visit_at", None).as_deref(), Some("never"));
        assert_eq!(text(&t, "form.error", None), None, "form values only when given");
        assert_eq!(text(&t, "user.nonsense", None), None);
        assert_eq!(text(&t, "Not-A-Name.x", None), None);
        // An add-on's value when it is not running: blank (S10).
        assert_eq!(text(&t, "gone.clicks", None).as_deref(), Some(""));
    }

    #[test]
    fn conditions() {
        let mut t = Table::default();
        t.set("session.new_member", true);
        t.set("form.error", "Wrong username or password.");
        t.set("form.empty", "  ");
        t.add_flag("SysOp");
        assert!(condition(&t, " session.new_member "));
        assert!(!condition(&t, "not session.new_member"));
        assert!(condition(&t, "form.error != blank"));
        assert!(condition(&t, "form.empty == blank"));
        assert!(condition(&t, "form.missing == blank"));
        assert!(condition(&t, "admin and flag.sysop"));
        assert!(!condition(&t, "games"));
        assert!(!condition(&t, "user.age > 18"), "no age: false");
        assert!(!condition(&t, "form.x = blank"), "does not parse: false");
    }

    #[test]
    fn helpers() {
        assert!(at_least("0.1.0", "0.1.0"));
        assert!(at_least("0.10.0", "0.9.5"));
        assert!(!at_least("0.1", "0.1.1"));
        assert!(!at_least("garbage", "0.0.1"));
        assert_eq!(age("2000-12-13", SAT, &TimeZone::UTC), Some(25));
        assert_eq!(age("2000-12-14", SAT, &TimeZone::UTC), Some(24));
        assert_eq!(age("2030-01-01", SAT, &TimeZone::UTC), None);
        assert_eq!(age("13/12/2000", SAT, &TimeZone::UTC), None);
        assert_eq!(
            json_string(Some(" \"Europe/London\" ")).as_deref(),
            Some("Europe/London")
        );
        assert_eq!(json_string(Some("42")), None);
        assert_eq!(
            time_zone(Some("Nowhere/Atlantis"), Some("Asia/Tokyo")).iana_name(),
            Some("Asia/Tokyo")
        );
        assert_eq!(midnight(SAT, &TimeZone::UTC), 1_765_584_000);
    }

    /// Every name of expressions.md §3 a logged-in member can see has a
    /// value, except the ones that wait for later milestones.
    #[test]
    fn every_name_is_filled() {
        let visitor = Visitor {
            address: "192.168.1.20".into(),
            terminal: "thea-term 0.1.0".into(),
            os: "linux".into(),
            window: (1920, 1080),
            local: true,
            minor: 1,
        };
        let user = User {
            id: 7,
            username: "Ann".into(),
            admin: true,
            visits: 3,
            created_at: SAT - 86_400 * 30,
            first_visit_at: Some(SAT - 86_400 * 30),
            last_visit_at: Some(SAT),
            expires_at: Some(SAT + 86_400 * 2 + 5),
            real_name: Some("Ann Smith".into()),
            template: Some("new member".into()),
            language: Some("en".into()),
            time_zone: Some("Europe/London".into()),
            birth_date: Some("1990-06-01".into()),
            flags: vec!["games".into(), "admin".into()],
            ..User::default()
        };
        let form = BTreeMap::new();
        let t = build(&Inputs {
            now: SAT,
            tz: TimeZone::UTC,
            board_name: "Castle BBS",
            board_admin: "Sam",
            join_mode: "open",
            guests: false,
            hide_locked: false,
            guest: false,
            adult_age: 18,
            min_terminal: "0.1.0",
            online: 2,
            users: 40,
            visits_today: 9,
            visitor: &visitor,
            new_member: false,
            minutes_on: 4,
            out_of_time: false,
            balance: 0,
            connection: Some(2),
            user: Some(&user),
            previous_visit: Some(SAT - 86_400),
            form: &form,
            used: Default::default(),
            carried: [0; 5],
            uploaded: (0, 0),
            allowances: &[Allowance {
                resource: "minutes".into(),
                period: "day".into(),
                amount: Some(90),
            }],
            fields: &[("town".into(), "Leeds".into())],
            powers: &[],
        });
        let doc = include_str!("../../../docs/expressions.md");
        let mut checked = 0;
        for name in names_in(doc) {
            checked += 1;
            assert!(t.values.contains_key(&name), "{name} has no value");
        }
        assert!(checked > 50, "only {checked} names found in the doc");
        assert!(condition(
            &t,
            "session.adult and not session.expired and user.days_left == 3"
        ));
        assert!(condition(
            &t,
            "client.current and games and \"games\" in user.flags"
        ));
        assert_eq!(text(&t, "session.address", None).as_deref(), Some("192.168.1.20"));
        assert_eq!(text(&t, "user.left.minutes", None).as_deref(), Some("90"));
        assert_eq!(
            text(&t, "user.allow.minutes.week", None).as_deref(),
            Some("\u{221e}")
        );
        assert!(condition(
            &t,
            "user.allow.minutes.day == 90 and user.left.download_files == blank"
        ));
        assert!(condition(&t, "user.field.town == \"leeds\""));
    }

    #[test]
    fn ratios_and_carry_over_bound_what_is_left() {
        let visitor = Visitor::default();
        let user = User {
            id: 7,
            username: "Ann".into(),
            ..User::default()
        };
        let form = BTreeMap::new();
        let allow = |resource: &str, period: &str, amount| Allowance {
            resource: resource.into(),
            period: period.into(),
            amount: Some(amount),
        };
        let allowances = [
            allow("download_bytes", "day", 100),
            allow("ratio_bytes", "ever", 3),
            allow("ratio_free_bytes", "ever", 10),
            allow("ratio_files", "ever", 2),
        ];
        let mut used = [Usage::default(); 5];
        used[1].download_bytes = 30;
        used[4].download_bytes = 20;
        used[4].download_files = 4;
        let inputs = |uploaded, carried| Inputs {
            now: SAT,
            tz: TimeZone::UTC,
            board_name: "b",
            board_admin: "s",
            join_mode: "open",
            guests: false,
            hide_locked: false,
            guest: false,
            adult_age: 18,
            min_terminal: "0.1.0",
            online: 1,
            users: 1,
            visits_today: 1,
            visitor: &visitor,
            new_member: false,
            minutes_on: 0,
            out_of_time: false,
            balance: 0,
            connection: Some(1),
            user: Some(&user),
            previous_visit: None,
            form: &form,
            used,
            carried,
            uploaded,
            allowances: &allowances,
            fields: &[],
            powers: &[],
        };
        // No uploads: the free start (10) is used up by 20 downloaded.
        let t = build(&inputs((0, 0), [0; 5]));
        assert!(condition(
            &t,
            "user.ratio.bytes == 3 and user.left.ratio_bytes == 0"
        ));
        assert!(
            condition(&t, "user.left.download_bytes == 0"),
            "the ratio bounds it"
        );
        assert!(condition(
            &t,
            "user.left.ratio_files == 0 and user.left.download_files == 0"
        ));
        // 5 bytes in 2 approved files: 10 + 3 × 5 − 20 = 5 bytes; 2 × 2 − 4 = 0 files.
        let t = build(&inputs((5, 2), [0; 5]));
        assert!(condition(
            &t,
            "user.left.ratio_bytes == 5 and user.left.download_bytes == 5"
        ));
        // Plenty uploaded: the day's allowance binds again, plus what carried over.
        let t = build(&inputs((1000, 9), [0, 25, 0, 0, 0]));
        assert!(
            condition(&t, "user.left.download_bytes.day == 95"),
            "100 + 25 − 30"
        );
        assert!(condition(
            &t,
            "user.left.download_bytes == 95 and user.left.download_files == 14"
        ));
    }

    /// The fixed names written in backticks in the doc's §3.
    fn names_in(doc: &str) -> Vec<String> {
        let start = doc.find("## 3. Names").expect("§3");
        let end = doc.find("### 3.6 Old names").expect("§3.6, after the names");
        let mut out = Vec::new();
        for piece in doc[start..end].split('`').skip(1).step_by(2) {
            let first = piece.split('.').next().unwrap_or("");
            if ["user", "session", "client", "bbs", "time", "date"].contains(&first)
                && piece.contains('.')
                && !piece.contains(['(', ' ', '"', '~', '<', '*'])
                && !out.contains(&piece.to_string())
            {
                out.push(piece.to_string());
            }
        }
        // "- `bbs.*`: `name`, `admin`, ..." lists the board's names short.
        let line = doc[start..end]
            .lines()
            .find(|l| l.starts_with("- `bbs.*`"))
            .expect("the bbs line");
        let names = line.split('`').skip(3).step_by(2);
        for short in names.filter(|s| s.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')) {
            out.push(format!("bbs.{short}"));
        }
        out
    }

    #[test]
    fn allowance_periods_start_on_the_day_the_week_and_the_month() {
        let at = |s: &str| s.parse::<jiff::Timestamp>().expect("time").as_second();
        let tz = TimeZone::get("America/Chicago").expect("zone");
        // Wednesday 2026-12-16, 10:30 in Chicago.
        let now = at("2026-12-16T16:30:00Z");
        let starts = period_starts(now, &tz, now - 60);
        assert_eq!(starts[0], now - 60);
        assert_eq!(starts[1], at("2026-12-16T06:00:00Z"));
        // Weeks start on Sunday.
        assert_eq!(starts[2], at("2026-12-13T06:00:00Z"));
        assert_eq!(starts[3], at("2026-12-01T06:00:00Z"));
        assert_eq!(starts[4], 0);
        // On a Sunday the week starts that midnight.
        let sunday = at("2026-12-13T20:00:00Z");
        assert_eq!(period_starts(sunday, &tz, 0)[2], at("2026-12-13T06:00:00Z"));
    }
}
