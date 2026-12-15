//! Files the board shares between its programs (D-86, plan-m8.md 8.2).
//!
//! A packaged board in `/var/lib/theabbs` belongs to the `theabbs` group:
//! the service runs as the `theabbs` user and the admin's own account is in
//! the group, so `thea-conf` and `thea-admin` work without `sudo`. For that,
//! every file any of them makes must stay readable and writable by the
//! group, whoever made it: the database's journal files above all.

/// Makes new files and folders readable and writable by their group and
/// closed to everyone else (umask `007`). The board's folders keep the
/// `theabbs` group on what is made in them (their set-group-ID bit), so
/// the server and the admin's tools can each change what the other made.
/// Call it first thing in `main`.
pub fn share_with_group() {
    rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o007));
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn new_files_are_shared_with_the_group_only() {
        super::share_with_group();
        let d = tempfile::tempdir().expect("dir");
        let f = d.path().join("f");
        std::fs::write(&f, "x").expect("write");
        let mode = std::fs::metadata(&f).expect("meta").permissions().mode() & 0o777;
        assert_eq!(mode, 0o660);
    }
}
