//! Every query in the store, against a real database file.

use thea_store::{SignInError, SignInErrorOr, Store, StoreError};

async fn fresh() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = Store::open(&dir.path().join("board.db")).await.expect("open");
    (dir, store)
}

fn sign_in_error(r: Result<thea_store::User, SignInErrorOr>) -> SignInError {
    match r {
        Err(SignInErrorOr::SignIn(e)) => e,
        other => panic!("expected a sign-in error, got {other:?}"),
    }
}

#[tokio::test]
async fn create_and_sign_in() {
    let (_dir, s) = fresh().await;
    assert_eq!(s.user_count().await.expect("count"), 0);
    let admin = s
        .create_user("Night Owl", "correct horse battery", true)
        .await
        .expect("create");
    assert!(admin.admin);
    assert_eq!(admin.visits, 0);
    let ann = s
        .create_user("Ann", "another good one", false)
        .await
        .expect("create");
    assert!(!ann.admin);
    assert_eq!(s.user_count().await.expect("count"), 2);

    // Case and spacing do not matter for the handle.
    let u = s
        .sign_in("night  OWL", "correct horse battery", "127.0.0.1")
        .await
        .expect("login");
    assert_eq!(u.id, admin.id);
    assert_eq!(u.username, "Night Owl");
    assert_eq!(
        sign_in_error(s.sign_in("Ann", "wrong password", "127.0.0.1").await),
        SignInError::WrongPassword
    );
    assert_eq!(
        sign_in_error(s.sign_in("Bob", "whatever it is", "127.0.0.1").await),
        SignInError::NoSuchUser
    );

    s.record_visit(ann.id).await.expect("call");
    s.record_visit(ann.id).await.expect("call");
    // One good password sign-in so far; a token sign-in counts too.
    assert_eq!(s.visits_since(0).await.expect("calls"), 1);
    s.note_sign_in(ann.id, "10.0.0.1").await.expect("note");
    assert_eq!(s.visits_since(0).await.expect("calls"), 2);
    assert_eq!(s.visits_since(thea_store::now() + 10).await.expect("calls"), 0);
    let a = s.user_by_username("ANN").await.expect("lookup").expect("ann");
    assert_eq!(a.visits, 2);
    assert!(a.last_visit_at.is_some());
}

#[tokio::test]
async fn refusals() {
    let (_dir, s) = fresh().await;
    s.create_user("Ann", "long enough pw", false)
        .await
        .expect("create");
    for (h, p) in [
        ("Ann", "long enough pw"),
        ("ANN", "long enough pw"),
        ("9lives", "long enough pw"),
        ("Bob", "short"),
    ] {
        match s.create_user(h, p, false).await {
            Err(StoreError::Refused(why)) => assert!(!why.is_empty()),
            other => panic!("{h}/{p}: expected a refusal, got {other:?}"),
        }
    }
}

#[tokio::test]
async fn temporary_password_and_tokens() {
    let (_dir, s) = fresh().await;
    let ann = s
        .create_user("Ann", "first password", false)
        .await
        .expect("create");
    let t1 = s.issue_token(ann.id, "laptop", true).await.expect("token");
    let t2 = s.issue_token(ann.id, "phone", false).await.expect("token");
    assert_ne!(t1, t2);

    let (u, trusted) = s.use_token(&t1).await.expect("use").expect("valid");
    assert_eq!(u.id, ann.id);
    assert!(trusted);
    assert!(
        s.use_token(&t1).await.expect("use").is_none(),
        "tokens are single-use"
    );
    assert!(s.use_token("not a token").await.expect("use").is_none());

    // An admin reset makes the user change it, and signs them out everywhere.
    s.set_password(ann.id, "temporary pass", true)
        .await
        .expect("reset");
    assert!(s.use_token(&t2).await.expect("use").is_none());
    let u = s.sign_in("Ann", "temporary pass", "::1").await.expect("login");
    assert!(u.must_change_password);
    assert_eq!(
        sign_in_error(s.sign_in("Ann", "first password", "::1").await),
        SignInError::WrongPassword
    );

    s.set_password(ann.id, "chosen by ann", false)
        .await
        .expect("change");
    let u = s.sign_in("Ann", "chosen by ann", "::1").await.expect("login");
    assert!(!u.must_change_password);
    assert!(matches!(
        s.set_password(999, "whatever long", false).await,
        Err(StoreError::Refused(_))
    ));
    assert_eq!(s.revoke_tokens(ann.id).await.expect("revoke"), 0);
}

#[tokio::test]
async fn settings_and_reopening() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("board.db");
    {
        let s = Store::open(&path).await.expect("open");
        assert_eq!(s.setting("bbs.name").await.expect("get"), None);
        s.set_setting("bbs.name", "\"Old\"").await.expect("set");
        s.set_setting("bbs.name", "\"The Board\"").await.expect("set");
        s.create_user("Ann", "long enough pw", true)
            .await
            .expect("create");
        s.close().await;
    }
    // Opening again runs no migration twice and keeps everything.
    let s = Store::open(&path).await.expect("reopen");
    assert_eq!(
        s.setting("bbs.name").await.expect("get").as_deref(),
        Some("\"The Board\"")
    );
    assert!(
        s.sign_in("ann", "long enough pw", "x")
            .await
            .expect("login")
            .admin
    );
}

#[cfg(unix)]
#[tokio::test]
async fn the_database_is_private() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("board.db");
    let s = Store::open(&path).await.expect("open");
    drop(s);
    let mode = std::fs::metadata(&path).expect("meta").permissions().mode();
    assert_eq!(mode & 0o777, 0o600, "a new database");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).expect("chmod");
    let _s = Store::open(&path).await.expect("reopen");
    let mode = std::fs::metadata(&path).expect("meta").permissions().mode();
    assert_eq!(mode & 0o777, 0o600, "an old, readable database is made private");
}
