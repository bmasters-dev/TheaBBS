//! The Statistics page's work (D-60): views, streams, songs and downloads for the
//! whole board, one member or one file, by period, then the most used
//! files and the most active members. The counting is thea-admin's
//! (`thea_server::stats`); this puts it in tables.

use crate::board::Board;
use thea_server::facts::{TIME_ZONE, json_string, time_zone};
use thea_server::stats::{Line, Tally, by_file, by_member, date_words, periods};
use thea_store::stats::{UseFilter, UseRow};

fn words(e: thea_store::StoreError) -> String {
    e.to_string()
}

/// What the statistics are about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Of {
    Board,
    /// A member's handle.
    Member(String),
    /// `library/file`, by their short names.
    File(String),
}

/// A table: its heading, column names, and rows of cells (the last
/// column is a name, the rest numbers).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub heading: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    /// How many more there were than the rows shown.
    pub more: usize,
}

/// Everything the page shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub title: String,
    pub note: String,
    pub tables: Vec<Table>,
}

/// Bytes for the tables: a plain 0 rather than "0 bytes".
fn size(bytes: u64) -> String {
    if bytes == 0 {
        "0".into()
    } else {
        thea_server::files::size_words(bytes)
    }
}

fn list<K>(
    heading: String,
    what: &str,
    lines: &[Line<K>],
    top: usize,
    tz: &jiff::tz::TimeZone,
    name: impl Fn(&K) -> &String,
) -> Table {
    let rows = lines
        .iter()
        .take(top)
        .map(|l| {
            let t: &Tally = &l.tally;
            vec![
                t.views.to_string(),
                t.streams.to_string(),
                t.songs.to_string(),
                t.downloads.to_string(),
                t.unfinished.to_string(),
                size(t.bytes()),
                date_words(l.last, tz),
                name(&l.key).clone(),
            ]
        })
        .collect();
    Table {
        heading,
        columns: [
            "Views",
            "Streams",
            "Songs",
            "Downloads",
            "Unfinished",
            "Bytes",
            "Last used",
            what,
        ]
        .map(String::from)
        .to_vec(),
        rows,
        more: lines.len().saturating_sub(top),
    }
}

/// The statistics about `of`, over the last `days` (or ever), with up to
/// `top` lines in each list.
pub fn report(board: &Board, of: &Of, days: Option<u32>, top: usize) -> Result<Report, String> {
    let store = &board.store;
    let zone = json_string(board.run(store.setting(TIME_ZONE)).map_err(words)?.as_deref());
    let tz = time_zone(None, zone.as_deref());
    let now = thea_store::now();
    let mut filter = UseFilter::default();
    let title = match of {
        Of::Board => "Files used on the whole board".to_string(),
        Of::Member(username) => {
            let u = board
                .run(store.user_by_username(username.trim()))
                .map_err(words)?
                .ok_or_else(|| format!("there is no member called {}", username.trim()))?;
            filter.user = Some(u.id);
            format!("Files used by {}", u.username)
        }
        Of::File(path) => {
            let (lib, name) = path
                .trim()
                .split_once('/')
                .ok_or("give the file as library/name, such as main/welcome.txt")?;
            let l = board
                .run(store.libraries(None))
                .map_err(words)?
                .into_iter()
                .find(|l| l.name == lib)
                .ok_or_else(|| format!("there is no library called {lib}"))?;
            let f = board
                .run(store.files(l.id, true, None))
                .map_err(words)?
                .into_iter()
                .find(|f| f.name == name)
                .ok_or_else(|| format!("{} has no file called {name}", l.name))?;
            filter.file = Some(f.id);
            format!("Use of {}/{}", l.name, f.name)
        }
    };
    let rows = board.run(store.file_use(filter)).map_err(words)?;
    let note = format!(
        "Days are in {} time; each use counts once per member, file and day.",
        zone.unwrap_or_else(|| "the server's".into())
    );

    let members = !matches!(of, Of::Member(_));
    let mut columns: Vec<String> = [
        "",
        "Views",
        "Streams",
        "Songs",
        "Downloads",
        "Unfinished",
        "Streamed",
        "Music",
        "Downloaded",
    ]
    .map(String::from)
    .to_vec();
    if members {
        columns.push("Members".into());
    }
    let by_period = Table {
        heading: "By period".into(),
        rows: periods(&rows, &tz, now)
            .into_iter()
            .map(|(name, t)| {
                let mut r = vec![
                    name.to_string(),
                    t.views.to_string(),
                    t.streams.to_string(),
                    t.songs.to_string(),
                    t.downloads.to_string(),
                    t.unfinished.to_string(),
                    size(t.streamed_bytes),
                    size(t.played_bytes),
                    size(t.downloaded_bytes),
                ];
                if members {
                    r.push(t.members.to_string());
                }
                r
            })
            .collect(),
        columns,
        more: 0,
    };

    let recent: Vec<UseRow>;
    let (rows, when) = match days {
        Some(d) => {
            let since = now - i64::from(d) * 86_400;
            recent = rows.into_iter().filter(|r| r.at >= since).collect();
            (
                &recent,
                if d == 1 {
                    "in the last day".to_string()
                } else {
                    format!("in the last {d} days")
                },
            )
        }
        None => (&rows, "ever".to_string()),
    };
    let mut tables = vec![by_period];
    match of {
        Of::Board => {
            tables.push(list(
                format!("Most used files, {when}"),
                "File",
                &by_file(rows, &tz),
                top,
                &tz,
                |k| &k.name,
            ));
            tables.push(list(
                format!("Most active members, {when}"),
                "Member",
                &by_member(rows, &tz),
                top,
                &tz,
                |k| &k.username,
            ));
        }
        Of::Member(_) => {
            tables.push(list(
                format!("Their files, {when}"),
                "File",
                &by_file(rows, &tz),
                top,
                &tz,
                |k| &k.name,
            ));
        }
        Of::File(_) => {
            tables.push(list(
                format!("Who used it, {when}"),
                "Member",
                &by_member(rows, &tz),
                top,
                &tz,
                |k| &k.username,
            ));
        }
    }
    Ok(Report { title, note, tables })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_for_the_board_a_member_and_a_file() {
        let d = tempfile::tempdir().expect("dir");
        std::fs::write(
            d.path().join("thea-server.toml"),
            thea_server::config::template("Castle BBS"),
        )
        .expect("write");
        let b = Board::open(d.path()).expect("open");
        b.run(thea_server::starter::seed(&b.store)).expect("seed");
        b.run(b.store.create_user("Ann", "a good password", false))
            .expect("ann");

        let r = report(&b, &Of::Board, None, 10).expect("board");
        assert_eq!(r.tables.len(), 3);
        assert_eq!(r.tables[0].rows.len(), 4, "four periods");
        assert_eq!(r.tables[0].columns.last().map(String::as_str), Some("Members"));
        assert!(r.tables[1].rows.is_empty(), "nothing used yet");

        let r = report(&b, &Of::Member("ann".into()), Some(7), 10).expect("ann");
        assert_eq!(r.title, "Files used by Ann");
        assert_eq!(r.tables.len(), 2);
        assert_eq!(r.tables[1].heading, "Their files, in the last 7 days");
        assert!(report(&b, &Of::Member("nobody".into()), None, 10).is_err());

        // Ann views a file and downloads it.
        let main = b
            .run(b.store.libraries(None))
            .expect("libraries")
            .into_iter()
            .find(|l| l.name == "main")
            .expect("main");
        let config = b.config().expect("config");
        let folder = thea_server::files::folder(&config, &main);
        std::fs::create_dir_all(&folder).expect("folder");
        std::fs::write(folder.join("hello.txt"), "hello there").expect("file");
        b.run(crate::areas::scan(&b.store, &config, &main)).expect("scan");
        let f = b
            .run(b.store.files(main.id, true, None))
            .expect("files")
            .into_iter()
            .find(|f| f.name == "hello.txt")
            .expect("hello");
        let ann = b.run(b.store.user_by_username("Ann")).expect("ann").expect("ann");
        b.run(b.store.charge_media(ann.id, f.id, "view", 1))
            .expect("view");
        let (row, _) = b
            .run(b.store.charge_download(None, ann.id, f.id, f.size))
            .expect("download");
        b.run(b.store.finish_download(row, ann.id, f.id)).expect("done");

        let r = report(&b, &Of::Board, None, 10).expect("board");
        let files = &r.tables[1];
        assert_eq!(files.rows.len(), 1);
        assert_eq!(files.rows[0][..4], ["1", "0", "0", "1"], "{:?}", files.rows);
        assert_eq!(files.rows[0].last().map(String::as_str), Some("main/hello.txt"));
        assert_eq!(r.tables[2].rows[0].last().map(String::as_str), Some("Ann"));
        let r = report(&b, &Of::File("main/hello.txt".into()), None, 10).expect("file");
        assert_eq!(r.title, "Use of main/hello.txt");
        assert_eq!(r.tables[1].rows.len(), 1, "one member used it");
        assert_eq!(report(&b, &Of::Board, None, 0).expect("top 0").tables[1].more, 1);

        assert!(
            report(&b, &Of::File("welcome.txt".into()), None, 10).is_err(),
            "needs library/"
        );
        assert!(report(&b, &Of::File("main/nothing.txt".into()), None, 10).is_err());
    }
}
