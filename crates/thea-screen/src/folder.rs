//! A folder of screen packages: a board's screens, or a designer's work.
//!
//! Shared by `thea-view` and `thea-server`; safe to use from many threads.
//!
//! `<dir>/welcome.screen` (a folder or a zip) is the screen `welcome`;
//! `<dir>/admin/console.screen` is `admin/console`. Board-wide assets for
//! `shared:` links live in `<dir>/shared/`.

use crate::check::Board;
use crate::package::{LoadError, Package};
use crate::resolve::Library;
use crate::types::Screen;
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::SystemTime;

/// Folders deeper than this are not searched for screens.
const MAX_DEPTH: usize = 8;

#[derive(Debug)]
pub struct Folder {
    root: PathBuf,
    /// Loaded packages, so includes and checks don't reload them. Cleared on reload.
    cache: Mutex<BTreeMap<String, Result<Arc<Package>, String>>>,
}

impl Folder {
    pub fn new(root: &Path) -> Folder {
        Folder {
            root: root.to_path_buf(),
            cache: Mutex::new(BTreeMap::new()),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The package path for a screen name, if the name is a safe relative
    /// path. A built-in screen renamed by D-83 is found under its old name
    /// too (`sign_in.screen` for `sign_in`) when there is none of the new.
    fn path(&self, name: &str) -> Option<PathBuf> {
        let rel = Path::new(name);
        let safe = !name.is_empty()
            && !name.contains('\\')
            && rel.components().all(|c| matches!(c, Component::Normal(_)));
        if !safe {
            return None;
        }
        let name = crate::names::modern_screen(name);
        let p = self.root.join(format!("{name}.screen"));
        if !p.exists()
            && let Some(old) = crate::names::old_screen(name)
        {
            let o = self.root.join(format!("{old}.screen"));
            if o.exists() {
                return Some(o);
            }
        }
        Some(p)
    }

    /// Every screen in the folder, sorted by name.
    pub fn screens(&self) -> Vec<String> {
        let mut out = Vec::new();
        walk(&self.root, "", 0, &mut out);
        for n in &mut out {
            *n = crate::names::modern_screen(n).to_string();
        }
        out.sort();
        out.dedup();
        out
    }

    /// Loads a screen, from the cache if it was loaded since the last [`Folder::forget`].
    pub fn load(&self, name: &str) -> Result<Arc<Package>, String> {
        let name = crate::names::modern_screen(name);
        if let Some(hit) = self.cache().get(name) {
            return hit.clone();
        }
        let got = match self.path(name) {
            None => Err(format!("{name:?} is not a valid screen name")),
            Some(p) if !p.exists() => Err(format!("screen {name:?} not found ({})", p.display())),
            Some(p) => Package::load(&p)
                .map(Arc::new)
                .map_err(|e: LoadError| e.to_string()),
        };
        self.cache().insert(name.to_string(), got.clone());
        got
    }

    /// Drops every loaded package, so the next load reads the files again.
    pub fn forget(&self) {
        self.cache().clear();
    }

    /// The cache, even if another thread panicked while holding it (the
    /// map is never left half-changed).
    fn cache(&self) -> MutexGuard<'_, BTreeMap<String, Result<Arc<Package>, String>>> {
        self.cache.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Changes whenever a file under the folder is added, removed, saved
    /// or replaced, even by an older file of the same name and size (a
    /// screen put back from the builder's history).
    pub fn fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut entries = Vec::new();
        stamp(&self.root, 0, &mut entries);
        entries.sort();
        let mut h = std::collections::hash_map::DefaultHasher::new();
        entries.hash(&mut h);
        h.finish()
    }
}

fn walk(dir: &Path, prefix: &str, depth: usize, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || (prefix.is_empty() && name == "shared") {
            continue;
        }
        let Ok(kind) = e.file_type() else { continue };
        if kind.is_symlink() {
            continue;
        }
        if let Some(screen) = name.strip_suffix(".screen") {
            out.push(format!("{prefix}{screen}"));
        } else if kind.is_dir() && depth < MAX_DEPTH {
            walk(&e.path(), &format!("{prefix}{name}/"), depth + 1, out);
        }
    }
}

/// Each entry under `dir`: its path, size, change time and file number
/// (which a file put in place by renaming always changes).
type Stamp = (PathBuf, u64, Option<SystemTime>, u64);

fn stamp(dir: &Path, depth: usize, out: &mut Vec<Stamp>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let Ok(meta) = e.metadata() else { continue };
        #[cfg(unix)]
        let number = std::os::unix::fs::MetadataExt::ino(&meta);
        #[cfg(not(unix))]
        let number = 0;
        out.push((e.path(), meta.len(), meta.modified().ok(), number));
        if meta.is_dir() && depth < MAX_DEPTH + 2 {
            stamp(&e.path(), depth + 1, out);
        }
    }
}

impl Library for Folder {
    fn screen(&self, name: &str) -> Option<Arc<Package>> {
        self.load(name).ok()
    }

    fn shared_asset(&self, path: &str) -> Option<Arc<Vec<u8>>> {
        let rel = Path::new(path);
        if path.contains('\\') || !rel.components().all(|c| matches!(c, Component::Normal(_))) {
            return None;
        }
        std::fs::read(self.root.join("shared").join(rel))
            .ok()
            .map(Arc::new)
    }
}

impl Board for Folder {
    fn screen_exists(&self, name: &str) -> bool {
        self.path(name).is_some_and(|p| p.exists())
    }

    fn load_screen(&self, name: &str) -> Option<Screen> {
        self.load(name).ok().map(|p| p.screen.clone())
    }

    fn shared_asset_exists(&self, path: &str) -> bool {
        self.shared_asset(path).is_some()
    }
}
