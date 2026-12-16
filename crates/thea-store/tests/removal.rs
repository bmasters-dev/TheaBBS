//! Removing a member (#62, accounts.md §8): closing the account keeps what
//! they wrote for others; erasing takes that too. The handle is held.

use thea_store::Store;
use thea_store::activity::{Entry, Kind};
use thea_store::mail::Folder;
use thea_store::removal::{FORMER_MEMBER, How};

struct Board {
    s: Store,
    _dir: tempfile::TempDir,
    ann: i64,
    bob: i64,
    shared: i64,
    alone: i64,
    room: i64,
}

async fn board() -> Board {
    let dir = tempfile::tempdir().expect("dir");
    let s = Store::open(&dir.path().join("board.db")).await.expect("open");
    s.create_user("Sam", "a good password", true).await.expect("sam");
    let ann = s
        .create_user("Ann", "a good password", false)
        .await
        .expect("ann")
        .id;
    let bob = s
        .create_user("Bob", "a good password", false)
        .await
        .expect("bob")
        .id;
    let conf = s.create_forum("general", "General").await.expect("conf");
    let (shared, first) = s
        .new_topic(conf.id, ann, "Hello", b"hi all", None)
        .await
        .expect("topic");
    s.reply(shared, Some(first), bob, b"hi Ann", None)
        .await
        .expect("reply");
    let (alone, _) = s
        .new_topic(conf.id, ann, "Only me", b"nobody answered", None)
        .await
        .expect("topic");
    s.send_mail(Some(ann), "Ann", &[(bob, "Bob".into())], b"sealed")
        .await
        .expect("ann to bob");
    s.send_mail(Some(bob), "Bob", &[(ann, "Ann".into())], b"sealed")
        .await
        .expect("bob to ann");
    let room = s.create_room("lobby", "Lobby").await.expect("room").id;
    s.set_room_log("lobby", true).await.expect("log");
    s.log_line(room, Some(ann), "Ann", false, "hello")
        .await
        .expect("line");
    s.log_activity(&Entry::new(Kind::SignIn, Some(ann), "Ann signed in"))
        .await
        .expect("activity");
    Board {
        s,
        _dir: dir,
        ann,
        bob,
        shared,
        alone,
        room,
    }
}

#[tokio::test]
async fn removing_keeps_what_they_wrote_for_others() {
    let b = board().await;
    let s = &b.s;
    s.log_activity(&Entry::new(Kind::SignIn, Some(b.ann), "from 127.0.0.1"))
        .await
        .expect("log");
    s.log_activity(&Entry::new(Kind::Job, None, "the board's own"))
        .await
        .expect("log");
    // An upload of hers, and a file nobody uploaded (the guide test's A3).
    let forum = s.forum_by_name("general").await.expect("db").expect("forum");
    let lib = s
        .create_library(forum.id, "uploads", "Uploads", "files/uploads", true)
        .await
        .expect("library");
    let file = |name, hash, by| thea_store::files::NewFile {
        library: lib.id,
        name,
        title: "",
        description: b"",
        description_text: "",
        size: 10,
        hash: [hash; 32],
        file_date: 1_000,
        uploaded_by: by,
        status: thea_store::files::FileStatus::Approved,
    };
    let hers = s
        .add_file(&file("harbor.jpg", 1, Some(b.ann)))
        .await
        .expect("file")
        .id;
    let found = s.add_file(&file("found.txt", 2, None)).await.expect("file").id;
    let r = s.remove_user(b.ann, How::Remove).await.expect("remove");
    assert_eq!(r.username, "Ann");
    let hers = s.file(hers).await.expect("db").expect("hers");
    assert_eq!(hers.uploader.as_deref(), Some(FORMER_MEMBER));
    assert_eq!(s.file(found).await.expect("db").expect("found").uploader, None);
    s.set_uploader(hers.id, None).await.expect("nobody");
    assert_eq!(s.file(hers.id).await.expect("db").expect("hers").uploader, None);
    // Her entries read as a former member's, not as the board's (C10).
    let log = s
        .activity(&thea_store::activity::Filter::default())
        .await
        .expect("log");
    let who = |text: &str| {
        log.iter()
            .find(|r| r.text == text)
            .map(|r| r.username.clone())
            .expect(text)
    };
    assert_eq!(who("from 127.0.0.1").as_deref(), Some(FORMER_MEMBER));
    assert_eq!(who("the board's own"), None);
    assert_eq!(r.letters, 2, "her inbox and sent copies");
    assert!(s.user_by_username("Ann").await.expect("ann").is_none());

    // Her posts stay, by nobody now.
    let msgs = s.messages(b.shared).await.expect("messages");
    assert_eq!(msgs.len(), 2);
    assert_eq!(msgs[0].author_id, None);
    assert_eq!(msgs[0].body, b"hi all");
    assert_eq!(s.messages(b.alone).await.expect("alone").len(), 1);
    // Bob keeps the letter she sent him, and his copy of his to her.
    let inbox = s.mail_folder(b.bob, Folder::Inbox, 10).await.expect("inbox");
    assert_eq!(inbox.len(), 1);
    assert_eq!(inbox[0].from, "Ann");
    assert_eq!(
        s.mail_folder(b.bob, Folder::Sent, 10).await.expect("sent").len(),
        1
    );
    assert_eq!(s.last_lines(b.room, 10).await.expect("chat").len(), 1);

    // Her handle is held.
    assert!(s.username_held("ann").await.expect("held"));
    assert!(s.username_held(" ANN ").await.expect("held"));
    assert!(!s.username_held("Bob").await.expect("bob"));
    assert!(s.release_username("Ann").await.expect("release"));
    assert!(!s.username_held("Ann").await.expect("released"));

    assert!(s.remove_user(b.ann, How::Remove).await.is_err(), "gone already");
}

#[tokio::test]
async fn erasing_takes_what_they_wrote() {
    let b = board().await;
    let s = &b.s;
    s.set_real_name(b.ann, Some("Annabel Quillfeather"))
        .await
        .expect("name");
    s.log_activity(&Entry::new(
        Kind::Setting,
        None,
        "kicked Sam: disconnected Ann, sorry Ann",
    ))
    .await
    .expect("activity");
    let r = s.remove_user(b.ann, How::Erase).await.expect("erase");
    assert_eq!((r.posts, r.chat_lines), (2, 1));

    // Her words go; Bob's reply stays, in its place.
    let msgs = s.messages(b.shared).await.expect("messages");
    assert_eq!(msgs.len(), 2);
    assert!(msgs[0].deleted && msgs[0].body.is_empty());
    assert_eq!(msgs[1].body, b"hi Ann");
    // A topic of hers alone goes altogether.
    assert!(s.messages(b.alone).await.expect("alone").is_empty());
    assert!(s.topic(b.alone, b.bob).await.expect("topic").is_none());
    // Letters Bob holds no longer name her.
    let inbox = s.mail_folder(b.bob, Folder::Inbox, 10).await.expect("inbox");
    assert_eq!(inbox[0].from, FORMER_MEMBER);
    let sent = s.mail_folder(b.bob, Folder::Sent, 10).await.expect("sent");
    assert_eq!(sent[0].to, [FORMER_MEMBER]);
    assert!(s.last_lines(b.room, 10).await.expect("chat").is_empty());
    let log = s
        .activity(&thea_store::activity::Filter::default())
        .await
        .expect("log");
    assert!(log.iter().all(|e| !e.text.contains("Ann")), "{log:?}");
    assert!(
        log.iter()
            .any(|e| e.text == "kicked Sam: disconnected a former member, sorry a former member"),
        "{log:?}"
    );
    assert!(s.username_held("Ann").await.expect("held"));
    // Nor is her name left in the database's files, in free pages or the
    // write-ahead log (the guide test's A11).
    s.close().await;
    for end in ["board.db", "board.db-wal"] {
        let bytes = std::fs::read(b._dir.path().join(end)).unwrap_or_default();
        assert!(
            !bytes.windows(9).any(|w| w == b"Quillfeat"),
            "{end} still holds her real name"
        );
    }
}

#[tokio::test]
async fn the_only_admin_stays() {
    let b = board().await;
    let s = &b.s;
    let sam = s.user_by_username("Sam").await.expect("sam").expect("sam").id;
    let e = s.remove_user(sam, How::Remove).await.expect_err("refused");
    assert!(e.to_string().contains("only admin"), "{e}");
    s.add_flag(b.bob, "sysop").await.expect("bob admin");
    s.remove_user(sam, How::Remove).await.expect("now allowed");
}
