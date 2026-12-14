//! The board folder's lock: `thea-server` holds it while it runs, and a
//! restore holds it while it replaces the board's files, so the two never
//! meet. The lock goes with the process: a crash leaves no stale lock.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;

/// The lock file, in the board folder.
pub const LOCK_FILE: &str = "thea-server.lock";

/// Takes the board folder's lock, held until the file is dropped. Refused
/// when something else holds it.
pub fn hold(dir: &Path) -> Result<File, String> {
    let path = dir.join(LOCK_FILE);
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(format!(
            "the board in {} is in use: thea-server is running it, or a restore is under way",
            dir.display()
        )),
        Err(TryLockError::Error(e)) => Err(format!("{}: {e}", path.display())),
    }
}

/// Whether something holds the board folder's lock now (a running board).
pub fn running(dir: &Path) -> bool {
    let path = dir.join(LOCK_FILE);
    let Ok(file) = File::open(&path) else {
        return false;
    };
    match file.try_lock() {
        Ok(()) => false,
        Err(TryLockError::WouldBlock) => true,
        Err(TryLockError::Error(_)) => false,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn one_holder_at_a_time() {
        let dir = std::env::temp_dir().join(format!("thea-lock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!running(&dir));
        let held = hold(&dir).unwrap();
        assert!(running(&dir));
        assert!(hold(&dir).unwrap_err().contains("in use"));
        drop(held);
        // Another test in this process may have forked a child at the
        // moment the lock was held: until it execs, the child's copy of
        // the descriptor keeps the lock, so allow it a moment.
        // The same goes for the descriptor `running` opens to look: so
        // taking it again is tried for a while too.
        let free = (0..200).any(|_| {
            let free = !running(&dir) && hold(&dir).is_ok();
            if !free {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            free
        });
        assert!(free);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
