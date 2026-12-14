//! What the sysop's statistics read (D-60): downloads, views and streams,
//! by member and by file, without upload credits.
#![allow(clippy::unwrap_used)]

use retrobbs_store::Store;
use retrobbs_store::files::{FileStatus, NewFile};
use retrobbs_store::stats::{Use, UseFilter};

#[tokio::test]
async fn every_charge_is_read_back_with_who_and_what() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(&dir.path().join("board.db")).await.unwrap();
    let c = s.create_conference("main", "General").await.unwrap();
    let lib = s
        .create_library(c.id, "main", "Main files", "files/main", true)
        .await
        .unwrap();
    let ann = s.create_user("Ann", "a good password", false).await.unwrap().id;
    let bob = s.create_user("Bob", "a good password", false).await.unwrap().id;
    let file = |name, hash, by, status| NewFile {
        library: lib.id,
        name,
        title: "",
        description: b"",
        description_text: "",
        size: 1000,
        hash: [hash; 32],
        file_date: 1_000,
        uploaded_by: by,
        status,
    };
    let clip = s
        .add_file(&file("clip.webm", 1, None, FileStatus::Approved))
        .await
        .unwrap();
    let up = s
        .add_file(&file("bob.zip", 2, Some(bob), FileStatus::Pending))
        .await
        .unwrap();
    // A bonus for Bob at approval: stored as a negative
    // download, and no use of the file.
    assert!(s.approve_file(up.id, 500, None).await.unwrap());

    s.charge_media(ann, clip.id, "stream", 700).await.unwrap();
    s.charge_media(ann, clip.id, "view", 1).await.unwrap();
    let (row, _) = s.charge_download(None, bob, clip.id, 1000).await.unwrap();
    s.finish_download(row, bob, clip.id).await.unwrap();

    let all = s.file_use(UseFilter::default()).await.unwrap();
    assert_eq!(all.len(), 3, "{all:?}");
    let download = all.iter().find(|r| r.kind == Use::Download).unwrap();
    assert_eq!(download.handle.as_deref(), Some("Bob"));
    assert_eq!(download.file_name.as_deref(), Some("clip.webm"));
    assert_eq!(download.library.as_deref(), Some("main"));
    assert_eq!((download.bytes, download.whole), (1000, true));
    let stream = all.iter().find(|r| r.kind == Use::Stream).unwrap();
    assert_eq!(stream.bytes, 700);
    assert_eq!(all.iter().find(|r| r.kind == Use::View).unwrap().bytes, 0);

    let anns = s
        .file_use(UseFilter {
            user: Some(ann),
            ..UseFilter::default()
        })
        .await
        .unwrap();
    assert_eq!(anns.len(), 2);
    assert!(
        s.file_use(UseFilter {
            file: Some(up.id),
            ..UseFilter::default()
        })
        .await
        .unwrap()
        .is_empty()
    );
    assert!(
        s.file_use(UseFilter {
            since: retrobbs_store::now() + 10,
            ..UseFilter::default()
        })
        .await
        .unwrap()
        .is_empty()
    );
}
