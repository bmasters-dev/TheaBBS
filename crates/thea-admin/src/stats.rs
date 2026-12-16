//! `thea-admin stats`: views, streams, songs and downloads for the whole board,
//! one member or one file (D-60).

use thea_server::facts::{TIME_ZONE, json_string, time_zone};
use thea_server::stats::{Line, Tally, by_file, by_member, date_words, periods};
use thea_store::Store;
use thea_store::stats::{UseFilter, UseRow};

/// What the statistics are about.
pub enum Of<'a> {
    Board,
    Member(&'a str),
    File(&'a str, &'a str),
}

pub async fn show(store: &Store, of: Of<'_>, days: Option<u32>, top: usize) -> Result<(), String> {
    let zone = json_string(
        store
            .setting(TIME_ZONE)
            .await
            .map_err(super::words_of)?
            .as_deref(),
    );
    let tz = time_zone(None, zone.as_deref());
    let now = thea_store::now();
    let mut filter = UseFilter::default();
    let title = match of {
        Of::Board => "Files used on the whole board".to_string(),
        Of::Member(username) => {
            let u = super::find_user(store, username).await?;
            filter.user = Some(u.id);
            format!("Files used by {}", u.username)
        }
        Of::File(lib, name) => {
            let (l, f) = super::find_file(store, lib, name).await?;
            filter.file = Some(f.id);
            format!("Use of {}/{}", l.name, f.name)
        }
    };
    let rows = store.file_use(filter).await.map_err(super::words_of)?;
    let zone_words = zone.unwrap_or_else(|| "the server's".into());
    println!("{title} (days in {zone_words} time; each counts once per member, file and day):");
    println!();
    let members = !matches!(of, Of::Member(_));
    println!(
        "{:<12}{:>7}{:>9}{:>7}{:>11}{:>12}{:>12}{:>12}{:>12}{}",
        "",
        "Views",
        "Streams",
        "Songs",
        "Downloads",
        "Unfinished",
        "Streamed",
        "Music",
        "Downloaded",
        if members { "   Members" } else { "" }
    );
    for (name, t) in periods(&rows, &tz, now) {
        println!(
            "{name:<12}{:>7}{:>9}{:>7}{:>11}{:>12}{:>12}{:>12}{:>12}{}",
            t.views,
            t.streams,
            t.songs,
            t.downloads,
            t.unfinished,
            size_words(t.streamed_bytes),
            size_words(t.played_bytes),
            size_words(t.downloaded_bytes),
            if members {
                format!("{:>10}", t.members)
            } else {
                String::new()
            }
        );
    }

    let recent: Vec<UseRow>;
    let (rows, when) = match days {
        Some(d) => {
            let since = now - i64::from(d) * 86_400;
            recent = rows.into_iter().filter(|r| r.at >= since).collect();
            let when = if d == 1 {
                "in the last day".to_string()
            } else {
                format!("in the last {d} days")
            };
            (&recent, when)
        }
        None => (&rows, "ever".to_string()),
    };
    match of {
        Of::Board => {
            list(
                &format!("Most used files, {when}"),
                "File",
                &by_file(rows, &tz),
                top,
                &tz,
                |k| &k.name,
            );
            list(
                &format!("Most active members, {when}"),
                "Member",
                &by_member(rows, &tz),
                top,
                &tz,
                |k| &k.username,
            );
        }
        Of::Member(_) => list(
            &format!("Their files, {when}"),
            "File",
            &by_file(rows, &tz),
            top,
            &tz,
            |k| &k.name,
        ),
        Of::File(..) => list(
            &format!("Who used it, {when}"),
            "Member",
            &by_member(rows, &tz),
            top,
            &tz,
            |k| &k.username,
        ),
    }
    Ok(())
}

/// Bytes for the tables: a plain 0 rather than "0 bytes".
fn size_words(bytes: u64) -> String {
    if bytes == 0 {
        "0".into()
    } else {
        thea_server::files::size_words(bytes)
    }
}

fn list<K>(
    title: &str,
    what: &str,
    lines: &[Line<K>],
    top: usize,
    tz: &jiff::tz::TimeZone,
    name: impl Fn(&K) -> &String,
) {
    println!();
    if lines.is_empty() {
        println!("{title}: none.");
        return;
    }
    println!("{title}:");
    println!(
        "  {:>5}{:>9}{:>7}{:>11}{:>12}{:>12}  {:<10}  {what}",
        "Views", "Streams", "Songs", "Downloads", "Unfinished", "Bytes", "Last used"
    );
    for l in lines.iter().take(top) {
        let Tally {
            views,
            streams,
            songs,
            downloads,
            unfinished,
            ..
        } = l.tally;
        println!(
            "  {views:>5}{streams:>9}{songs:>7}{downloads:>11}{unfinished:>12}{:>12}  {:<10}  {}",
            size_words(l.tally.bytes()),
            date_words(l.last, tz),
            name(&l.key)
        );
    }
    if lines.len() > top {
        println!("  … and {} more (--top <n> shows more).", lines.len() - top);
    }
}
