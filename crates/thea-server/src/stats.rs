//! The admin's statistics (D-60): views, streams, songs and downloads, for
//! the whole board, per file and per member. Each counts once per member,
//! file and day in the board's time zone, so one evening of seeking through
//! a video is one stream, and a song played three times today one song. Downloads count when their last byte arrives; ones
//! that never finished are counted apart. Bytes are summed exactly.

use std::collections::{BTreeMap, HashSet};

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use thea_store::stats::{Use, UseRow};

/// Counts for one stretch of time, file or member.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tally {
    pub views: u64,
    pub streams: u64,
    /// Songs played in the music bar (D-103).
    pub songs: u64,
    /// Finished downloads.
    pub downloads: u64,
    /// Downloads begun that never finished.
    pub unfinished: u64,
    pub streamed_bytes: u64,
    /// Bytes of music played.
    pub played_bytes: u64,
    pub downloaded_bytes: u64,
    /// Different members among the rows.
    pub members: u64,
}

impl Tally {
    /// Everything counted, for sorting "most used".
    pub fn uses(&self) -> u64 {
        self.views + self.streams + self.songs + self.downloads
    }

    /// Every byte sent: streamed, played and downloaded.
    pub fn bytes(&self) -> u64 {
        self.streamed_bytes + self.played_bytes + self.downloaded_bytes
    }
}

/// One use counted once: what, who, which file, which day.
type Once = (Use, Option<i64>, Option<i64>, Option<Date>);

/// The board-local day of `at`.
fn day(at: i64, tz: &TimeZone) -> Option<Date> {
    Some(
        Timestamp::from_second(at)
            .ok()?
            .to_zoned_datetime(tz.clone())
            .date(),
    )
}

/// Counts `rows` by the rule above.
pub fn tally<'a>(rows: impl IntoIterator<Item = &'a UseRow>, tz: &TimeZone) -> Tally {
    let mut t = Tally::default();
    let mut once: HashSet<Once> = HashSet::new();
    let mut members = HashSet::new();
    let mut begun = HashSet::new();
    let mut finished = HashSet::new();
    for r in rows {
        let bytes = u64::try_from(r.bytes).unwrap_or(0);
        match r.kind {
            Use::Stream => t.streamed_bytes += bytes,
            Use::Music => t.played_bytes += bytes,
            Use::Download => t.downloaded_bytes += bytes,
            Use::View => {}
        }
        // Members as "most active" lists them: removed accounts are
        // one "(removed account)", and an unfinished download counts.
        if r.kind == Use::Download {
            if r.whole {
                finished.insert((r.user, r.file));
            } else if bytes > 0 {
                begun.insert((r.user, r.file));
                members.insert(r.user);
            }
            if !r.whole {
                continue;
            }
        } else if matches!(r.kind, Use::Stream | Use::Music) && bytes == 0 {
            continue;
        }
        members.insert(r.user);
        if once.insert((r.kind, r.user, r.file, day(r.at, tz))) {
            match r.kind {
                Use::View => t.views += 1,
                Use::Stream => t.streams += 1,
                Use::Music => t.songs += 1,
                Use::Download => t.downloads += 1,
            }
        }
    }
    t.unfinished = begun.difference(&finished).count() as u64;
    t.members = members.len() as u64;
    t
}

/// A file as the statistics name it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileName {
    /// "library/name", or "(removed file)".
    pub name: String,
    pub id: Option<i64>,
}

/// A member as the statistics name them.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MemberName {
    /// Their handle, or "(removed account)".
    pub username: String,
    pub id: Option<i64>,
}

fn file_of(r: &UseRow) -> FileName {
    FileName {
        name: match (&r.library, &r.file_name) {
            (Some(l), Some(n)) => format!("{l}/{n}"),
            _ => "(removed file)".into(),
        },
        id: r.file,
    }
}

fn member_of(r: &UseRow) -> MemberName {
    MemberName {
        username: r.username.clone().unwrap_or_else(|| "(removed account)".into()),
        id: r.user,
    }
}

/// One line of a "most used" list, with when it was last used.
#[derive(Debug, Clone)]
pub struct Line<K> {
    pub key: K,
    pub tally: Tally,
    pub last: i64,
}

fn by<K: Ord + Clone>(rows: &[UseRow], tz: &TimeZone, key: impl Fn(&UseRow) -> K) -> Vec<Line<K>> {
    let mut groups: BTreeMap<K, Vec<&UseRow>> = BTreeMap::new();
    for r in rows {
        groups.entry(key(r)).or_default().push(r);
    }
    let mut lines: Vec<Line<K>> = groups
        .into_iter()
        .map(|(key, rows)| Line {
            last: rows.iter().map(|r| r.at).max().unwrap_or(0),
            tally: tally(rows.iter().copied(), tz),
            key,
        })
        .filter(|l| l.tally.uses() + l.tally.unfinished > 0)
        .collect();
    lines.sort_by(|a, b| {
        (b.tally.uses(), b.tally.unfinished, b.tally.bytes())
            .cmp(&(a.tally.uses(), a.tally.unfinished, a.tally.bytes()))
            .then_with(|| a.key.cmp(&b.key))
    });
    lines
}

/// Files, most used first.
pub fn by_file(rows: &[UseRow], tz: &TimeZone) -> Vec<Line<FileName>> {
    by(rows, tz, file_of)
}

/// Members, most active first.
pub fn by_member(rows: &[UseRow], tz: &TimeZone) -> Vec<Line<MemberName>> {
    by(rows, tz, member_of)
}

/// Tallies for today, this week, this month and ever (the board's
/// allowance periods without "this call"), from rows reaching back far
/// enough.
pub fn periods(rows: &[UseRow], tz: &TimeZone, now: i64) -> [(&'static str, Tally); 4] {
    let [_, day, week, month, _] = crate::facts::period_starts(now, tz, now);
    let since = |from: i64| tally(rows.iter().filter(|r| r.at >= from), tz);
    [
        ("Today", since(day)),
        ("This week", since(week)),
        ("This month", since(month)),
        ("Ever", since(0)),
    ]
}

/// A board-local date for people to read.
pub fn date_words(at: i64, tz: &TimeZone) -> String {
    day(at, tz).map_or_else(|| "?".into(), |d| d.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(user: i64, file: i64, at: i64, kind: Use, bytes: i64, whole: bool) -> UseRow {
        UseRow {
            user: Some(user),
            username: Some(format!("u{user}")),
            file: Some(file),
            file_name: Some(format!("f{file}")),
            library: Some("main".into()),
            at,
            kind,
            bytes,
            whole,
        }
    }

    /// 2026-12-15 12:00 UTC, a Tuesday.
    const TUE: i64 = 1_797_336_000;
    const DAY: i64 = 86_400;

    #[test]
    fn once_per_member_file_and_day() {
        let tz = TimeZone::UTC;
        let rows = vec![
            // Ann streams video 1 in three stretches on Tuesday, once on Wednesday.
            row(1, 1, TUE, Use::Stream, 1000, false),
            row(1, 1, TUE + 60, Use::Stream, 500, false),
            row(1, 1, TUE + 120, Use::Stream, 250, false),
            row(1, 1, TUE + DAY, Use::Stream, 100, false),
            // Bob views picture 2 twice on Tuesday: once.
            row(2, 2, TUE, Use::View, 0, false),
            row(2, 2, TUE + 600, Use::View, 0, false),
            // Bob downloads file 3 over two calls, finishing in the second.
            row(2, 3, TUE, Use::Download, 400, false),
            row(2, 3, TUE + 3600, Use::Download, 600, true),
            // Ann begins file 3 and never finishes.
            row(1, 3, TUE, Use::Download, 50, false),
            // Carl plays song 4 twice on Tuesday: one song, both plays' bytes.
            row(4, 4, TUE, Use::Music, 300, false),
            row(4, 4, TUE + 900, Use::Music, 300, false),
        ];
        let t = tally(&rows, &tz);
        assert_eq!(
            t,
            Tally {
                views: 1,
                streams: 2,
                songs: 1,
                downloads: 1,
                unfinished: 1,
                streamed_bytes: 1850,
                played_bytes: 600,
                downloaded_bytes: 1050,
                members: 3,
            }
        );

        let files = by_file(&rows, &tz);
        assert_eq!(files[0].key.name, "main/f1", "two streams beat one of anything");
        assert_eq!(files.len(), 4);
        let members = by_member(&rows, &tz);
        assert_eq!(members[0].key.username, "u1");
        assert_eq!(members[0].tally.streams, 2);
        assert_eq!(members[1].tally.downloads, 1);

        // A removed account and a member with only an unfinished
        // download count, as "most active" lists them.
        let mut more = rows.clone();
        more.push(UseRow {
            user: None,
            username: None,
            ..row(9, 1, TUE, Use::View, 0, false)
        });
        more.push(row(3, 3, TUE, Use::Download, 10, false));
        assert_eq!(tally(&more, &tz).members, 5);
        assert_eq!(by_member(&more, &tz).len(), 5);

        let [today, week, _, ever] = periods(&rows, &tz, TUE + DAY + 60);
        assert_eq!(today.1.streams, 1);
        assert_eq!(week.1.streams, 2);
        assert_eq!(ever.1.views, 1);
    }

    #[test]
    fn days_are_the_boards() {
        // 23:30 and 00:30 UTC are the same evening in New York.
        let ny = TimeZone::get("America/New_York").expect("tzdb");
        let midnight = TUE - 12 * 3600 + DAY;
        let rows = vec![
            row(1, 1, midnight - 1800, Use::View, 0, false),
            row(1, 1, midnight + 1800, Use::View, 0, false),
        ];
        assert_eq!(tally(&rows, &ny).views, 1);
        assert_eq!(tally(&rows, &TimeZone::UTC).views, 2);
    }
}
