//! Forums: conferences, topics, the reply tree and unread counts.
#![allow(clippy::unwrap_used)]

use retrobbs_store::Store;

async fn fresh() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("board.db")).await.unwrap();
    (dir, store)
}

#[tokio::test]
async fn conferences_are_named_titled_and_ordered() {
    let (_d, s) = fresh().await;
    let main = s.create_conference("main", "General").await.unwrap();
    s.create_conference("games", "Games").await.unwrap();
    s.create_conference("help", "Help desk").await.unwrap();
    assert!(
        s.create_conference("MAIN", "Again").await.is_err(),
        "names ignore case"
    );
    assert!(s.create_conference("no spaces", "x").await.is_err());
    assert!(s.create_conference("ok", "").await.is_err());
    assert_eq!(s.conference_by_name("Main").await.unwrap().unwrap().id, main.id);

    s.order_conferences(&["help", "main"]).await.unwrap();
    let names: Vec<String> = s
        .conferences()
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.name)
        .collect();
    assert_eq!(names, ["help", "main", "games"]);
    s.rename_conference("games", "Games and puzzles", Some("Play here"))
        .await
        .unwrap();
    let g = s.conference_by_name("games").await.unwrap().unwrap();
    assert_eq!(
        (g.title.as_str(), g.description.as_str()),
        ("Games and puzzles", "Play here")
    );
    assert!(s.rename_conference("nope", "x", None).await.is_err());
}

#[tokio::test]
async fn posting_replying_and_unread_counts() {
    let (_d, s) = fresh().await;
    let sam = s.create_user("Sam", "a good password", true).await.unwrap().id;
    let pat = s.create_user("Pat", "a good password", false).await.unwrap().id;
    let c = s.create_conference("main", "General").await.unwrap().id;

    let (t, first) = s
        .new_topic(c, sam, "  Hello  ", b"body", Some(pat))
        .await
        .unwrap();
    let topic = s.topic(t, sam).await.unwrap().unwrap();
    assert_eq!(topic.title, "Hello");
    assert_eq!(
        (topic.messages, topic.unread),
        (1, 0),
        "your own message is not unread"
    );
    assert_eq!(s.topic(t, pat).await.unwrap().unwrap().unread, 1);
    assert_eq!(s.unread(pat, &[c]).await.unwrap(), 1);
    assert_eq!(s.first_unread_topic(pat, c).await.unwrap(), Some(t));

    let reply = s.reply(t, Some(first), pat, b"hi back", None).await.unwrap();
    let msgs = s.messages(t).await.unwrap();
    assert_eq!(msgs.len(), 2);
    assert_eq!(msgs[0].to.as_deref(), Some("Pat"));
    assert_eq!(msgs[1].parent_id, Some(first));
    assert_eq!(msgs[1].author.as_deref(), Some("Pat"));
    assert_eq!(
        s.topic(t, sam).await.unwrap().unwrap().last_by.as_deref(),
        Some("Pat")
    );

    // Reading: never backwards.
    s.mark_read(pat, t, reply).await.unwrap();
    s.mark_read(pat, t, first).await.unwrap();
    assert_eq!(s.last_read(pat, t).await.unwrap(), reply);
    assert_eq!(s.unread(pat, &[c]).await.unwrap(), 0);
    assert_eq!(s.first_unread_topic(pat, c).await.unwrap(), None);
    assert_eq!(s.unread(sam, &[c]).await.unwrap(), 1);
    s.mark_conference_read(sam, c).await.unwrap();
    assert_eq!(s.unread(sam, &[c]).await.unwrap(), 0);

    // A reply's parent must be in the same topic.
    let (t2, other) = s.new_topic(c, sam, "Second", b"x", None).await.unwrap();
    assert!(s.reply(t, Some(other), pat, b"y", None).await.is_err());

    // Sticky first, then the latest.
    let order: Vec<i64> = s.topics(c, sam).await.unwrap().iter().map(|t| t.id).collect();
    assert_eq!(order, [t2, t]);
    s.set_topic_marks(t, Some(true), Some(true)).await.unwrap();
    let topics = s.topics(c, sam).await.unwrap();
    assert_eq!(topics[0].id, t);
    assert!(topics[0].sticky && topics[0].locked);
    assert_eq!(s.message_count().await.unwrap(), 3);
}

#[tokio::test]
async fn editing_deleting_and_moving() {
    let (_d, s) = fresh().await;
    let sam = s.create_user("Sam", "a good password", true).await.unwrap().id;
    let c = s.create_conference("main", "General").await.unwrap().id;
    let d = s.create_conference("old", "Old things").await.unwrap().id;
    let (t, first) = s.new_topic(c, sam, "Topic", b"one", None).await.unwrap();
    let second = s.reply(t, Some(first), sam, b"two", None).await.unwrap();

    s.edit_message(second, b"two, better").await.unwrap();
    let m = s.message(second).await.unwrap().unwrap();
    assert_eq!(m.body, b"two, better");
    assert!(m.edited_at.is_some());

    // A deleted message keeps its place; its words go.
    assert!(!s.delete_message(first).await.unwrap());
    let m = s.message(first).await.unwrap().unwrap();
    assert!(m.deleted && m.body.is_empty());
    assert_eq!(s.message(second).await.unwrap().unwrap().parent_id, Some(first));
    assert_eq!(s.message_count().await.unwrap(), 1);

    s.rename_topic(t, "Renamed").await.unwrap();
    s.move_topic(t, d).await.unwrap();
    assert!(s.topics(c, sam).await.unwrap().is_empty());
    assert_eq!(s.topics(d, sam).await.unwrap()[0].title, "Renamed");

    // The last message gone takes the topic with it.
    assert!(s.delete_message(second).await.unwrap());
    assert!(s.topic(t, sam).await.unwrap().is_none());
}
