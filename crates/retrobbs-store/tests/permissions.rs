//! Permissions: defaults, scopes and what may be set where.
#![allow(clippy::unwrap_used)]

use retrobbs_store::Store;
use retrobbs_store::permissions::{ADMIN_POWERS, AREA_PERMISSIONS, Scope, implied_by};

async fn fresh() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("board.db")).await.unwrap();
    (dir, store)
}

#[tokio::test]
async fn a_fresh_board_has_the_defaults() {
    let (_d, s) = fresh().await;
    for p in ADMIN_POWERS {
        assert_eq!(s.permission(Scope::System, p).await.unwrap(), "sysop", "{p}");
    }
    for p in AREA_PERMISSIONS {
        let want = if retrobbs_store::permissions::CLOSED_BY_DEFAULT.contains(&p) {
            "false"
        } else {
            "true"
        };
        let lib = Scope::Library { id: 3, conference: 2 };
        assert_eq!(s.permission(lib, p).await.unwrap(), want, "{p}");
    }
    assert!(s.permissions().await.unwrap().is_empty());
}

#[tokio::test]
async fn the_most_specific_scope_wins() {
    let (_d, s) = fresh().await;
    let lib = Scope::Library { id: 3, conference: 2 };
    let other = Scope::Library { id: 4, conference: 2 };
    s.set_permission(Scope::System, "download", "user.calls > 2")
        .await
        .unwrap();
    assert_eq!(s.permission(lib, "download").await.unwrap(), "user.calls > 2");
    s.set_permission(Scope::Conference(2), "download", "members")
        .await
        .unwrap();
    assert_eq!(s.permission(lib, "download").await.unwrap(), "members");
    s.set_permission(lib, "download", "vip").await.unwrap();
    assert_eq!(s.permission(lib, "download").await.unwrap(), "vip");
    assert_eq!(s.permission(other, "download").await.unwrap(), "members");
    assert_eq!(
        s.permission(Scope::Conference(9), "download").await.unwrap(),
        "user.calls > 2"
    );
    // Setting again replaces; clearing falls back to the wider scope.
    s.set_permission(lib, "download", "vip or sysop").await.unwrap();
    assert_eq!(s.permission(lib, "download").await.unwrap(), "vip or sysop");
    assert!(s.clear_permission(lib, "download").await.unwrap());
    assert!(!s.clear_permission(lib, "download").await.unwrap());
    assert_eq!(s.permission(lib, "download").await.unwrap(), "members");
    assert_eq!(s.permissions().await.unwrap().len(), 2);
    // Every change reaches callers who are on.
    assert!(s.accounts_version().await.unwrap() >= 5);
}

#[tokio::test]
async fn what_may_be_set_where() {
    let (_d, s) = fresh().await;
    let lib = Scope::Library { id: 3, conference: 2 };
    assert!(
        s.set_permission(Scope::Conference(2), "admin.users", "true")
            .await
            .is_err()
    );
    assert!(
        s.set_permission(lib, "write", "true").await.is_err(),
        "forums stop at conferences"
    );
    assert!(
        s.set_permission(Scope::Conference(2), "write", "true")
            .await
            .is_ok()
    );
    assert!(s.set_permission(Scope::System, "fly", "true").await.is_err());
    s.set_permission(Scope::System, "admin.forums", "sysop or moderator")
        .await
        .unwrap();
    let powers = s.admin_powers().await.unwrap();
    assert_eq!(powers.len(), ADMIN_POWERS.len());
    assert!(powers.contains(&("admin.forums".into(), "sysop or moderator".into())));
    assert!(powers.contains(&("admin.users".into(), "sysop".into())));
}

#[test]
fn implies_as_in_accounts_md() {
    assert!(implied_by("view").contains(&"download"));
    assert!(implied_by("view_new").contains(&"download_new"));
    assert!(implied_by("upload").contains(&"replace"));
    assert!(implied_by("read").contains(&"add_topic"));
    assert!(implied_by("delete_own").is_empty());
}
