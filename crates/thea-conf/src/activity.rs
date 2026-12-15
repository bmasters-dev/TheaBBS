//! The Activity log page's work: reading the log (data-model.md §3.11)
//! with the board running or stopped, and choosing which kinds it keeps.

use crate::board::Board;
use thea_server::activity::Kind;
use thea_server::facts;
use thea_store::activity::{Filter, KEEP_DAYS, MAX_KEEP_DAYS};

fn words(e: thea_store::StoreError) -> String {
    e.to_string()
}

/// A kind's name on the page: `lost connection`.
pub fn kind_words(k: Kind) -> String {
    k.name().replace('_', " ")
}

/// One entry, ready to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// In the board's time zone.
    pub at: String,
    pub kind: String,
    /// The member's handle and connection, or "-".
    pub who: String,
    pub text: String,
}

/// The newest `limit` entries of the last `days` days, of one kind and
/// one member (by handle) if given; newest first.
pub fn entries(
    board: &Board,
    kind: Option<Kind>,
    username: &str,
    days: i64,
    limit: i64,
) -> Result<Vec<Shown>, String> {
    let username = username.trim();
    let user = if username.is_empty() {
        None
    } else {
        Some(
            board
                .run(board.store.user_by_username(username))
                .map_err(words)?
                .ok_or_else(|| format!("there is no member called {username}"))?
                .id,
        )
    };
    let filter = Filter {
        since: thea_store::now() - days * 86_400,
        user,
        kind,
        limit,

        ..Filter::default()
    };
    let board_tz = facts::json_string(
        board
            .run(board.store.setting(facts::TIME_ZONE))
            .ok()
            .flatten()
            .as_deref(),
    );
    let tz = facts::time_zone(None, board_tz.as_deref());
    Ok(board
        .run(board.store.activity(&filter))
        .map_err(words)?
        .into_iter()
        .map(|r| Shown {
            at: thea_server::live::when(r.at, &tz),
            kind: r.kind.replace('_', " "),
            who: match (r.username, r.connection) {
                (Some(h), Some(n)) => format!("{h} (connection {n})"),
                (Some(h), None) => h,
                (None, Some(n)) => format!("connection {n}"),
                (None, None) => "-".into(),
            },
            // Entries written before the store cut them (0.7.0).
            text: thea_store::shortened(&r.text, thea_store::activity::MAX_TEXT).into_owned(),
        })
        .rev()
        .collect())
}

/// The kinds the log keeps.
pub fn kept(board: &Board) -> Result<Vec<Kind>, String> {
    board.run(board.store.activity_kinds()).map_err(words)
}

/// Keeps `kinds` from now on (entries already kept stay).
pub fn set_kept(board: &Board, kinds: &[Kind]) -> Result<String, String> {
    board.run(board.store.set_activity_kinds(kinds)).map_err(words)?;
    let list: Vec<String> = kinds.iter().map(|k| kind_words(*k)).collect();
    board.note(
        Kind::Setting,
        None,
        format!(
            "the activity log keeps {}",
            if list.is_empty() {
                "nothing".into()
            } else {
                list.join(", ")
            }
        ),
    );
    Ok(match kinds.len() {
        0 => "The log keeps nothing from now on.".into(),
        n if n == Kind::ALL.len() => "The log keeps every kind of entry.".into(),
        n => format!("The log keeps {n} kinds of entry from now on."),
    })
}

/// How many days entries are kept before the nightly job prunes them.
pub fn keep_days(board: &Board) -> i64 {
    board.run(board.store.activity_keep_days()).unwrap_or(KEEP_DAYS)
}

/// Keeps entries this many days (1 to ten years).
pub fn set_keep_days(board: &Board, days: i64) -> Result<String, String> {
    if !(1..=MAX_KEEP_DAYS).contains(&days) {
        return Err(format!("Keep entries for 1 to {MAX_KEEP_DAYS} days."));
    }
    board
        .run(board.store.set_activity_keep_days(days))
        .map_err(words)?;
    board.note(Kind::Setting, None, format!("the activity log keeps {days} days"));
    Ok(format!("The activity log keeps entries for {days} days."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_the_log_and_choose_what_it_keeps() {
        let d = tempfile::tempdir().expect("dir");
        std::fs::write(
            d.path().join("thea-server.toml"),
            thea_server::config::template("Castle BBS"),
        )
        .expect("write");
        let b = Board::open(d.path()).expect("open");
        let ann = b
            .run(b.store.create_user("Ann", "a good password", false))
            .expect("ann");
        let sign_in =
            thea_store::activity::Entry::new(Kind::SignIn, Some(ann.id), "signed in").connection(Some(2));
        b.run(b.store.log_activity(&sign_in)).expect("log");
        b.note(Kind::Setting, None, "something changed");

        let all = entries(&b, None, "", 1, 0).expect("all");
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].kind, "setting", "newest first");
        assert_eq!(all.iter().filter(|e| e.who == "Ann (connection 2)").count(), 1);
        assert_eq!(entries(&b, Some(Kind::Setting), "", 1, 0).expect("kind").len(), 1);
        assert_eq!(entries(&b, None, "ann", 1, 0).expect("ann").len(), 1);
        assert!(entries(&b, None, "nobody", 1, 0).is_err());

        assert_eq!(kept(&b).expect("kept").len(), Kind::ALL.len());
        set_kept(&b, &[Kind::SignIn, Kind::Setting]).expect("set");
        assert_eq!(kept(&b).expect("kept"), [Kind::SignIn, Kind::Setting]);
        b.run(
            b.store
                .log_activity(&thea_store::activity::Entry::new(Kind::Download, None, "x")),
        )
        .expect("not kept, no error");
        assert_eq!(
            entries(&b, Some(Kind::Download), "", 1, 0).expect("none").len(),
            0
        );
        assert_eq!(keep_days(&b), KEEP_DAYS);
        assert_eq!(kind_words(Kind::LostConnection), "lost connection");
    }
}
