//! The activity log (M6 step 6.1), against a real database file.

use thea_store::Store;
use thea_store::activity::{Entry, Filter, Kind};

async fn fresh() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = Store::open(&dir.path().join("board.db")).await.expect("open");
    (dir, store)
}

#[tokio::test]
async fn entries_are_written_read_filtered_and_pruned() {
    let (_dir, s) = fresh().await;
    let ann = s.create_user("Ann", "a good password", false).await.expect("ann");
    let e = Entry::new(Kind::SignIn, Some(ann.id), "from 127.0.0.1").connection(Some(3));
    assert!(s.log_activity(&e).await.expect("log"));
    s.log_activity(&Entry::new(Kind::BadSignIn, None, "username \"Bob\""))
        .await
        .expect("log");
    s.log_activity(&Entry::new(Kind::Upload, Some(ann.id), "demo.zip").about(42))
        .await
        .expect("log");

    let all = s.activity(&Filter::default()).await.expect("read");
    let kinds: Vec<&str> = all.iter().map(|r| r.kind.as_str()).collect();
    assert_eq!(kinds, ["sign_in", "bad_sign_in", "upload"]);
    assert_eq!(all[0].username.as_deref(), Some("Ann"));
    assert_eq!(all[0].connection, Some(3));
    assert_eq!(all[1].user, None);
    assert_eq!(all[2].related, Some(42));

    let anns = s
        .activity(&Filter {
            user: Some(ann.id),
            ..Filter::default()
        })
        .await
        .expect("read");
    assert_eq!(anns.len(), 2);
    let uploads = s
        .activity(&Filter {
            kind: Some(Kind::Upload),
            ..Filter::default()
        })
        .await
        .expect("read");
    assert_eq!(uploads.len(), 1);
    let newest = s
        .activity(&Filter {
            limit: 2,
            ..Filter::default()
        })
        .await
        .expect("read");
    assert_eq!(
        newest.iter().map(|r| r.kind.as_str()).collect::<Vec<_>>(),
        ["bad_sign_in", "upload"]
    );

    assert_eq!(s.prune_activity(thea_store::now() + 1).await.expect("prune"), 3);
    assert!(s.activity(&Filter::default()).await.expect("read").is_empty());
}

#[tokio::test]
async fn a_kind_switched_off_is_not_written() {
    let (_dir, s) = fresh().await;
    assert_eq!(s.activity_kinds().await.expect("kinds").len(), Kind::ALL.len());
    s.set_activity_kinds(&[Kind::SignIn, Kind::SignOut])
        .await
        .expect("set");
    assert_eq!(
        s.activity_kinds().await.expect("kinds"),
        [Kind::SignIn, Kind::SignOut]
    );
    assert!(
        !s.log_activity(&Entry::new(Kind::Download, None, "x"))
            .await
            .expect("log")
    );
    assert!(
        s.log_activity(&Entry::new(Kind::SignOut, None, "x"))
            .await
            .expect("log")
    );
    assert_eq!(s.activity(&Filter::default()).await.expect("read").len(), 1);
}
