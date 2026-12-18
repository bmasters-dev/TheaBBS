//! An add-on's own pictures and sounds (interface 1.1): the files in its
//! package's `img/` and `sound/` folders, read once when it loads and
//! named by their path there, `img/cards/ace.png`, `sound/deal.ogg`.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

/// The largest picture or sound.
pub const MAX_FILE: u64 = 8 << 20;
/// All of them together.
pub const MAX_TOTAL: u64 = 64 << 20;
/// How many there may be.
pub const MAX_COUNT: usize = 2000;
/// The folders read, and what each holds.
const FOLDERS: [&str; 2] = ["img", "sound"];

/// The add-on's pictures and sounds, by path.
#[derive(Debug, Clone, Default)]
pub struct Files {
    by_name: BTreeMap<String, Arc<Vec<u8>>>,
}

impl Files {
    /// Reads `img/` and `sound/` under `dir`; either may be missing. Links
    /// are not followed, and a file that is not what its folder holds is
    /// refused, saying which.
    pub fn load(dir: &Path) -> Result<Files, String> {
        let mut files = Files::default();
        let mut total = 0;
        for folder in FOLDERS {
            let path = dir.join(folder);
            match std::fs::symlink_metadata(&path) {
                Ok(m) if m.is_dir() => files.walk(&path, folder, &mut total)?,
                Ok(_) => return Err(format!("{folder} must be a folder")),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("{folder}: {e}")),
            }
        }
        Ok(files)
    }

    fn walk(&mut self, path: &Path, name: &str, total: &mut u64) -> Result<(), String> {
        let mut entries: Vec<_> = std::fs::read_dir(path)
            .map_err(|e| format!("{name}: {e}"))?
            .collect::<Result<_, _>>()
            .map_err(|e| format!("{name}: {e}"))?;
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let file = e.file_name();
            let Some(file) = file.to_str().filter(|f| good_part(f)) else {
                return Err(format!(
                    "{name}/{}: name files with letters, digits, '-', '_' and '.'",
                    e.file_name().to_string_lossy()
                ));
            };
            let inner = format!("{name}/{file}");
            let meta = std::fs::symlink_metadata(e.path()).map_err(|e| format!("{inner}: {e}"))?;
            if meta.is_dir() {
                self.walk(&e.path(), &inner, total)?;
                continue;
            }
            if !meta.is_file() {
                return Err(format!("{inner}: not a file (links are not followed)"));
            }
            if meta.len() > MAX_FILE {
                return Err(format!("{inner} is larger than {} MB", MAX_FILE >> 20));
            }
            *total += meta.len();
            if *total > MAX_TOTAL {
                return Err(format!(
                    "the pictures and sounds come to more than {} MB",
                    MAX_TOTAL >> 20
                ));
            }
            if self.by_name.len() >= MAX_COUNT {
                return Err(format!("more than {MAX_COUNT} pictures and sounds"));
            }
            let data = std::fs::read(e.path()).map_err(|e| format!("{inner}: {e}"))?;
            if inner.starts_with("img/") && !is_picture(&data) {
                return Err(format!("{inner} is not a PNG, JPEG, GIF or WebP picture"));
            }
            if inner.starts_with("sound/") && !thea_screen::check::is_sound(&data) {
                return Err(format!("{inner} is not an Ogg, WAV, MP3 or FLAC sound"));
            }
            self.by_name.insert(inner, Arc::new(data));
        }
        Ok(())
    }

    /// The file named, as the add-on names it.
    pub fn get(&self, name: &str) -> Option<&Arc<Vec<u8>>> {
        self.by_name.get(name)
    }

    /// Whether `name` is one of its pictures.
    pub fn picture(&self, name: &str) -> bool {
        name.starts_with("img/") && self.by_name.contains_key(name)
    }

    /// Whether `name` is one of its sounds.
    pub fn sound(&self, name: &str) -> bool {
        name.starts_with("sound/") && self.by_name.contains_key(name)
    }

    pub fn len(&self) -> usize {
        self.by_name.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }

    /// For tests and the pretend board: files given by hand.
    pub fn from_map(by_name: BTreeMap<String, Vec<u8>>) -> Files {
        Files {
            by_name: by_name.into_iter().map(|(k, v)| (k, Arc::new(v))).collect(),
        }
    }
}

/// A file or folder name the add-on may use: no dot files, nothing odd.
fn good_part(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name.len() <= 100
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// Whether `bytes` begin as a PNG, JPEG, GIF or WebP picture does.
pub fn is_picture(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(b"\xff\xd8\xff")
        || bytes.starts_with(b"GIF87a")
        || bytes.starts_with(b"GIF89a")
        || (bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP")
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nrest";
    const OGG: &[u8] = b"OggSrest";

    #[test]
    fn reads_pictures_and_sounds() {
        let d = tempfile::tempdir().expect("dir");
        std::fs::create_dir_all(d.path().join("img/cards")).expect("dir");
        std::fs::create_dir(d.path().join("sound")).expect("dir");
        std::fs::write(d.path().join("img/cards/ace.png"), PNG).expect("write");
        std::fs::write(d.path().join("sound/deal.ogg"), OGG).expect("write");
        std::fs::write(d.path().join("other.txt"), "not read").expect("write");
        let f = Files::load(d.path()).expect("loads");
        assert_eq!(f.len(), 2);
        assert!(f.picture("img/cards/ace.png"));
        assert!(!f.sound("img/cards/ace.png"));
        assert!(f.sound("sound/deal.ogg"));
        assert!(!f.picture("other.txt"));
        assert!(
            Files::load(tempfile::tempdir().expect("dir").path())
                .expect("none")
                .is_empty()
        );
    }

    #[test]
    fn refuses_what_is_not_a_picture_or_sound() {
        let d = tempfile::tempdir().expect("dir");
        std::fs::create_dir(d.path().join("img")).expect("dir");
        std::fs::write(d.path().join("img/a.png"), OGG).expect("write");
        assert!(Files::load(d.path()).expect_err("refused").contains("img/a.png"));

        let d = tempfile::tempdir().expect("dir");
        std::fs::create_dir(d.path().join("sound")).expect("dir");
        std::fs::write(d.path().join("sound/a b.ogg"), OGG).expect("write");
        assert!(Files::load(d.path()).expect_err("refused").contains("letters"));

        let d = tempfile::tempdir().expect("dir");
        std::fs::create_dir(d.path().join("img")).expect("dir");
        std::os::unix::fs::symlink("/etc/passwd", d.path().join("img/x.png")).expect("link");
        assert!(Files::load(d.path()).expect_err("refused").contains("links"));
    }
}
