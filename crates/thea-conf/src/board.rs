//! An open board: its folder, settings file and database. The app works
//! on the board directly, running or stopped; a running board sees each
//! change within a second, as it does the admin tool's.

use crate::settings::Settings;
use std::future::Future;
use std::path::{Path, PathBuf};
use thea_server::activity::{Entry, Kind};
use thea_server::config::Config;
use thea_store::Store;

/// The settings file's name in a board folder.
pub const SETTINGS: &str = "thea-server.toml";

#[derive(Debug)]
pub struct Board {
    /// The board's folder.
    pub dir: PathBuf,
    pub settings: Settings,
    pub store: Store,
    rt: tokio::runtime::Runtime,
    /// The database file this opened, to notice a restore made elsewhere.
    database: PathBuf,
    identity: Option<(u64, u64)>,
}

/// A file's device and inode: a restore puts a new file in the old one's
/// place.
fn identity(path: &Path) -> Option<(u64, u64)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(path).ok().map(|m| (m.dev(), m.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

impl Board {
    /// Opens the board in `folder` (or the settings file itself).
    pub fn open(folder: &Path) -> Result<Board, String> {
        let file = if folder.is_dir() {
            folder.join(SETTINGS)
        } else {
            folder.to_path_buf()
        };
        if !file.is_file() {
            return Err(format!(
                "{} is not a board folder: it has no {SETTINGS}",
                folder.display()
            ));
        }
        let settings = Settings::load(&file)?;
        let config = settings.config()?;
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| format!("starting: {e}"))?;
        let db = config.path(&config.paths.database);
        let store = rt
            .block_on(Store::open(&db))
            .map_err(|e| format!("{}: {e}", db.display()))?;
        Ok(Board {
            dir: file.parent().map(Path::to_path_buf).unwrap_or_default(),
            settings,
            store,
            rt,
            identity: identity(&db),
            database: db,
        })
    }

    /// Whether the database was replaced since this opened it, by a
    /// restore made elsewhere (`thea-admin restore`, the guide test's A9):
    /// what this has open is then the copy set aside.
    pub fn replaced(&self) -> bool {
        self.identity.is_some() && identity(&self.database) != self.identity
    }

    /// Runs a database call to its end. The database is on this computer,
    /// so a call takes milliseconds and the window waits for it.
    pub fn run<F: Future>(&self, f: F) -> F::Output {
        self.rt.block_on(f)
    }

    /// Writes an activity entry for a change made here.
    pub fn note(&self, kind: Kind, user: Option<i64>, text: impl Into<String>) {
        self.note_about(kind, user, None, text);
    }

    /// The same, about a file.
    pub fn note_about(&self, kind: Kind, user: Option<i64>, file: Option<i64>, text: impl Into<String>) {
        let text = format!("{} (by the admin, with thea-conf)", text.into());
        let mut e = Entry::new(kind, user, text);
        if let Some(id) = file {
            e = e.about(id);
        }
        // The log is the admin's record: a failure to write it changes nothing.
        let _ = self.run(self.store.log_activity(&e));
    }

    /// Closes the database, for a restore to replace it.
    pub fn close(self) {
        self.rt.block_on(self.store.close());
    }

    /// The board's name, from its settings.
    pub fn name(&self) -> String {
        self.settings
            .config()
            .map(|c| c.board.name)
            .unwrap_or_else(|_| self.dir.display().to_string())
    }

    /// The settings as the board reads them.
    pub fn config(&self) -> Result<Config, String> {
        self.settings.config()
    }
}

/// Where the app remembers the last board it opened.
fn last_file() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("theabbs").join("thea-conf-last-board"))
}

/// The last board opened, if it is still there.
pub fn last_board() -> Option<PathBuf> {
    let text = std::fs::read_to_string(last_file()?).ok()?;
    let p = PathBuf::from(text.trim());
    p.join(SETTINGS).is_file().then_some(p)
}

/// Where the `theabbs` package keeps its board (D-86).
pub const SYSTEM_BOARD: &str = "/var/lib/theabbs";

/// The packaged board, if this computer has one.
pub fn system_board() -> Option<PathBuf> {
    let p = PathBuf::from(SYSTEM_BOARD);
    p.join(SETTINGS).is_file().then_some(p)
}

/// What to do when no board opened by itself: the packaged board's
/// folder says which step is missing (D-111).
pub fn no_board_hint() -> String {
    let open = "Or open a board folder, the one holding thea-server.toml, with “Open board…” (Ctrl+O): the Cloud Nine demo's, say.";
    let system = Path::new(SYSTEM_BOARD);
    if !system.is_dir() {
        return format!(
            "{open} To make a new board, run `thea-admin init <folder>` (or TheaBBS.sh in the TheaBBS source folder)."
        )
        .replacen("Or open", "Open", 1);
    }
    match std::fs::read_dir(system) {
        Ok(_) => format!(
            "TheaBBS is installed, but this computer has no board yet. To make one, open a terminal and run:  sudo theabbs-setup\n\n{open}"
        ),
        Err(_) if in_group_file("theabbs") => format!(
            "This computer has a board, and your account was added to its group, theabbs, after you signed in. Sign out and in again, then open TheaBBS Configuration again.\n\n{open}"
        ),
        Err(_) => format!(
            "This computer has a board, but only accounts in the theabbs group may open it. To add yours, run  sudo usermod -aG theabbs $USER  in a terminal, then sign out and in again.\n\n{open}"
        ),
    }
}

/// Whether /etc/group lists this account in `group` (even if this session
/// started before it was added).
fn in_group_file(group: &str) -> bool {
    let Some(me) = std::env::var_os("USER").and_then(|u| u.into_string().ok()) else {
        return false;
    };
    let Ok(text) = std::fs::read_to_string("/etc/group") else {
        return false;
    };
    text.lines().any(|l| {
        let mut f = l.split(':');
        f.next() == Some(group) && f.nth(2).is_some_and(|m| m.split(',').any(|u| u == me))
    })
}

/// Remembers `dir` as the last board opened.
pub fn remember(dir: &Path) {
    let Some(file) = last_file() else { return };
    if let Some(parent) = file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(file, dir.display().to_string());
}
