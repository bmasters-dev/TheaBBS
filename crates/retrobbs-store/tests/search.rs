//! Search: forum messages and files through FTS5, members by profile.
#![allow(clippy::unwrap_used)]

use retrobbs_rtext::from_markdown;
use retrobbs_store::Store;
use retrobbs_store::files::{FileStatus, NewFile};

async fn fresh() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("board.db")).await.unwrap();
    (dir, store)
}

fn body(md: &str) -> Vec<u8> {
    from_markdown(md).to_cbor()
}

#[tokio::test]
async fn messages_are_found_by_their_words_and_kept_up_to_date() {
    let (dir, s) = fresh().await;
    let sam = s.create_user("Sam", "a good password", false).await.unwrap().id;
    let main = s.create_conference("main", "General").await.unwrap().id;
    let hidden = s.create_conference("staff", "Staff room").await.unwrap().id;
    let (t, first) = s
        .new_topic(
            main,
            sam,
            "Modem troubles",
            &body("My **modem** squeals at 2400 baud."),
            None,
        )
        .await
        .unwrap();
    let reply = s
        .reply(t, Some(first), sam, &body("Try a *different* init string."), None)
        .await
        .unwrap();
    s.new_topic(hidden, sam, "Secret", &body("The modem budget"), None)
        .await
        .unwrap();

    let found = s.search_messages("modem", &[main], 50).await.unwrap();
    // The reply matches by its topic's title, the first message by both.
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].id, first, "the better match first");
    assert_eq!(found[0].conference, "General");
    assert_eq!(found[0].author.as_deref(), Some("Sam"));
    assert!(found[0].snippet.contains("squeals"), "{}", found[0].snippet);
    // Only the conferences given.
    assert_eq!(s.search_messages("budget", &[main], 50).await.unwrap(), []);
    assert_eq!(
        s.search_messages("budget", &[main, hidden], 50)
            .await
            .unwrap()
            .len(),
        1
    );
    // The last word may be the start of one; all words must be there.
    assert_eq!(s.search_messages("squ", &[main], 50).await.unwrap().len(), 1);
    assert_eq!(s.search_messages("squeals init", &[main], 50).await.unwrap(), []);
    // Edits, renames and deletes reach the index.
    s.edit_message(reply, &body("Try a null modem cable."))
        .await
        .unwrap();
    assert_eq!(
        s.search_messages("cable", &[main], 50).await.unwrap()[0].id,
        reply
    );
    assert_eq!(s.search_messages("init", &[main], 50).await.unwrap(), []);
    s.rename_topic(t, "Line noise").await.unwrap();
    let noisy = s.search_messages("noise", &[main], 50).await.unwrap();
    assert_eq!(noisy.len(), 2);
    assert_eq!(noisy[0].topic, "Line noise");
    s.delete_message(reply).await.unwrap();
    assert_eq!(s.search_messages("cable", &[main], 50).await.unwrap(), []);
    // Nothing to search for finds nothing, rather than everything.
    assert_eq!(s.search_messages(" -- ", &[main], 50).await.unwrap(), []);

    // A board from before search: its messages are indexed when it opens.
    s.close().await;
    let raw = sqlx_free_drop_index(dir.path()).await;
    assert!(raw);
    let s = Store::open(&dir.path().join("board.db")).await.unwrap();
    assert_eq!(s.search_messages("squeals", &[main], 50).await.unwrap().len(), 1);
}

/// Empties the message index the way a board from before 5.6 has it.
async fn sqlx_free_drop_index(dir: &std::path::Path) -> bool {
    let s = Store::open(&dir.join("board.db")).await.unwrap();
    let emptied = s.empty_message_index_for_tests().await.is_ok();
    s.close().await;
    emptied
}

#[tokio::test]
async fn files_are_found_only_where_the_caller_may_look() {
    let (_d, s) = fresh().await;
    let pat = s.create_user("Pat", "a good password", false).await.unwrap().id;
    let c = s.create_conference("main", "General").await.unwrap().id;
    let open = s
        .create_library(c, "main", "Main files", "files/main", false)
        .await
        .unwrap()
        .id;
    let shut = s
        .create_library(c, "staff", "Staff files", "files/staff", false)
        .await
        .unwrap()
        .id;
    let file = |library, name, text, status, by| NewFile {
        library,
        name,
        title: "",
        description: b"",
        description_text: text,
        size: 10,
        hash: [name.len() as u8; 32],
        file_date: 1_000,
        uploaded_by: by,
        status,
    };
    let a = s
        .add_file(&file(
            open,
            "term.zip",
            "A terminal for old modems",
            FileStatus::Approved,
            None,
        ))
        .await
        .unwrap();
    s.add_file(&file(
        shut,
        "plans.zip",
        "Modem plans",
        FileStatus::Approved,
        None,
    ))
    .await
    .unwrap();
    let mine = s
        .add_file(&file(
            open,
            "mine.zip",
            "My modem notes",
            FileStatus::Pending,
            Some(pat),
        ))
        .await
        .unwrap();
    s.add_file(&file(
        open,
        "theirs.zip",
        "Their modem notes",
        FileStatus::Pending,
        None,
    ))
    .await
    .unwrap();

    let ids = |v: Vec<retrobbs_store::search::FileFound>| {
        let mut ids: Vec<i64> = v.into_iter().map(|f| f.file.id).collect();
        ids.sort();
        ids
    };
    // Approved files where they may look, and their own waiting upload.
    let found = s.search_files("modem", &[open], &[], pat, 50).await.unwrap();
    assert_eq!(ids(found.clone()), [a.id, mine.id]);
    assert_eq!(
        found.iter().find(|f| f.file.id == a.id).unwrap().library,
        "Main files"
    );
    // Someone who may see waiting files there sees them all.
    assert_eq!(
        s.search_files("modem", &[open], &[open], 0, 50)
            .await
            .unwrap()
            .len(),
        3
    );
    // By name too.
    assert_eq!(
        ids(s.search_files("term", &[open], &[], pat, 50).await.unwrap()),
        [a.id]
    );
    assert_eq!(s.search_files("plans", &[open], &[], pat, 50).await.unwrap(), []);
}

#[tokio::test]
async fn members_are_found_by_handle() {
    let (_d, s) = fresh().await;
    s.create_user("Sam Spade", "a good password", false)
        .await
        .unwrap();
    s.create_user("Samantha", "a good password", false).await.unwrap();
    s.create_user("Pat", "a good password", false).await.unwrap();
    let handles = |v: Vec<retrobbs_store::search::MemberFound>| -> Vec<String> {
        v.into_iter().map(|m| m.handle).collect()
    };
    assert_eq!(
        handles(s.search_members("sam", 50).await.unwrap()),
        ["Sam Spade", "Samantha"]
    );
    assert_eq!(
        handles(s.search_members("spade sam", 50).await.unwrap()),
        ["Sam Spade"]
    );
    assert_eq!(handles(s.search_members("sam", 1).await.unwrap()), ["Sam Spade"]);
    assert!(s.search_members("nobody", 50).await.unwrap().is_empty());
}
