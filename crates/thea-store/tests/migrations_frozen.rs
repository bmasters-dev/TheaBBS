//! A migration a board has applied must never change: sqlx keeps each
//! one's checksum and refuses to start on a changed one ("migration 7 was
//! previously applied but has been modified"). Even a comment counts. This
//! test compares every migration with `migration-checksums.txt`; a new
//! migration is added to that file once it is committed, and old lines are
//! never edited (write a new migration instead).

#[test]
fn applied_migrations_never_change() {
    let frozen = include_str!("migration-checksums.txt");
    let mut now = String::new();
    for m in sqlx::migrate!("./migrations").iter() {
        let hex: String = m.checksum.iter().map(|b| format!("{b:02x}")).collect();
        now.push_str(&format!("{:04} {hex}\n", m.version));
    }
    for line in frozen.lines() {
        assert!(
            now.lines().any(|l| l == line),
            "a released migration changed (or is gone): {line}\n\
             Put it back as it was and write a new migration.\nNow:\n{now}"
        );
    }
    for line in now.lines() {
        assert!(
            frozen.lines().any(|l| l == line),
            "a new migration: add this line to tests/migration-checksums.txt: {line}"
        );
    }
}
