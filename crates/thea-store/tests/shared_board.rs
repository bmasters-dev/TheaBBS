//! The database is its owner's alone, except in a shared board folder
//! (set-group-ID, the packaged board, D-86), where its group shares it.

#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use thea_store::Store;

fn mode(p: &std::path::Path) -> u32 {
    std::fs::metadata(p).expect("meta").permissions().mode() & 0o777
}

#[tokio::test]
async fn a_board_of_ones_own_is_private_and_a_shared_one_is_the_groups() {
    let own = tempfile::tempdir().expect("dir");
    let db = own.path().join("board.db");
    drop(Store::open(&db).await.expect("open"));
    assert_eq!(mode(&db), 0o600);

    let shared = tempfile::tempdir().expect("dir");
    std::fs::set_permissions(shared.path(), std::fs::Permissions::from_mode(0o2770)).expect("setgid");
    let db = shared.path().join("board.db");
    drop(Store::open(&db).await.expect("open"));
    assert_eq!(mode(&db), 0o660);
    // Opened again, nothing is taken away from the group.
    drop(Store::open(&db).await.expect("open"));
    assert_eq!(mode(&db), 0o660);
    // A file that is too open is closed down to the group, not further.
    std::fs::set_permissions(&db, std::fs::Permissions::from_mode(0o664)).expect("chmod");
    drop(Store::open(&db).await.expect("open"));
    assert_eq!(mode(&db), 0o660);
}
