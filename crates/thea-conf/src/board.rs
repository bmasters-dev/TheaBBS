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
        })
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
        let text = format!("{} (by the sysop, with thea-conf)", text.into());
        let mut e = Entry::new(kind, user, text);
        if let Some(id) = file {
            e = e.about(id);
        }
        // The log is the sysop's record: a failure to write it changes nothing.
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

/// Remembers `dir` as the last board opened.
pub fn remember(dir: &Path) {
    let Some(file) = last_file() else { return };
    if let Some(parent) = file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(file, dir.display().to_string());
}
