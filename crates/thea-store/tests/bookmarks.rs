//! Members' bookmarks and the starter set (D-118).

use thea_store::{Store, StoreError};

async fn fresh() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = Store::open(&dir.path().join("board.db")).await.expect("open");
    (dir, store)
}

fn labels(m: &thea_store::bookmarks::Marks, category: Option<i64>) -> Vec<String> {
    m.marks
        .iter()
        .filter(|b| b.category == category)
        .map(|b| b.label.clone())
        .collect()
}

#[tokio::test]
async fn bookmarks_are_kept_in_categories_in_order() {
    let (_d, s) = fresh().await;
    let u = s
        .create_user("Rook", "correct horse battery", false)
        .await
        .expect("store")
        .id;
    let me = Some(u);
    let games = s.add_category(me, "Games").await.expect("store");
    let news = s.add_category(me, " News ").await.expect("store");
    assert!(matches!(
        s.add_category(me, "games").await,
        Err(StoreError::Refused(_))
    ));
    let a = s
        .add_bookmark(me, None, "screen", "main", "Main menu")
        .await
        .expect("store");
    let b = s
        .add_bookmark(me, Some(games), "chat", "lobby", "Lobby")
        .await
        .expect("store");
    let c = s
        .add_bookmark(me, Some(games), "forum", "3", "Games forum")
        .await
        .expect("store");
    assert!(matches!(
        s.add_bookmark(me, Some(news), "screen", "main", "Again").await,
        Err(StoreError::Refused(_))
    ));
    let m = s.bookmarks(me).await.expect("store");
    assert_eq!(
        m.categories.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
        ["Games", "News"]
    );
    assert_eq!(labels(&m, None), ["Main menu"]);
    assert_eq!(labels(&m, Some(games)), ["Lobby", "Games forum"]);

    // Dragged: first in Games, then into News.
    s.move_bookmark(me, c, Some(games), 0).await.expect("store");
    s.move_bookmark(me, a, Some(news), 9).await.expect("store");
    s.rename_bookmark(me, b, "The lobby").await.expect("store");
    s.move_category(me, news, 0).await.expect("store");
    let m = s.bookmarks(me).await.expect("store");
    assert_eq!(m.categories[0].name, "News");
    assert_eq!(labels(&m, Some(games)), ["Games forum", "The lobby"]);
    assert_eq!(labels(&m, Some(news)), ["Main menu"]);
    assert!(labels(&m, None).is_empty());

    // A category removed: its bookmarks go to Unsorted.
    s.remove_category(me, games).await.expect("store");
    s.remove_bookmark(me, a).await.expect("store");
    let m = s.bookmarks(me).await.expect("store");
    assert_eq!(m.categories.len(), 1);
    assert_eq!(labels(&m, None), ["Games forum", "The lobby"]);

    // Someone else's are out of reach.
    let other = s
        .create_user("Knight", "correct horse battery", false)
        .await
        .expect("store")
        .id;
    assert!(s.rename_bookmark(Some(other), b, "Mine").await.is_err());
    assert!(s.move_bookmark(Some(other), b, None, 0).await.is_err());
    s.remove_bookmark(Some(other), b).await.expect("store");
    assert_eq!(s.bookmarks(me).await.expect("store").marks.len(), 2);
    assert!(s.bookmarks(Some(other)).await.expect("store").marks.is_empty());
}

#[tokio::test]
async fn new_members_begin_with_the_starter_set() {
    let (_d, s) = fresh().await;
    let admin = s
        .create_user("Tester", "correct horse battery", true)
        .await
        .expect("store")
        .id;
    let help = s
        .add_category(Some(admin), "Getting started")
        .await
        .expect("store");
    s.add_bookmark(Some(admin), Some(help), "document", "rules", "The rules")
        .await
        .expect("store");
    s.add_bookmark(Some(admin), None, "screen", "main", "Main menu")
        .await
        .expect("store");
    s.copy_bookmarks(Some(admin), None).await.expect("store");
    // The admin's own change later does not touch the starter set.
    s.rename_bookmark(Some(admin), 1, "Rules").await.expect("store");

    let new = s
        .create_user("Rook", "correct horse battery", false)
        .await
        .expect("store")
        .id;
    let m = s.bookmarks(Some(new)).await.expect("store");
    assert_eq!(m.categories.len(), 1);
    assert_eq!(m.categories[0].name, "Getting started");
    assert_eq!(labels(&m, Some(m.categories[0].id)), ["The rules"]);
    assert_eq!(labels(&m, None), ["Main menu"]);
    assert_eq!(s.bookmarks(None).await.expect("store").marks.len(), 2);

    // Members' bookmarks go with them.
    s.remove_user(new, thea_store::removal::How::Remove)
        .await
        .expect("store");
    assert!(s.bookmarks(Some(new)).await.expect("store").marks.is_empty());
}
