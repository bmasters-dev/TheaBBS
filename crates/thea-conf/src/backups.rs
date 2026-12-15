//! The Backups page's work (M6 step 6.5, Q9): backing the board up into one
//! file while it runs, listing the backups in a folder, and restoring one
//! with the board stopped; and what the scheduled backup job does.

use crate::board::Board;
use std::path::{Path, PathBuf};
use thea_server::activity::Kind;
use thea_server::backup::{self, BACKUPS_DIR, Found};
use thea_server::config::Config;
use thea_server::files::size_words;
use thea_server::lock;
use thea_server::scheduler;

/// Where backups go unless the admin picks another folder.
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

/// What the scheduled backup job does, ready to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scheduled {
    pub keep: u32,
    pub library_files: bool,
    /// As typed: empty for the board's backups folder.
    pub folder: String,
    /// The folder it means.
    pub dir: PathBuf,
    /// "daily at 04:00, next at 2026-12-15 04:00 CST", or "off".
    pub when: String,
    /// "2026-12-14 04:00 CST: Made …", or "not run yet".
    pub last: String,
}

/// What the scheduled backup job does now.
pub fn scheduled(board: &Board) -> Result<Scheduled, String> {
    let config = board.config()?;
    board.run(async {
        let store = &board.store;
        scheduler::ensure(store, thea_store::now()).await;
        let s = backup::schedule(store).await?;
        let job = store.job("backup").await.map_err(|e| e.to_string())?;
        let tz = scheduler::board_time_zone(store).await;
        let when = match &job {
            Some(j) if j.enabled => format!(
                "{}, next at {}",
                j.timetable,
                scheduler::when(scheduler::next_of(j, &tz), &tz)
            ),
            _ => "off".into(),
        };
        let last = match job.as_ref().and_then(|j| j.last_run.map(|t| (t, &j.last_text))) {
            Some((t, text)) => format!("{}: {text}", scheduler::when(t, &tz)),
            None => "not run yet".into(),
        };
        Ok(Scheduled {
            dir: s.dir(&config),
            keep: s.keep,
            library_files: s.library_files,
            folder: s.folder,
            when,
            last,
        })
    })
}

/// Keeps the newest `typed` scheduled backups.
pub fn set_keep(board: &Board, typed: &str) -> Result<String, String> {
    let n: u32 = typed
        .trim()
        .parse()
        .map_err(|_| format!("{typed:?} is not a number of backups."))?;
    board.run(backup::set_keep(&board.store, n))?;
    let keep = backup::keep_words(n);
    board.note(Kind::Setting, None, format!("scheduled backups keep {keep}"));
    Ok(format!("Scheduled backups keep {keep}."))
}

pub fn set_library_files(board: &Board, on: bool) -> Result<String, String> {
    board.run(backup::set_library_files(&board.store, on))?;
    let words = if on { "take" } else { "leave out" };
    board.note(
        Kind::Setting,
        None,
        format!("scheduled backups {words} library files"),
    );
    Ok(format!("Scheduled backups {words} library files."))
}

/// Where scheduled backups go: empty for the board's backups folder.
pub fn set_folder(board: &Board, typed: &str) -> Result<String, String> {
    board.run(backup::set_folder(&board.store, typed))?;
    let dir = scheduled(board)?.dir;
    board.note(
        Kind::Setting,
        None,
        format!("scheduled backups go to {}", dir.display()),
    );
    Ok(format!("Scheduled backups go to {}.", dir.display()))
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

        let s = scheduled(&b).expect("scheduled");
        assert_eq!((s.keep, s.library_files), (7, false));
        assert_eq!(s.dir, default_folder(&b));
        assert!(s.when.starts_with("daily at 04:00, next at "), "{}", s.when);
        assert_eq!(s.last, "not run yet");
        assert!(set_keep(&b, "none").is_err());
        assert!(set_keep(&b, "0").is_err());
        set_keep(&b, "3").expect("keep");
        set_library_files(&b, true).expect("files");
        let said = set_folder(&b, "nightly").expect("folder");
        assert!(said.ends_with("nightly."), "{said}");
        let s = scheduled(&b).expect("scheduled");
        assert_eq!((s.keep, s.library_files, s.folder.as_str()), (3, true, "nightly"));
        assert_eq!(s.dir, d.path().join("nightly"));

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
        assert!(b.run(b.store.user_by_username("Bob")).expect("bob").is_none());
        assert!(b.run(b.store.user_by_username("Ann")).expect("ann").is_some());
    }
}
