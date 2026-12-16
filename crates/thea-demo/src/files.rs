//! The file libraries under the forums: pictures, music, videos and
//! documents, with uploaders, downloads, views, plays, star ratings,
//! prices, uploads waiting for approval and one turned down.

use crate::media::{self, Item, Kind as MediaKind};
use crate::people::{ADMIN, DEMO};
use crate::words::Topic;
use crate::{Demo, R, db, st};
use thea_store::activity::Kind;
use thea_store::files::{FileStatus, Library, Media, NewFile, View};

struct Lib {
    name: &'static str,
    title: &'static str,
    forum: &'static str,
    description: &'static str,
    kind: MediaKind,
    view: View,
    topic: Topic,
}

const LIBRARIES: [Lib; 4] = [
    Lib {
        name: "gallery",
        title: "Cloud pictures",
        forum: "pixels",
        description: "Skies, clouds and glossy pixels by the members",
        kind: MediaKind::Picture,
        view: View::Thumbnails,
        topic: Topic::Pixels,
    },
    Lib {
        name: "songs",
        title: "Songs",
        forum: "music",
        description: "Music made by members and friends of the board",
        kind: MediaKind::Music,
        view: View::Details,
        topic: Topic::Music,
    },
    Lib {
        name: "videos",
        title: "Sky videos",
        forum: "skies",
        description: "Time-lapses and short films of the sky",
        kind: MediaKind::Video,
        view: View::Thumbnails,
        topic: Topic::Skies,
    },
    Lib {
        name: "documents",
        title: "Documents",
        forum: "tech",
        description: "Guides, notes and how-tos",
        kind: MediaKind::Document,
        view: View::Details,
        topic: Topic::Tech,
    },
];

/// A file as planned: what, by whom, when.
struct Upload {
    item: Item,
    lib: usize,
    by: usize,
    at: i64,
    pending: bool,
    rejected: Option<&'static str>,
}

pub async fn fill(d: &mut Demo) -> R<()> {
    let mut rng = d.rng.fork("files");
    // The media: from the folder given, else made here.
    let made_dir = d.config.dir.join(".thea-demo-made");
    let mut items = match &d.media {
        Some(m) => media::read(m)?,
        None => Vec::new(),
    };
    if items.is_empty() {
        if d.media.is_some() {
            eprintln!("thea-demo: the media folder has no files: making a few instead");
        }
        items = media::made(&made_dir, &mut rng)?;
    }
    // The libraries.
    let mut libs: Vec<Library> = Vec::new();
    for (i, l) in LIBRARIES.iter().enumerate() {
        let forum = d
            .store
            .forum_by_name(l.forum)
            .await
            .map_err(st)?
            .ok_or_else(|| format!("no forum {}", l.forum))?;
        let path = thea_server::files::default_path(l.name);
        let existing = d.store.libraries(None).await.map_err(st)?;
        thea_server::files::new_folder(&d.config, &existing, -1 - i as i64, &path)?;
        let lib = d
            .store
            .create_library(forum.id, l.name, l.title, &path, true)
            .await
            .map_err(st)?;
        d.store
            .set_library(lib.id, None, Some(l.description), None, None)
            .await
            .map_err(st)?;
        d.store.set_library_view(lib.id, l.view).await.map_err(st)?;
        libs.push(
            d.store
                .library(lib.id)
                .await
                .map_err(st)?
                .ok_or("a library vanished")?,
        );
    }
    d.count("file libraries", libs.len() as i64);

    // Who uploaded what, and when.
    let mut plan: Vec<Upload> = Vec::new();
    let admin = d.index(ADMIN);
    for item in items {
        let lib = LIBRARIES.iter().position(|l| l.kind == item.kind).unwrap_or(3);
        let named = item
            .uploader
            .as_deref()
            .and_then(|u| d.people.iter().position(|p| p.name().eq_ignore_ascii_case(u)));
        let by = named.unwrap_or_else(|| {
            if rng.chance(0.2) {
                admin
            } else {
                d.someone(Some(LIBRARIES[lib].topic), &[])
            }
        });
        let after = d.people[by].joined_at.max(d.start + 5 * 86_400);
        let Some(at) = d.moment(by, after, d.now - 3 * 86_400) else {
            continue;
        };
        plan.push(Upload {
            pending: item.pending,
            item,
            lib,
            by,
            at,
            rejected: None,
        });
    }
    // The demo's Visitor shared a picture once.
    let demo = d.index(DEMO);
    if let Some(u) = plan.iter_mut().find(|u| u.lib == 0 && u.by != admin) {
        u.by = demo;
        let after = d.people[demo].joined_at + 7 * 86_400;
        if let Some(at) = d.moment(demo, after, d.now - 5 * 86_400) {
            u.at = at;
        }
    }
    // The newest uploads by members whose uploads wait are waiting still,
    // unless the manifest said which.
    if !plan.iter().any(|u| u.pending) {
        // Only uploads that really wait: trusted members' skip it.
        let mut waits = vec![false; d.people.len()];
        for (i, p) in d.people.iter().enumerate() {
            let flags = d.store.flags_of(p.id).await.map_err(st)?;
            waits[i] = !flags
                .iter()
                .any(|f| f == thea_server::files::TRUSTED || f == "admin");
        }
        let mut newest: Vec<usize> = (0..plan.len())
            .filter(|i| plan[*i].by != admin && plan[*i].by != demo && waits[plan[*i].by])
            .collect();
        newest.sort_by_key(|i| std::cmp::Reverse(plan[*i].at));
        for i in newest.into_iter().take(2) {
            let p = plan[i].by;
            if let Some(at) = d.moment(p, d.now - 3 * 86_400, d.now - 600) {
                plan[i].at = at;
            }
            plan[i].pending = true;
        }
    }
    // One upload was turned down: a blurry copy of a sky.
    let newbie = d
        .people
        .iter()
        .rposition(|p| p.active() && p.spec.template == crate::people::NEW)
        .unwrap_or(demo);
    if let Some(at) = d.moment(newbie, d.now - 20 * 86_400, d.now - 2 * 86_400) {
        let path = made_dir.join("blurry-cloud-maybe.png");
        std::fs::create_dir_all(&made_dir).map_err(|e| format!("{}: {e}", made_dir.display()))?;
        std::fs::write(&path, media::sky(&mut rng, 160, 100))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        plan.push(Upload {
            item: Item {
                path,
                name: "blurry-cloud-maybe.png".into(),
                kind: MediaKind::Picture,
                title: "Is this a cloud?".into(),
                description: "Took it through the kitchen window, sorry about the steam.".into(),
                uploader: None,
                price: None,
                pending: true,
            },
            lib: 0,
            by: newbie,
            at,
            pending: true,
            rejected: Some("Too blurry to tell which cloud it is: try again on a clearer day!"),
        });
    }
    plan.sort_by_key(|u| u.at);

    // Into the libraries, oldest first.
    let mut approved: Vec<(i64, usize, i64, i64)> = Vec::new(); // file, uploader, at, size
    let (mut pending_n, mut rejected_n) = (0, 0);
    let mut priced = 0;
    for u in &plan {
        let lib = &libs[u.lib];
        let folder = thea_server::files::folder(&d.config, lib);
        let target = folder.join(&u.item.name);
        std::fs::copy(&u.item.path, &target)
            .map_err(|e| format!("copying {}: {e}", u.item.path.display()))?;
        let size = std::fs::metadata(&target).map_err(|e| e.to_string())?.len() as i64;
        let hash = thea_server::files::hash_file(&target).map_err(|e| e.to_string())?;
        if d.store.file_with_hash(&hash).await.map_err(st)?.is_some() {
            let _ = std::fs::remove_file(&target);
            continue;
        }
        let person = &d.people[u.by];
        // The admin's uploads, and trusted members', skip the wait.
        let flags = d.store.flags_of(person.id).await.map_err(st)?;
        let trusted = u.by == admin
            || flags
                .iter()
                .any(|f| f == thea_server::files::TRUSTED || f == "admin");
        let waits = !trusted;
        let doc = thea_rtext::from_markdown(&u.item.description);
        let text = thea_rtext::plain(&doc);
        let f = d
            .store
            .add_file(&NewFile {
                library: lib.id,
                name: &u.item.name,
                title: &u.item.title,
                description: &doc.to_cbor(),
                description_text: &text,
                size,
                hash,
                file_date: u.at,
                uploaded_by: Some(person.id),
                status: if waits {
                    FileStatus::Pending
                } else {
                    FileStatus::Approved
                },
            })
            .await
            .map_err(st)?;
        thea_server::files::describe(&d.store, &d.config, f.id, &target, &u.item.name)
            .await
            .map_err(st)?;
        d.store.count_upload(person.id, size).await.map_err(st)?;
        d.set_time("files", "uploaded_at", f.id, u.at).await?;
        let note = if waits { ", waiting for approval" } else { "" };
        d.note_on(
            u.at,
            Kind::Upload,
            u.by,
            Some(f.id),
            format!("{} to {}{note}", f.name, lib.name),
        );
        if let Some(price) = u.item.price {
            d.store.set_file_price(f.id, price).await.map_err(st)?;
            priced += 1;
        }
        if !waits {
            approved.push((f.id, u.by, u.at, size));
            continue;
        }
        if u.pending && u.rejected.is_none() {
            pending_n += 1;
            continue;
        }
        // The admin looks at it on their next visit.
        let at = d
            .next_moment(admin, u.at + 600)
            .unwrap_or(u.at + 3600)
            .min(d.now - 300);
        let row = d.store.file(f.id).await.map_err(st)?.ok_or("a file vanished")?;
        let (kind, said, why) = match u.rejected {
            Some(reason) => {
                let said = thea_server::files::reject(&d.store, &d.config, lib, &row, reason).await?;
                rejected_n += 1;
                (Kind::FileRejected, said, format!(" The reason: {reason}"))
            }
            None => {
                let said = thea_server::files::approve(&d.store, &d.config, &row, 0).await?;
                approved.push((f.id, u.by, at, size));
                (Kind::FileApproved, said, String::new())
            }
        };
        sqlx::query("UPDATE mail_waiting SET created_at = ? WHERE id = (SELECT max(id) FROM mail_waiting)")
            .bind(at)
            .execute(&d.db)
            .await
            .map_err(db)?;
        d.note_on(
            at,
            kind,
            admin,
            Some(f.id),
            format!("{} in {}: {said}{why}", row.name, lib.name),
        );
    }
    // A few files have prices, if the manifest gave none.
    if priced == 0 {
        let mut candidates: Vec<i64> = approved.iter().map(|a| a.0).collect();
        rng.shuffle(&mut candidates);
        for id in candidates.into_iter().take(3) {
            d.store
                .set_file_price(id, *rng.pick(&[5, 8, 10, 12]))
                .await
                .map_err(st)?;
            priced += 1;
        }
    }
    // The starter's own files are used too.
    for name in ["main", "uploads"] {
        if let Some(l) = d.store.library_by_name(name).await.map_err(st)? {
            for f in d.store.files(l.id, false, None).await.map_err(st)? {
                sqlx::query("UPDATE files SET uploaded_at = ?, file_date = ? WHERE id = ?")
                    .bind(d.start + 3600)
                    .bind(d.start + 3600)
                    .bind(f.id)
                    .execute(&d.db)
                    .await
                    .map_err(db)?;
                approved.push((f.id, usize::MAX, d.start + 3600, f.size));
            }
        }
    }
    use_files(d, &approved).await?;
    // What the Visitor has seen of each library: some time ago, so a few are new.
    let demo_id = d.people[demo].id;
    for l in d.store.libraries(None).await.map_err(st)? {
        let seen = d.now - rng.range(6, 30) * 86_400;
        sqlx::query("INSERT OR REPLACE INTO library_seen (user_id, library_id, seen_until) VALUES (?, ?, ?)")
            .bind(demo_id)
            .bind(l.id)
            .bind(seen)
            .execute(&d.db)
            .await
            .map_err(db)?;
    }
    let _ = std::fs::remove_dir_all(&made_dir);
    d.count("files", approved.len() as i64 + pending_n);
    d.count("files waiting for approval", pending_n);
    d.count("files turned down", rejected_n);
    d.count("files with a price", priced);
    Ok(())
}

/// Downloads, views, streams, plays and ratings of the approved files.
async fn use_files(d: &mut Demo, files: &[(i64, usize, i64, i64)]) -> R<()> {
    let mut rng = d.rng.fork("use");
    let mut balances: std::collections::HashMap<i64, i64> = std::collections::HashMap::new();
    let (mut downloads, mut views, mut streams, mut plays, mut ratings, mut payments) = (0, 0, 0, 0, 0, 0);
    let mut tx_rows: Vec<(i64, i64, i64, &'static str, i64)> = Vec::new(); // media charges
    let mut dl_rows: Vec<(i64, i64, i64, i64, bool)> = Vec::new();
    let mut rating_rows: Vec<(i64, i64, i64, i64)> = Vec::new();
    for &(file, by, at, size) in files {
        let row = d.store.file(file).await.map_err(st)?.ok_or("a file vanished")?;
        let library = d
            .store
            .library(row.library_id)
            .await
            .map_err(st)?
            .ok_or("a library vanished")?;
        let price = if row.price > 0 { row.price } else { library.price };
        // How liked it is: a few favorites, many quiet ones.
        let popularity = rng.unit().powf(1.8);
        let quality = 2.6 + rng.unit() * 2.3;
        let not: Vec<usize> = if by == usize::MAX { Vec::new() } else { vec![by] };
        let n_down = 1 + (popularity * 22.0) as usize;
        let mut paid: Vec<usize> = Vec::new();
        for _ in 0..n_down {
            let Some((p, t)) = d.someone_on(None, &not, at + 600, d.now - 120) else {
                continue;
            };
            let uid = d.people[p].id;
            if price > 0 && !paid.contains(&p) {
                let have = match balances.get(&uid) {
                    Some(b) => *b,
                    None => d.store.balance(uid).await.map_err(st)?,
                };
                if have < price {
                    continue;
                }
                balances.insert(uid, have - price);
                sqlx::query(
                    "INSERT INTO credit_ledger (user_id, at, amount, kind, reason, related) VALUES (?, ?, ?, 'file', ?, ?)",
                )
                .bind(uid)
                .bind(t - 5)
                .bind(-price)
                .bind(&row.name)
                .bind(file)
                .execute(&d.db)
                .await
                .map_err(db)?;
                d.note_on(
                    t - 5,
                    Kind::Credit,
                    p,
                    None,
                    format!("paid {} for {}", credits(price), row.name),
                );
                paid.push(p);
                payments += 1;
            }
            let whole = !rng.chance(0.05);
            let bytes = if whole {
                size
            } else {
                size * rng.range(5, 90) / 100
            };
            dl_rows.push((file, uid, t, bytes, whole));
            if whole {
                d.note_on(t + 20, Kind::Download, p, Some(file), row.name.clone());
                downloads += 1;
            }
        }
        // Looking, watching and listening, which cost nothing.
        let (kind, n) = match row.media {
            Some(Media::Picture) => ("view", 3 + (popularity * 70.0) as usize),
            Some(Media::Video) => ("stream", 2 + (popularity * 40.0) as usize),
            Some(Media::Music) => ("music", 3 + (popularity * 60.0) as usize),
            None => ("", 0),
        };
        for _ in 0..n {
            let Some((p, t)) = d.someone_on(None, &[], at + 300, d.now - 60) else {
                continue;
            };
            let amount = match kind {
                "view" => 1,
                "stream" => size * rng.range(20, 100) / 100,
                _ => size,
            };
            tx_rows.push((d.people[p].id, file, t, kind, amount));
            match kind {
                "view" => views += 1,
                "stream" => streams += 1,
                _ => plays += 1,
            }
        }
        if row.media.is_some() {
            let n_rate = 2 + (popularity * 16.0) as usize;
            let mut rated: Vec<usize> = not.clone();
            for _ in 0..n_rate {
                let Some((p, t)) = d.someone_on(None, &rated, at + 900, d.now - 60) else {
                    continue;
                };
                rated.push(p);
                // Now and then a one-star bandit.
                let stars = if rng.chance(0.06) {
                    1
                } else {
                    (quality + (rng.unit() - 0.5) * 1.6).round().clamp(1.0, 5.0) as i64
                };
                rating_rows.push((file, d.people[p].id, stars, t));
                ratings += 1;
            }
        }
    }
    let mut tx = d.db.begin().await.map_err(db)?;
    dl_rows.sort_by_key(|r| r.2);
    for (file, user, at, bytes, whole) in dl_rows {
        sqlx::query("INSERT INTO file_downloads (file_id, user_id, at, bytes, whole) VALUES (?, ?, ?, ?, ?)")
            .bind(file)
            .bind(user)
            .bind(at)
            .bind(bytes)
            .bind(whole)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
    }
    tx_rows.sort_by_key(|r| r.2);
    for (user, file, at, kind, amount) in tx_rows {
        sqlx::query("INSERT INTO media_charges (user_id, file_id, at, kind, amount) VALUES (?, ?, ?, ?, ?)")
            .bind(user)
            .bind(file)
            .bind(at)
            .bind(kind)
            .bind(amount)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
    }
    for (file, user, stars, at) in rating_rows {
        sqlx::query("INSERT OR REPLACE INTO file_ratings (file_id, user_id, stars, at) VALUES (?, ?, ?, ?)")
            .bind(file)
            .bind(user)
            .bind(stars)
            .bind(at)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
    }
    // The counters the board keeps beside the rows.
    for sql in [
        "UPDATE files SET download_count = (SELECT count(*) FROM file_downloads d WHERE d.file_id = files.id AND d.whole = 1)",
        "UPDATE users SET downloads = (SELECT count(*) FROM file_downloads d WHERE d.user_id = users.id AND d.whole = 1),
                          download_bytes = (SELECT ifnull(sum(bytes), 0) FROM file_downloads d WHERE d.user_id = users.id AND d.bytes > 0)",
    ] {
        sqlx::query(sql).execute(&mut *tx).await.map_err(db)?;
    }
    tx.commit().await.map_err(db)?;
    d.count("file downloads", downloads);
    d.count("pictures viewed", views);
    d.count("videos streamed", streams);
    d.count("songs played", plays);
    d.count("star ratings", ratings);
    d.count("files paid for with credits", payments);
    Ok(())
}

pub fn credits(n: i64) -> String {
    if n == 1 {
        "1 credit".into()
    } else {
        format!("{n} credits")
    }
}
