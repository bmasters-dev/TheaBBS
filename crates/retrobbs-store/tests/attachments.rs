//! Mail attachments: uploads for unsent letters, letters that bring them,
//! who may fetch them, and when their files can go.
#![allow(clippy::unwrap_used)]

use retrobbs_store::Store;
use retrobbs_store::mail::Folder;

async fn fresh() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("board.db")).await.unwrap();
    (dir, store)
}

#[tokio::test]
async fn letters_bring_their_files_and_the_last_copy_takes_them() {
    let (_d, s) = fresh().await;
    let sam = s.create_user("Sam", "a good password", false).await.unwrap().id;
    let pat = s.create_user("Pat", "a good password", false).await.unwrap().id;
    let kim = s.create_user("Kim", "a good password", false).await.unwrap().id;
    let (a, b) = (vec![1u8; 32], vec![2u8; 32]);

    s.begin_attachment(sam, &a, 100).await.unwrap();
    s.begin_attachment(sam, &b, 50).await.unwrap();
    assert_eq!(s.unsent_attachments(sam, &[]).await.unwrap(), (2, 150));
    assert_eq!(s.unsent_attachments(sam, &a).await.unwrap(), (1, 50));
    // Not sendable until done.
    let to = [(pat, "Pat".to_string())];
    assert!(
        s.send_mail_with(Some(sam), "Sam", &to, b"sealed", &[(100, a.clone())])
            .await
            .is_err()
    );
    s.attachment_done(sam, &a).await.unwrap();
    s.attachment_done(sam, &b).await.unwrap();
    // Someone else's upload is not Sam's to send.
    assert!(
        s.send_mail_with(Some(kim), "Kim", &to, b"sealed", &[(100, a.clone())])
            .await
            .is_err()
    );
    s.send_mail_with(
        Some(sam),
        "Sam",
        &to,
        b"sealed",
        &[(100, a.clone()), (50, b.clone())],
    )
    .await
    .unwrap();
    assert_eq!(s.unsent_attachments(sam, &[]).await.unwrap(), (0, 0));
    // Taken once: the same upload does not go out twice.
    assert!(
        s.send_mail_with(Some(sam), "Sam", &to, b"sealed", &[(100, a.clone())])
            .await
            .is_err()
    );

    let inbox = s.mail_folder(pat, Folder::Inbox, 10).await.unwrap();
    let sent = s.mail_folder(sam, Folder::Sent, 10).await.unwrap();
    let ids: Vec<(i64, Vec<u8>)> = inbox[0]
        .attachments
        .iter()
        .map(|x| (x.size, x.hash.clone()))
        .collect();
    assert_eq!(ids, [(100, a.clone()), (50, b.clone())]);
    let first = inbox[0].attachments[0].id;
    // Sender and recipient may fetch; Kim may not.
    assert!(s.attachment_for(pat, first).await.unwrap().is_some());
    assert!(s.attachment_for(sam, first).await.unwrap().is_some());
    assert!(s.attachment_for(kim, first).await.unwrap().is_none());

    // The files stay while a copy is left, and go with the last one.
    assert!(s.delete_mail(pat, inbox[0].id).await.unwrap().is_empty());
    assert!(s.attachment_for(pat, first).await.unwrap().is_none());
    let mut gone = s.delete_mail(sam, sent[0].id).await.unwrap();
    gone.sort();
    assert_eq!(gone, [a.clone(), b.clone()]);

    // Uploads for letters never sent are cleared after a while; a file
    // another upload still holds is kept.
    s.begin_attachment(sam, &a, 100).await.unwrap();
    s.begin_attachment(kim, &a, 100).await.unwrap();
    s.begin_attachment(kim, &b, 50).await.unwrap();
    assert!(
        s.clear_unsent_attachments(0).await.unwrap().is_empty(),
        "none that old"
    );
    let mut gone = s.clear_unsent_attachments(i64::MAX).await.unwrap();
    gone.sort();
    assert_eq!(gone, [a, b]);
}
