//! Upload moderation and earned credit (D-61): approval with a bonus and a
//! letter, rejection, and credit once per downloading member up to a cap.
#![allow(clippy::unwrap_used)]

use retrobbs_store::Store;
use retrobbs_store::files::{FileStatus, NewFile};

async fn fresh() -> (tempfile::TempDir, Store, i64) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("board.db")).await.unwrap();
    let c = store.create_conference("main", "General").await.unwrap();
    let lib = store
        .create_library(c.id, "uploads", "Uploads", "files/uploads", true)
        .await
        .unwrap();
    (dir, store, lib.id)
}

fn upload<'a>(library: i64, name: &'a str, hash: u8, by: Option<i64>) -> NewFile<'a> {
    NewFile {
        library,
        name,
        title: "",
        description: b"",
        description_text: "",
        size: 1000,
        hash: [hash; 32],
        file_date: 1_000,
        uploaded_by: by,
        status: FileStatus::Pending,
    }
}

#[tokio::test]
async fn approval_brings_a_bonus_and_a_letter_and_rejection_deletes() {
    let (_d, s, lib) = fresh().await;
    let bob = s.create_user("Bob", "a good password", false).await.unwrap().id;
    let good = s.add_file(&upload(lib, "good.zip", 1, Some(bob))).await.unwrap();
    let junk = s.add_file(&upload(lib, "bars.webm", 2, Some(bob))).await.unwrap();

    assert!(
        s.approve_file(good.id, 300, Some(("Approved", b"body")))
            .await
            .unwrap()
    );
    assert_eq!(s.downloads_since(bob, 0).await.unwrap(), (-300, 0), "the bonus");
    assert!(
        !s.reject_file(good.id, None).await.unwrap(),
        "approved files are not rejected"
    );

    let before = s.accounts_version().await.unwrap();
    assert!(
        s.reject_file(junk.id, Some(("Turned down", b"why")))
            .await
            .unwrap()
    );
    assert!(s.file(junk.id).await.unwrap().is_none());
    assert!(
        s.accounts_version().await.unwrap() > before,
        "running boards hear of it"
    );
    assert!(!s.reject_file(junk.id, None).await.unwrap(), "only once");

    let letters: Vec<String> = s
        .waiting_mail(bob)
        .await
        .unwrap()
        .into_iter()
        .map(|w| w.subject)
        .collect();
    assert_eq!(letters, ["Approved", "Turned down"]);
}

#[tokio::test]
async fn credit_comes_once_per_member_up_to_the_cap() {
    let (_d, s, lib) = fresh().await;
    let bob = s.create_user("Bob", "a good password", false).await.unwrap().id;
    let mut members = Vec::new();
    for name in ["Ann", "Cal", "Dee"] {
        members.push(s.create_user(name, "a good password", false).await.unwrap().id);
    }
    let new = s.create_user("Neo", "a good password", false).await.unwrap().id;
    s.set_awaiting_approval(new, true).await.unwrap();
    let f = s.add_file(&upload(lib, "song.ogg", 3, Some(bob))).await.unwrap();

    // Nothing while it waits for approval.
    assert_eq!(s.earn_credit(f.id, members[0], 10, 2).await.unwrap(), None);
    assert!(s.approve_file(f.id, 0, None).await.unwrap());
    // Nothing for the uploader's own download, or a member not yet approved.
    assert_eq!(s.earn_credit(f.id, bob, 10, 2).await.unwrap(), None);
    assert_eq!(s.earn_credit(f.id, new, 10, 2).await.unwrap(), None);
    // 10% of 1000 bytes per member, once each, for two members.
    assert_eq!(
        s.earn_credit(f.id, members[0], 10, 2).await.unwrap(),
        Some((bob, 100))
    );
    assert_eq!(
        s.earn_credit(f.id, members[0], 10, 2).await.unwrap(),
        None,
        "once per member"
    );
    assert_eq!(
        s.earn_credit(f.id, members[1], 10, 2).await.unwrap(),
        Some((bob, 100))
    );
    assert_eq!(
        s.earn_credit(f.id, members[2], 10, 2).await.unwrap(),
        None,
        "the cap"
    );
    assert_eq!(s.credits_earned(f.id).await.unwrap(), (2, 200));
    assert_eq!(s.downloads_since(bob, 0).await.unwrap(), (-200, 0));
    // Credit off: nothing.
    assert_eq!(s.earn_credit(f.id, members[2], 0, 10).await.unwrap(), None);

    // Files the sysop put in the folder earn nobody anything.
    let mut theirs = upload(lib, "readme.txt", 4, None);
    theirs.status = FileStatus::Approved;
    let theirs = s.add_file(&theirs).await.unwrap();
    assert_eq!(s.earn_credit(theirs.id, members[0], 10, 2).await.unwrap(), None);
}
