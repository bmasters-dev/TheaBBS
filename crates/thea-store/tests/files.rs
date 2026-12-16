//! File libraries: libraries, file records, approval, search upkeep and
//! "new since your last visit".
#![allow(clippy::unwrap_used)]

use thea_store::Store;
use thea_store::files::{FileStatus, Media, NewFile, View, file_name_problem};

async fn fresh() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("board.db")).await.unwrap();
    (dir, store)
}

fn new_file<'a>(library: i64, name: &'a str, hash: u8) -> NewFile<'a> {
    NewFile {
        library,
        name,
        title: "",
        description: b"",
        description_text: "",
        size: 10,
        hash: [hash; 32],
        file_date: 1_000,
        uploaded_by: None,
        status: FileStatus::Approved,
    }
}

#[tokio::test]
async fn libraries_are_named_and_kept_in_order() {
    let (_d, s) = fresh().await;
    let c = s.create_forum("main", "General").await.unwrap();
    let a = s
        .create_library(c.id, "main", "Main files", "files/main", false)
        .await
        .unwrap();
    s.create_library(c.id, "uploads", "Uploads", "files/uploads", true)
        .await
        .unwrap();
    assert!(s.create_library(c.id, "MAIN", "Again", "x", false).await.is_err());
    assert!(s.create_library(c.id, "a b", "x", "x", false).await.is_err());
    assert!(s.create_library(c.id, "ok", "x", " ", false).await.is_err());
    assert!(s.create_library(999, "nowhere", "x", "x", false).await.is_err());
    let names: Vec<String> = s
        .libraries(None)
        .await
        .unwrap()
        .into_iter()
        .map(|l| l.name)
        .collect();
    assert_eq!(names, ["main", "uploads"]);
    s.set_library(a.id, Some("Main library"), Some("Start here"), None, Some(true))
        .await
        .unwrap();
    let a = s.library_by_name("Main").await.unwrap().unwrap();
    assert_eq!(
        (
            a.title.as_str(),
            a.description.as_str(),
            a.path.as_str(),
            a.writable
        ),
        ("Main library", "Start here", "files/main", true)
    );
    s.remove_library(a.id).await.unwrap();
    assert_eq!(s.libraries(Some(c.id)).await.unwrap().len(), 1);
}

#[tokio::test]
async fn bad_file_names_are_refused() {
    for bad in [
        "",
        " ",
        "../x",
        "a/b",
        "a\\b",
        "..",
        ".hidden..",
        "..x",
        "x.",
        " x",
        "tab\there",
    ] {
        assert!(file_name_problem(bad).is_some(), "{bad:?} should be refused");
    }
    for good in ["readme.txt", "GAME.ZIP", "a b c.tar.gz", ".profile", "été.png"] {
        assert!(file_name_problem(good).is_none(), "{good:?} should pass");
    }
    let (_d, s) = fresh().await;
    let c = s.create_forum("main", "General").await.unwrap();
    let l = s
        .create_library(c.id, "main", "Main", "files", false)
        .await
        .unwrap();
    assert!(s.add_file(&new_file(l.id, "../escape", 1)).await.is_err());
}

#[tokio::test]
async fn files_are_listed_approved_and_counted() {
    let (_d, s) = fresh().await;
    let bob = s.create_user("Bob", "a good password", false).await.unwrap();
    let c = s.create_forum("main", "General").await.unwrap();
    let l = s
        .create_library(c.id, "main", "Main", "files", true)
        .await
        .unwrap();
    let readme = s.add_file(&new_file(l.id, "readme.txt", 1)).await.unwrap();
    assert!(
        s.add_file(&new_file(l.id, "README.TXT", 2)).await.is_ok(),
        "names keep their case"
    );
    assert!(
        s.add_file(&new_file(l.id, "readme.txt", 3)).await.is_err(),
        "one name per library"
    );
    let mut up = new_file(l.id, "game.zip", 4);
    up.uploaded_by = Some(bob.id);
    up.status = FileStatus::Pending;
    let game = s.add_file(&up).await.unwrap();
    assert_eq!(game.uploader.as_deref(), Some("Bob"));

    assert_eq!(s.files(l.id, false, None).await.unwrap().len(), 2);
    assert_eq!(
        s.files(l.id, false, Some(bob.id)).await.unwrap().len(),
        3,
        "uploaders see their own"
    );
    assert_eq!(s.files(l.id, true, None).await.unwrap().len(), 3);
    assert_eq!(s.pending_files().await.unwrap().len(), 1);
    assert_eq!(s.file_count().await.unwrap(), 2);
    let before = s.accounts_version().await.unwrap();
    assert!(s.approve_file(game.id, 5, None).await.unwrap());
    assert!(!s.approve_file(game.id, 5, None).await.unwrap(), "only once");
    assert!(
        s.accounts_version().await.unwrap() > before,
        "running boards hear of it"
    );
    // A bonus of 5 bytes goes to Bob as download allowance.
    assert_eq!(s.downloads_since(bob.id, 0).await.unwrap(), (-5, 0));
    assert_eq!(s.approved_among(&[game.id, 999]).await.unwrap().len(), 1);
    assert_eq!(s.file_count().await.unwrap(), 3);

    s.set_file_missing(readme.id, true).await.unwrap();
    assert_eq!(s.file_count().await.unwrap(), 2);
    s.set_file_bytes(readme.id, 99, &[9; 32], 2_000).await.unwrap();
    let r = s.file(readme.id).await.unwrap().unwrap();
    assert_eq!(
        (r.size, r.missing, r.hash.as_slice()),
        (99, false, &[9u8; 32][..])
    );
    assert_eq!(s.file_with_hash(&[4; 32]).await.unwrap().unwrap().id, game.id);

    s.set_file_text(game.id, "A fine game", b"", "Shoot the rocks")
        .await
        .unwrap();
    s.remove_file(readme.id).await.unwrap();
    assert!(s.file(readme.id).await.unwrap().is_none());
    assert!(s.remove_file(readme.id).await.is_err());
}

#[tokio::test]
async fn new_files_count_since_the_last_visit() {
    let (_d, s) = fresh().await;
    let ann = s.create_user("Ann", "a good password", true).await.unwrap();
    let c = s.create_forum("main", "General").await.unwrap();
    let l = s
        .create_library(c.id, "main", "Main", "files", false)
        .await
        .unwrap();
    s.add_file(&new_file(l.id, "one", 1)).await.unwrap();
    s.add_file(&new_file(l.id, "two", 2)).await.unwrap();
    assert_eq!(s.new_files(ann.id, l.id).await.unwrap(), 2);
    s.mark_library_seen(ann.id, l.id).await.unwrap();
    assert_eq!(s.new_files(ann.id, l.id).await.unwrap(), 0);
}

#[tokio::test]
async fn downloads_are_charged_once_and_counted_at_the_end() {
    let (_d, s) = fresh().await;
    let pat = s.create_user("Pat", "a good password", false).await.unwrap();
    let c = s.create_forum("main", "General").await.unwrap();
    let l = s
        .create_library(c.id, "main", "Main", "files", false)
        .await
        .unwrap();
    let mut f = new_file(l.id, "big.bin", 1);
    f.size = 1000;
    let f = s.add_file(&f).await.unwrap();
    // Half, then the line drops; a later call starts again from 0 but is
    // charged only past 500.
    let (row, n) = s.charge_download(None, pat.id, f.id, 500).await.unwrap();
    assert_eq!(n, 500);
    assert_eq!(s.transfer_confirmed(pat.id, f.id).await.unwrap(), 500);
    let (row2, n) = s.charge_download(None, pat.id, f.id, 300).await.unwrap();
    assert_ne!(row, row2);
    assert_eq!(n, 0);
    let (_, n) = s.charge_download(Some(row2), pat.id, f.id, 1000).await.unwrap();
    assert_eq!(n, 500);
    s.finish_download(row2, pat.id, f.id).await.unwrap();
    assert_eq!(s.downloads_since(pat.id, 0).await.unwrap(), (1000, 1));
    assert_eq!(s.transfer_confirmed(pat.id, f.id).await.unwrap(), 0);
    assert_eq!(s.file(f.id).await.unwrap().unwrap().download_count, 1);
    let u = s.user(pat.id).await.unwrap().unwrap();
    assert_eq!((u.downloads, u.download_bytes), (1, 1000));
    assert_eq!(s.downloads_since(pat.id, i64::MAX).await.unwrap(), (0, 0));
}

#[tokio::test]
async fn galleries_keep_a_view_media_and_their_own_charges() {
    let (_d, s) = fresh().await;
    let pat = s.create_user("Pat", "a good password", false).await.unwrap();
    let c = s.create_forum("main", "General").await.unwrap();
    let l = s
        .create_library(c.id, "pictures", "Pictures", "files/pictures", false)
        .await
        .unwrap();
    assert_eq!(l.view, View::Details);
    s.set_library_view(l.id, View::Thumbnails).await.unwrap();
    assert_eq!(
        s.library_by_name("pictures").await.unwrap().unwrap().view,
        View::Thumbnails
    );
    let f = s.add_file(&new_file(l.id, "dusk.png", 1)).await.unwrap();
    assert_eq!((f.media, f.duration, f.preview.clone()), (None, None, None));
    s.set_file_media(f.id, Some(Media::Picture), Some(&[7; 32]), None)
        .await
        .unwrap();
    s.set_file_preview(f.id, &[8; 32]).await.unwrap();
    let f = s.file(f.id).await.unwrap().unwrap();
    assert_eq!(f.media, Some(Media::Picture));
    assert_eq!(f.thumbnail.as_deref(), Some(&[7u8; 32][..]));
    assert_eq!(f.preview.as_deref(), Some(&[8u8; 32][..]));
    // Viewing and streaming are counted apart from downloads (D-57).
    s.charge_media(pat.id, f.id, "view", 1).await.unwrap();
    s.charge_media(pat.id, f.id, "stream", 4096).await.unwrap();
    s.charge_media(pat.id, f.id, "stream", 1024).await.unwrap();
    assert_eq!(s.media_used_since(pat.id, "view", 0).await.unwrap(), 1);
    assert_eq!(s.media_used_since(pat.id, "stream", 0).await.unwrap(), 5120);
    assert_eq!(s.downloads_since(pat.id, 0).await.unwrap(), (0, 0));
    // A new scan of a changed file forgets the old large copy.
    s.set_file_media(f.id, Some(Media::Picture), Some(&[9; 32]), None)
        .await
        .unwrap();
    assert_eq!(s.file(f.id).await.unwrap().unwrap().preview, None);
}

#[tokio::test]
async fn templates_take_the_new_allowances() {
    let (_d, s) = fresh().await;
    let t = s.create_template("viewers", "Look, do not take").await.unwrap();
    s.set_template_allowance(t.id, "view_files", "day", Some(50))
        .await
        .unwrap();
    s.set_template_allowance(t.id, "stream_bytes", "week", Some(1 << 30))
        .await
        .unwrap();
    assert!(
        s.set_template_allowance(t.id, "teleports", "day", Some(1))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn ratings_are_weighted_by_their_stars() {
    let (_d, s) = fresh().await;
    let c = s.create_forum("main", "General").await.unwrap();
    let l = s
        .create_library(c.id, "music", "Music", "files/music", false)
        .await
        .unwrap();
    let f = s.add_file(&new_file(l.id, "song.ogg", 1)).await.unwrap();
    assert_eq!((f.rating, f.ratings), (None, 0));
    let mut fans = Vec::new();
    for n in 0..11 {
        fans.push(
            s.create_user(&format!("Fan{n}"), "a good password", false)
                .await
                .unwrap()
                .id,
        );
    }
    // Ten 5-stars and one 1-star: 251 / 51, not the plain 4.6.
    for (i, u) in fans.iter().enumerate() {
        let stars = if i == 10 { 1 } else { 5 };
        s.rate_file(f.id, *u, Some(stars)).await.unwrap();
    }
    let rated = s.file(f.id).await.unwrap().unwrap();
    assert_eq!(rated.ratings, 11);
    assert!((rated.rating.unwrap() - 251.0 / 51.0).abs() < 1e-9);
    // Changing a rating replaces it; taking it back removes it.
    s.rate_file(f.id, fans[10], Some(5)).await.unwrap();
    assert_eq!(s.file(f.id).await.unwrap().unwrap().rating, Some(5.0));
    s.rate_file(f.id, fans[10], None).await.unwrap();
    assert_eq!(s.file(f.id).await.unwrap().unwrap().ratings, 10);
    assert!(s.rate_file(f.id, fans[0], Some(6)).await.is_err());
    assert_eq!(s.my_ratings(fans[0]).await.unwrap().get(&f.id), Some(&5));
    assert_eq!(s.file_ratings(f.id).await.unwrap().len(), 10);
    assert_eq!(s.clear_ratings(f.id).await.unwrap(), 10);
    assert_eq!(s.file(f.id).await.unwrap().unwrap().rating, None);
}
