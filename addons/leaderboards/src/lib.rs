//! Leaderboards: who posts, uploads, visits and chats most, and the files
//! fetched most (D-120).
//!
//! Everything is counted from the board's events, so the lists start the
//! day the add-on is turned on. Each list is kept for this month, last
//! month and all time; the `new_month` job, on the 1st, makes this month
//! last month (a board closed at midnight runs it when it next opens).
//!
//! On a screen, `Generated(plugin: "leaderboards", args: "posters month")`
//! draws a list; values such as `{leaderboards.poster_month}` name the
//! leader.

use std::collections::BTreeMap;
use theabbs_addon::screen::{Items, Look};
use theabbs_addon::{Addon, Event, Settings, Value, Visitor, export, log, storage};

/// The most entries a list keeps; past it the fewest counts are dropped,
/// so a list stays well inside one note.
const MOST: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Posters,
    Uploaders,
    Visitors,
    Chatters,
    Files,
}

impl Kind {
    const ALL: [Kind; 5] = [
        Kind::Posters,
        Kind::Uploaders,
        Kind::Visitors,
        Kind::Chatters,
        Kind::Files,
    ];

    fn word(self) -> &'static str {
        match self {
            Kind::Posters => "posters",
            Kind::Uploaders => "uploaders",
            Kind::Visitors => "visitors",
            Kind::Chatters => "chatters",
            Kind::Files => "files",
        }
    }

    /// The value names' stem: `poster_month`.
    fn one(self) -> &'static str {
        self.word().trim_end_matches('s')
    }

    fn parse(word: &str) -> Option<Kind> {
        let word = word.to_ascii_lowercase();
        Kind::ALL
            .into_iter()
            .find(|k| k.word() == word || k.one() == word)
    }

    /// What the count is, for one and for more.
    fn counted(self) -> (&'static str, &'static str) {
        match self {
            Kind::Posters => ("post", "posts"),
            Kind::Uploaders => ("upload", "uploads"),
            Kind::Visitors => ("visit", "visits"),
            Kind::Chatters => ("line", "lines"),
            Kind::Files => ("download", "downloads"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Period {
    Month,
    LastMonth,
    All,
}

impl Period {
    fn word(self) -> &'static str {
        match self {
            Period::Month => "month",
            Period::LastMonth => "last_month",
            Period::All => "all",
        }
    }

    fn parse(word: &str) -> Option<Period> {
        match word.to_ascii_lowercase().replace('-', "_").as_str() {
            "month" | "this_month" => Some(Period::Month),
            "last_month" | "last" => Some(Period::LastMonth),
            "all" | "ever" | "all_time" => Some(Period::All),
            _ => None,
        }
    }
}

/// One list: who or what, by a key that stays the same (a member's
/// number, a file's name), with the name to show and the count.
type List = BTreeMap<String, (String, i64)>;

fn key(kind: Kind, period: Period) -> String {
    format!("{}:{}", period.word(), kind.word())
}

fn list(kind: Kind, period: Period) -> List {
    storage::get(&key(kind, period)).unwrap_or_default()
}

fn keep(kind: Kind, period: Period, list: &List) {
    if let Err(e) = storage::set(&key(kind, period), list) {
        log::warn(&format!("leaderboards could not keep {}: {e}", key(kind, period)));
    }
}

/// The list's entries, most first (ties by name).
fn ranked(list: &List) -> Vec<(String, i64)> {
    let mut v: Vec<(String, i64)> = list.values().cloned().collect();
    v.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase()))
    });
    v
}

/// Past [`MOST`] entries the fewest counted go, but never `stays` (the
/// one just counted).
fn trim(l: &mut List, stays: &str) {
    if l.len() <= MOST {
        return;
    }
    let mut by_count: Vec<(String, i64)> = l
        .iter()
        .filter(|(k, _)| k.as_str() != stays)
        .map(|(k, v)| (k.clone(), v.1))
        .collect();
    by_count.sort_by_key(|(_, n)| *n);
    let over = l.len() - MOST;
    for (k, _) in by_count.into_iter().take(over) {
        l.remove(&k);
    }
}

fn add(kind: Kind, who: String, name: &str) {
    for period in [Period::Month, Period::All] {
        let mut l = list(kind, period);
        let entry = l.entry(who.clone()).or_insert((name.to_string(), 0));
        entry.0 = name.to_string();
        entry.1 += 1;
        trim(&mut l, &who);
        keep(kind, period, &l);
    }
}

pub struct Leaderboards {
    admins: bool,
}

impl Leaderboards {
    /// A list on a screen: a heading, then one line each.
    fn draw(kind: Kind, period: Period, count: usize, (x, y, w): (i32, i32, u32)) -> Items {
        let mut items = Items::new();
        let heading = format!(
            "Top {} {}",
            kind.word(),
            match period {
                Period::Month => "this month",
                Period::LastMonth => "last month",
                Period::All => "of all time",
            }
        );
        items.text_with((x, y, w, 34), &heading, &Look::new(24, "white").bold());
        let rows = ranked(&list(kind, period));
        if rows.is_empty() {
            items.text((x, y + 40, w, 28), "Nobody yet.", 18, "#c0c8d8");
            return items;
        }
        let (one, many) = kind.counted();
        for (i, (name, n)) in rows.iter().take(count).enumerate() {
            let row = y + 40 + 30 * i as i32;
            items.text((x, row, 40, 28), &format!("{}.", i + 1), 18, "#c0c8d8");
            items.text_with(
                (x + 44, row, w - 184, 28),
                name,
                &Look::new(18, "white").one_line(),
            );
            items.text_with(
                (x + w as i32 - 140, row, 140, 28),
                &format!("{n} {}", if *n == 1 { one } else { many }),
                &Look::new(18, "#c0c8d8").right(),
            );
        }
        items
    }
}

impl Addon for Leaderboards {
    fn init(settings: &Settings) -> Result<Leaderboards, String> {
        Ok(Leaderboards {
            admins: settings.yes_no("admins", true),
        })
    }

    fn event(&mut self, event: Event) {
        let m = event.member().clone();
        if m.admin && !self.admins {
            return;
        }
        let id = m.id.to_string();
        match event {
            Event::Post { .. } => add(Kind::Posters, id, &m.username),
            Event::Upload { .. } => add(Kind::Uploaders, id, &m.username),
            Event::SignIn(_) => add(Kind::Visitors, id, &m.username),
            Event::Chat { .. } => add(Kind::Chatters, id, &m.username),
            Event::Download { file, .. } => add(Kind::Files, file.clone(), &file),
            _ => {}
        }
    }

    fn value(&mut self, _visitor: &Visitor, name: &str) -> Option<Value> {
        let (stem, period) = name.rsplit_once('_')?;
        let kind = Kind::parse(stem)?;
        let period = Period::parse(period)?;
        let top = ranked(&list(kind, period)).into_iter().next();
        Some(Value::Text(top.map(|(n, _)| n).unwrap_or_default()))
    }

    /// `Generated(plugin: "leaderboards", args: "<list> <period> [how many] [x y width]")`:
    /// the list is posters, uploaders, visitors, chatters or files; the
    /// period month, last_month or all.
    fn generate(&mut self, _visitor: &Visitor, args: &str) -> Result<Items, String> {
        let words: Vec<&str> = args.split_whitespace().collect();
        let kind = words
            .first()
            .and_then(|w| Kind::parse(w))
            .ok_or("say which list: posters, uploaders, visitors, chatters or files")?;
        let period = words
            .get(1)
            .map_or(Some(Period::Month), |w| Period::parse(w))
            .ok_or("say which period: month, last_month or all")?;
        let numbers: Vec<i32> = words[2.min(words.len())..]
            .iter()
            .filter_map(|n| n.parse().ok())
            .collect();
        let (count, at) = match numbers[..] {
            [n, x, y, w] => (n, (x, y, w.max(300) as u32)),
            [n] => (n, (100, 300, 600)),
            _ => (10, (100, 300, 600)),
        };
        Ok(Leaderboards::draw(kind, period, count.clamp(1, 50) as usize, at))
    }

    /// `new_month`: this month's lists become last month's.
    fn job(&mut self, job: &str) -> Result<String, String> {
        if job != "new_month" {
            return Err(format!("no job named {job}"));
        }
        let mut top = Vec::new();
        for kind in Kind::ALL {
            let l = list(kind, Period::Month);
            if let Some((name, _)) = ranked(&l).first() {
                top.push(format!("{} {name}", kind.one()));
            }
            keep(kind, Period::LastMonth, &l);
            storage::delete(&key(kind, Period::Month));
        }
        if top.is_empty() {
            return Ok("a new month; last month counted nothing".into());
        }
        let said = format!("last month's leaders: {}", top.join(", "));
        log::activity(&format!("Leaderboards: {said}"));
        Ok(format!("a new month; {said}"))
    }
}

export!(Leaderboards);

#[cfg(test)]
mod tests {
    use super::*;
    use theabbs_addon::Member;
    use theabbs_addon::pretend::Board;

    fn post(board: &mut Board<Leaderboards>, m: &Member) {
        board.event(Event::Post {
            member: m.clone(),
            forum: "main".into(),
            topic: "hello".into(),
        });
    }

    #[test]
    fn counts_make_lists_and_leaders() {
        let mut board = Board::<Leaderboards>::start(&[]).expect("starts");
        let ann = board.member("Ann");
        let bob = board.member("Bob");
        for _ in 0..3 {
            post(&mut board, &ann);
        }
        post(&mut board, &bob);
        board.event(Event::SignIn(bob.clone()));
        board.event(Event::Download {
            member: ann.clone(),
            file: "sunset.png".into(),
        });
        let v = board.visit(&ann);
        assert_eq!(board.value(&v, "poster_month"), Some(Value::Text("Ann".into())));
        assert_eq!(board.value(&v, "poster_all"), Some(Value::Text("Ann".into())));
        assert_eq!(board.value(&v, "visitor_month"), Some(Value::Text("Bob".into())));
        assert_eq!(
            board.value(&v, "file_month"),
            Some(Value::Text("sunset.png".into()))
        );
        assert_eq!(
            board.value(&v, "uploader_month"),
            Some(Value::Text(String::new()))
        );
        let drawn = board.generate(&v, "posters month 5 40 100 500").expect("draws");
        assert!(drawn.contains("Top posters this month"), "{drawn}");
        assert!(drawn.contains("3 posts") && drawn.contains("1 post\""), "{drawn}");
        assert!(drawn.find("Ann").expect("Ann") < drawn.find("Bob").expect("Bob"));
        let none = board.generate(&v, "uploaders all").expect("draws");
        assert!(none.contains("Nobody yet"), "{none}");
        assert!(board.generate(&v, "nonsense").is_err());
    }

    #[test]
    fn a_new_month_moves_this_month_to_last() {
        let mut board = Board::<Leaderboards>::start(&[]).expect("starts");
        let ann = board.member("Ann");
        post(&mut board, &ann);
        let said = board.job("new_month").expect("runs");
        assert!(said.contains("poster Ann"), "{said}");
        let v = board.visit(&ann);
        assert_eq!(board.value(&v, "poster_month"), Some(Value::Text(String::new())));
        assert_eq!(board.value(&v, "poster_last_month"), None, "not a declared value");
        assert!(
            board
                .generate(&v, "posters last_month")
                .expect("draws")
                .contains("Ann")
        );
        assert_eq!(board.value(&v, "poster_all"), Some(Value::Text("Ann".into())));
        assert!(board.job("new_month").expect("runs").contains("counted nothing"));
    }

    #[test]
    fn admins_can_be_left_out() {
        let mut board = Board::<Leaderboards>::start(&[("admins", "no")]).expect("starts");
        let sam = board.admin("Sam");
        let ann = board.member("Ann");
        post(&mut board, &sam);
        post(&mut board, &sam);
        post(&mut board, &ann);
        let v = board.visit(&ann);
        assert_eq!(board.value(&v, "poster_month"), Some(Value::Text("Ann".into())));
    }

    #[test]
    fn a_long_list_keeps_the_most_counted() {
        let mut l = List::new();
        for i in 0..MOST {
            l.insert(i.to_string(), (format!("m{i}"), 2));
        }
        l.insert("low".into(), ("Low".into(), 1));
        l.insert("new".into(), ("New".into(), 1));
        trim(&mut l, "new");
        assert_eq!(l.len(), MOST);
        assert!(l.contains_key("new"), "the one just counted stays");
        assert!(!l.contains_key("low"));
    }
}
