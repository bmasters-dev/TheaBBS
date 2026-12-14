//! Paging hours (M4 step 4.5): when "Page the sysop" rings.
//!
//! The board setting `paging.hours` is a JSON string: `"always"`,
//! `"never"`, or `"HH:MM-HH:MM"` in the board's time zone. A range whose
//! end comes before its start runs past midnight (`"20:00-02:00"`).
//! Without the setting, paging is open at any hour.

use std::fmt;

/// Board setting: the sysop's paging hours.
pub const PAGING_HOURS: &str = "paging.hours";

/// How long a page rings before the pager is told nobody answered.
pub const PAGE_RINGS: std::time::Duration = std::time::Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PagingHours {
    #[default]
    Always,
    Never,
    /// From and to, in minutes after midnight; `to` is not included.
    Between(u16, u16),
}

impl PagingHours {
    /// Reads the words an admin types, or the stored setting's text.
    pub fn parse(s: &str) -> Option<PagingHours> {
        let s = s.trim();
        match s.to_ascii_lowercase().as_str() {
            "always" => return Some(PagingHours::Always),
            "never" => return Some(PagingHours::Never),
            _ => {}
        }
        let (a, b) = s.split_once('-')?;
        let (from, to) = (minute(a)?, minute(b)?);
        (from != to).then_some(PagingHours::Between(from, to))
    }

    /// The stored setting: `None` (or anything unreadable) is "always".
    pub fn from_setting(json: Option<&str>) -> PagingHours {
        crate::facts::json_string(json)
            .and_then(|s| PagingHours::parse(&s))
            .unwrap_or_default()
    }

    /// Whether paging is open at `minute` after midnight.
    pub fn open_at(self, minute: u16) -> bool {
        match self {
            PagingHours::Always => true,
            PagingHours::Never => false,
            PagingHours::Between(from, to) if from < to => (from..to).contains(&minute),
            PagingHours::Between(from, to) => minute >= from || minute < to,
        }
    }

    /// Whether paging is open at the Unix time `now` in `tz`.
    pub fn open(self, now: i64, tz: &jiff::tz::TimeZone) -> bool {
        let Ok(ts) = jiff::Timestamp::from_second(now) else {
            return false;
        };
        let t = ts.to_zoned_datetime(tz.clone());
        let m = u16::try_from(i32::from(t.hour()) * 60 + i32::from(t.minute())).unwrap_or(0);
        self.open_at(m)
    }
}

/// The longest broadcast, in characters.
pub const MAX_BROADCAST: usize = 500;

/// A time as the board shows it to the sysop: `2026-12-13 18:05`.
pub fn when(t: i64, tz: &jiff::tz::TimeZone) -> String {
    match jiff::Timestamp::from_second(t) {
        Ok(ts) => ts
            .to_zoned_datetime(tz.clone())
            .strftime("%Y-%m-%d %H:%M")
            .to_string(),
        Err(_) => t.to_string(),
    }
}

fn minute(s: &str) -> Option<u16> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (u16, u16) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

impl fmt::Display for PagingHours {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PagingHours::Always => write!(f, "always"),
            PagingHours::Never => write!(f, "never"),
            PagingHours::Between(a, b) => {
                write!(f, "{:02}:{:02}-{:02}:{:02}", a / 60, a % 60, b / 60, b % 60)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn hours_parse_and_wrap_past_midnight() {
        assert_eq!(PagingHours::parse(" Always "), Some(PagingHours::Always));
        assert_eq!(PagingHours::parse("never"), Some(PagingHours::Never));
        let day = PagingHours::parse("9:00-17:30").unwrap();
        assert_eq!(day.to_string(), "09:00-17:30");
        assert!(day.open_at(9 * 60));
        assert!(!day.open_at(17 * 60 + 30));
        assert!(!day.open_at(3 * 60));
        let night = PagingHours::parse("20:00-02:00").unwrap();
        assert!(night.open_at(23 * 60));
        assert!(night.open_at(60));
        assert!(!night.open_at(12 * 60));
        for bad in [
            "",
            "9-17",
            "25:00-26:00",
            "10:00-10:00",
            "10:60-11:00",
            "sometimes",
        ] {
            assert_eq!(PagingHours::parse(bad), None, "{bad}");
        }
        assert_eq!(PagingHours::from_setting(None), PagingHours::Always);
        assert_eq!(PagingHours::from_setting(Some("\"never\"")), PagingHours::Never);
    }
}
