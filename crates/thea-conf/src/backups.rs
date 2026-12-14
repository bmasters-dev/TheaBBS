//! The Backups page's work (M6 step 6.5, Q9): backing the board up into one
//! file while it runs, listing the backups in a folder, and restoring one
//! with the board stopped. Nightly backups come with the scheduler (M8).

use crate::board::Board;
use std::path::{Path, PathBuf};
use thea_server::backup::{self, BACKUPS_DIR, Found};
use thea_server::config::Config;
use thea_server::files::size_words;
use thea_server::lock;

/// Where backups go unless the sysop picks another folder.
pub fn default_folder(board: &Board) -> PathBuf {
    board.dir.join(BACKUPS_DIR)
}

/// A folder as typed: relative folders are in the board folder.
pub fn folder(board: &Board, typed: &str) -> PathBuf {
    let typed = typed.trim();
    if typed.is_empty() {
        return default_folder(board);
    }
    let p = PathBuf::from(typed);
    if p.is_absolute() { p } else { board.dir.join(p) }
}

/// Whether thea-server is running the board now.
pub fn running(board: &Board) -> bool {
    lock::running(&board.dir)
}

/// What a background backup needs from the open board.
#[derive(Debug, Clone)]
pub struct Job {
    pub config: Config,
    pub to: PathBuf,
    pub library_files: bool,
}

impl Job {
    pub fn new(board: &Board, to: PathBuf, library_files: bool) -> Result<Job, String> {
        Ok(Job {
            config: board.config()?,
            to,
            library_files,
        })
    }

    /// Makes the backup, on its own connection to the database: run it off
    /// the window's thread. Says what it made.
    pub fn run(self) -> Result<(PathBuf, String), String> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        rt.block_on(async {
            let db = self.config.path(&self.config.paths.database);
            let store = thea_store::Store::open(&db).await.map_err(|e| e.to_string())?;
            let r = backup::back_up(&store, &self.config, Some(&self.to), self.library_files).await;
            store.close().await;
            let made = r?;
            let mut text = format!(
                "Backed up to {} ({}).",
                made.file.display(),
                size_words(made.bytes)
            );
            if !made.manifest.left_out.is_empty() {
                text.push_str(&format!(" Not in it: {}.", made.manifest.left_out.join("; ")));
            }
            Ok((made.file, text))
        })
    }
}

/// One backup in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub file: PathBuf,
    /// The file's name.
    pub name: String,
    /// "Test Board, made 2026-12-14 03:15:22 -05:00 · 1.2 MB, without library files",
    /// or why it cannot be restored.
    pub about: String,
    pub restorable: bool,
}

fn listed(f: Found) -> Listed {
    let name = f
        .file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let size = size_words(f.bytes);
    match f.manifest {
        Ok(m) => Listed {
            about: format!(
                "{}, made {} · {size}, {} library files",
                m.board,
                m.made,
                if m.library_files { "with" } else { "without" }
            ),
            restorable: true,
            file: f.file,
            name,
        },
        Err(e) => Listed {
            about: format!("{size} · cannot be restored: {e}"),
            restorable: false,
            file: f.file,
            name,
        },
    }
}

/// The backups in `dir`, newest first.
pub fn list(dir: &Path) -> Vec<Listed> {
    backup::list(dir).into_iter().map(listed).collect()
}

/// Restores the board in `board_dir` from `file`: the board must be closed
/// here first, and stopped. Says what happened.
pub fn restore(file: &Path, board_dir: &Path) -> Result<String, String> {
    let r = backup::restore(file, board_dir)?;
    Ok(format!(
        "Restored from the backup made {}. The files it replaced are in {}.",
        r.manifest.made,
        r.aside.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_up_list_and_restore() {
        let d = tempfile::tempdir().expect("dir");
        std::fs::write(
            d.path().join("thea-server.toml"),
            thea_server::config::template("Castle BBS"),
        )
        .expect("write");
        let b = Board::open(d.path()).expect("open");
        b.run(b.store.create_user("Ann", "a good password", false))
            .expect("ann");
        assert_eq!(folder(&b, ""), d.path().join(BACKUPS_DIR));
        assert_eq!(folder(&b, "elsewhere"), d.path().join("elsewhere"));
        assert!(!running(&b));

        let job = Job::new(&b, default_folder(&b), false).expect("job");
        let (file, said) = job.run().expect("backup");
        assert!(said.starts_with("Backed up to "), "{said}");
        let found = list(&default_folder(&b));
        assert_eq!(found.len(), 1);
        assert!(found[0].restorable);
        assert!(
            found[0].about.starts_with("Castle BBS, made "),
            "{}",
            found[0].about
        );

        b.run(b.store.create_user("Bob", "another good password", false))
            .expect("bob");
        let dir = b.dir.clone();
        b.close();
        // Another window on the board, as thea-conf is during a restore
        // made with thea-admin.
        let other = Board::open(&dir).expect("other");
        assert!(!other.replaced());
        let said = restore(&file, &dir).expect("restore");
        assert!(said.contains("before-restore-"), "{said}");
        assert!(other.replaced(), "it sees the database was replaced");
        let b = Board::open(&dir).expect("reopen");
        assert!(!b.replaced());
        assert!(b.run(b.store.user_by_handle("Bob")).expect("bob").is_none());
        assert!(b.run(b.store.user_by_handle("Ann")).expect("ann").is_some());
    }
}
