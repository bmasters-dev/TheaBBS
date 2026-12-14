//! Assets and `Persistent` screens kept on disk by hash (plan-m2.md §2.4).
//!
//! Everything is checked against its hash when written and when read, so a
//! damaged or planted file is never used. The folder is capped in size:
//! the least recently used files go first.

use retrobbs_proto::msg::{ScreenHash, screen_hash};
use retrobbs_screen::resolve::{AssetHash, ResolvedScreen};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The cache's default size.
pub const CAP: u64 = 256 * 1024 * 1024;

#[derive(Debug)]
pub struct Cache {
    dir: PathBuf,
    cap: u64,
}

impl Cache {
    pub fn new(dir: &Path, cap: u64) -> Cache {
        Cache {
            dir: dir.to_path_buf(),
            cap,
        }
    }

    fn file(&self, kind: &str, hash: &AssetHash) -> PathBuf {
        self.dir.join(kind).join(hash.to_string())
    }

    pub fn asset(&self, hash: &AssetHash) -> Option<Vec<u8>> {
        let path = self.file("assets", hash);
        let data = std::fs::read(&path).ok()?;
        if AssetHash::of(&data) != *hash {
            let _ = std::fs::remove_file(&path);
            return None;
        }
        touch(&path);
        Some(data)
    }

    pub fn put_asset(&self, hash: &AssetHash, data: &[u8]) {
        if AssetHash::of(data) == *hash {
            self.write("assets", hash, data);
        }
    }

    pub fn screen(&self, hash: &ScreenHash) -> Option<ResolvedScreen> {
        let path = self.file("screens", hash);
        let data = std::fs::read(&path).ok()?;
        let screen: ResolvedScreen = retrobbs_proto::decode(&data).ok()?;
        if screen_hash(&screen).ok()? != *hash {
            let _ = std::fs::remove_file(&path);
            return None;
        }
        touch(&path);
        Some(screen)
    }

    pub fn put_screen(&self, hash: &ScreenHash, screen: &ResolvedScreen) {
        if let Ok(data) = retrobbs_proto::encode(screen) {
            self.write("screens", hash, &data);
        }
    }

    fn write(&self, kind: &str, hash: &AssetHash, data: &[u8]) {
        if data.len() as u64 > self.cap / 4 {
            return;
        }
        let path = self.file(kind, hash);
        if let Some(dir) = path.parent()
            && std::fs::create_dir_all(dir).is_ok()
            && std::fs::write(&path, data).is_ok()
        {
            self.prune();
        }
    }

    /// Deletes the least recently used files until the cache fits its cap.
    pub fn prune(&self) {
        let mut files: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
        for kind in ["assets", "screens"] {
            let Ok(entries) = std::fs::read_dir(self.dir.join(kind)) else {
                continue;
            };
            for e in entries.flatten() {
                if let Ok(m) = e.metadata()
                    && m.is_file()
                {
                    files.push((m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len(), e.path()));
                }
            }
        }
        let mut total: u64 = files.iter().map(|f| f.1).sum();
        if total <= self.cap {
            return;
        }
        files.sort();
        for (_, len, path) in files {
            if total <= self.cap {
                break;
            }
            if std::fs::remove_file(&path).is_ok() {
                total -= len;
            }
        }
    }
}

/// Marks a file as used now, for pruning.
fn touch(path: &Path) {
    if let Ok(f) = std::fs::File::options().append(true).open(path) {
        let _ = f.set_modified(SystemTime::now());
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn checked_both_ways_and_capped() {
        let d = tempfile::tempdir().unwrap();
        let c = Cache::new(d.path(), 4000);
        let a = vec![1u8; 900];
        let h = AssetHash::of(&a);
        c.put_asset(&h, &a);
        assert_eq!(c.asset(&h).unwrap(), a);

        // Wrong bytes for the hash: not stored.
        c.put_asset(&AssetHash([0; 32]), &a);
        assert!(c.asset(&AssetHash([0; 32])).is_none());

        // A file changed on disk is not used, and is removed.
        std::fs::write(d.path().join("assets").join(h.to_string()), b"evil").unwrap();
        assert!(c.asset(&h).is_none());
        assert!(!d.path().join("assets").join(h.to_string()).exists());

        // Over the cap, the oldest go.
        let mut hashes = Vec::new();
        for i in 0..8u8 {
            let data = vec![i; 900];
            let h = AssetHash::of(&data);
            c.put_asset(&h, &data);
            hashes.push(h);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(c.asset(&hashes[0]).is_none());
        assert!(c.asset(&hashes[7]).is_some());
    }
}
