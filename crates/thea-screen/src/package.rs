//! Screen packages (docs/screen-format.md §3, D-39).
//!
//! A `.screen` is either a zip file (packed) or a folder (unpacked) holding
//! `screen.ron` and the folders `img/`, `snd/` and `fonts/`. Both forms load
//! into the same [`Package`].

use crate::types::{FORMAT, Screen};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

/// The file inside a package that holds the screen.
pub const SCREEN_FILE: &str = "screen.ron";
/// What the screen builder keeps for itself (grid, locks, snap boxes); the
/// board never reads it (plan-m10.md).
pub const BUILDER_FILE: &str = "builder.ron";
/// Folders a package may contain besides [`SCREEN_FILE`].
pub const ASSET_DIRS: [&str; 3] = ["img", "snd", "fonts"];
/// Largest package, all entries together.
pub const MAX_PACKAGE_BYTES: u64 = 64 * 1024 * 1024;
/// Largest number of entries in a package.
pub const MAX_ENTRIES: usize = 4096;

/// A loaded screen package.
#[derive(Debug, Clone)]
pub struct Package {
    /// The screen, parsed.
    pub screen: Screen,
    /// The text of `screen.ron`, for error messages and hashing.
    pub source: String,
    /// Asset bytes by path inside the package, such as `img/castle.jpg`.
    pub assets: BTreeMap<String, Vec<u8>>,
    /// The screen builder's `builder.ron`, kept as it is.
    pub builder: Option<String>,
}

/// Why a package could not be loaded.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{path} is damaged: it isn't a screen file the board can read ({message})")]
    Zip { path: PathBuf, message: String },
    #[error("{path}: {message}")]
    Package { path: PathBuf, message: String },
    #[error("{path}:{line}:{col}: {message}")]
    Syntax {
        path: PathBuf,
        line: usize,
        col: usize,
        message: String,
    },
}

impl Package {
    /// Loads a package in either form.
    pub fn load(path: &Path) -> Result<Package, LoadError> {
        let meta = fs::symlink_metadata(path).map_err(|e| io(path, e))?;
        let files = if meta.is_dir() {
            read_folder(path)?
        } else if meta.is_file() {
            read_zip(path)?
        } else {
            return Err(bad(path, "not a file or folder (links are not followed)"));
        };
        Package::from_files(path, files)
    }

    /// Parses `screen.ron` text alone, with no assets (tests, tools).
    pub fn from_source(path: &Path, source: &str) -> Result<Package, LoadError> {
        let mut files = BTreeMap::new();
        files.insert(SCREEN_FILE.to_string(), source.as_bytes().to_vec());
        Package::from_files(path, files)
    }

    fn from_files(path: &Path, mut files: BTreeMap<String, Vec<u8>>) -> Result<Package, LoadError> {
        let bytes = files
            .remove(SCREEN_FILE)
            .ok_or_else(|| bad(path, "no screen.ron in the package"))?;
        let source = String::from_utf8(bytes).map_err(|_| bad(path, "screen.ron is not UTF-8"))?;
        let screen = parse(path, &source)?;
        let builder = files
            .remove(BUILDER_FILE)
            .map(|b| String::from_utf8(b).map_err(|_| bad(path, "builder.ron is not UTF-8")))
            .transpose()?;
        Ok(Package {
            screen,
            source,
            assets: files,
            builder,
        })
    }

    /// Writes the package as a single zip file (`screen pack`).
    pub fn write_packed(&self, to: &Path) -> Result<(), LoadError> {
        use zip::write::SimpleFileOptions;
        let file = fs::File::create(to).map_err(|e| io(to, e))?;
        let mut zip = zip::ZipWriter::new(file);
        let deflate = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        let zerr = |e: zip::result::ZipError| zip_err(to, e);
        zip.start_file(SCREEN_FILE, deflate).map_err(zerr)?;
        zip.write_all(self.source.as_bytes()).map_err(|e| io(to, e))?;
        if let Some(b) = &self.builder {
            zip.start_file(BUILDER_FILE, deflate).map_err(zerr)?;
            zip.write_all(b.as_bytes()).map_err(|e| io(to, e))?;
        }
        for (name, data) in &self.assets {
            // Images and sounds are already compressed; fonts are not.
            let opts = if name.starts_with("fonts/") {
                deflate
            } else {
                stored
            };
            zip.start_file(name.as_str(), opts).map_err(zerr)?;
            zip.write_all(data).map_err(|e| io(to, e))?;
        }
        zip.finish().map_err(zerr)?;
        Ok(())
    }

    /// Writes the package as a folder (`screen unpack`). The folder must not exist yet.
    pub fn write_unpacked(&self, to: &Path) -> Result<(), LoadError> {
        fs::create_dir(to).map_err(|e| io(to, e))?;
        fs::write(to.join(SCREEN_FILE), &self.source).map_err(|e| io(to, e))?;
        if let Some(b) = &self.builder {
            fs::write(to.join(BUILDER_FILE), b).map_err(|e| io(to, e))?;
        }
        for (name, data) in &self.assets {
            let target = to.join(name);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| io(parent, e))?;
            }
            fs::write(&target, data).map_err(|e| io(&target, e))?;
        }
        Ok(())
    }
}

/// Packs the screen folder `path` (`main.screen/`) into one file of the
/// same name, in place (`thea-admin screen pack`, D-96). The new file is
/// written beside it first and the folder removed only once it is there,
/// so a failure leaves the folder as it was. Already packed: nothing to do.
pub fn pack_in_place(path: &Path) -> Result<bool, String> {
    if path.is_file() {
        return Ok(false);
    }
    let pkg = Package::load(path).map_err(|e| e.to_string())?;
    let (new, old) = (beside(path, "packing"), beside(path, "unpacked"));
    pkg.write_packed(&new).map_err(|e| {
        let _ = fs::remove_file(&new);
        e.to_string()
    })?;
    swap(path, &new, &old)?;
    fs::remove_dir_all(&old).map_err(|e| format!("{}: {e}", old.display()))?;
    Ok(true)
}

/// Unpacks the screen file `path` into a folder of the same name, in place
/// (`thea-admin screen unpack`), for editing by hand. Already a folder:
/// nothing to do.
pub fn unpack_in_place(path: &Path) -> Result<bool, String> {
    if path.is_dir() {
        return Ok(false);
    }
    let pkg = Package::load(path).map_err(|e| e.to_string())?;
    let (new, old) = (beside(path, "unpacking"), beside(path, "packed"));
    pkg.write_unpacked(&new).map_err(|e| {
        let _ = fs::remove_dir_all(&new);
        e.to_string()
    })?;
    swap(path, &new, &old)?;
    fs::remove_file(&old).map_err(|e| format!("{}: {e}", old.display()))?;
    Ok(true)
}

/// `.main.screen.<what>` beside `main.screen`: a dot name the board's
/// screen folder passes over.
fn beside(path: &Path, what: &str) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    path.with_file_name(format!(".{name}.{what}"))
}

/// Puts `new` in `path`'s place, moving `path` to `old`.
fn swap(path: &Path, new: &Path, old: &Path) -> Result<(), String> {
    fs::rename(path, old).map_err(|e| format!("{}: {e}", path.display()))?;
    if let Err(e) = fs::rename(new, path) {
        let _ = fs::rename(old, path);
        return Err(format!("{}: {e}", path.display()));
    }
    Ok(())
}

/// Parses `screen.ron` text, with positions in errors.
pub fn parse(path: &Path, source: &str) -> Result<Screen, LoadError> {
    let screen: Screen = ron::Options::default()
        .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
        .from_str(source)
        .map_err(|e| LoadError::Syntax {
            path: path.to_path_buf(),
            line: e.span.start.line,
            col: e.span.start.col,
            message: e.code.to_string(),
        })?;
    if screen.format != FORMAT {
        return Err(bad(
            path,
            &format!(
                "format {} is not supported (this version reads format {FORMAT})",
                screen.format
            ),
        ));
    }
    Ok(screen)
}

/// Checks an entry name: a relative path of normal parts, inside an allowed folder.
fn check_entry(path: &Path, name: &str) -> Result<(), LoadError> {
    let p = Path::new(name);
    let normal = p.components().all(|c| matches!(c, Component::Normal(_)));
    if !normal || name.contains('\\') {
        return Err(bad(path, &format!("unsafe path in package: {name:?}")));
    }
    if name == SCREEN_FILE || name == BUILDER_FILE {
        return Ok(());
    }
    let top = name.split('/').next().unwrap_or_default();
    if !ASSET_DIRS.contains(&top) || !name.contains('/') {
        return Err(bad(
            path,
            &format!(
                "{name:?} is not allowed here: a package holds screen.ron, builder.ron, img/, snd/ and fonts/"
            ),
        ));
    }
    Ok(())
}

struct Budget {
    entries: usize,
    bytes: u64,
}

impl Budget {
    fn take(&mut self, path: &Path, name: &str, size: u64) -> Result<(), LoadError> {
        self.entries += 1;
        self.bytes = self.bytes.saturating_add(size);
        if self.entries > MAX_ENTRIES {
            return Err(bad(path, &format!("more than {MAX_ENTRIES} entries")));
        }
        if self.bytes > MAX_PACKAGE_BYTES {
            return Err(bad(
                path,
                &format!("larger than {} MiB (at {name})", MAX_PACKAGE_BYTES / 1024 / 1024),
            ));
        }
        Ok(())
    }
}

fn read_zip(path: &Path) -> Result<BTreeMap<String, Vec<u8>>, LoadError> {
    let file = fs::File::open(path).map_err(|e| io(path, e))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| zip_err(path, e))?;
    let mut files = BTreeMap::new();
    let mut budget = Budget { entries: 0, bytes: 0 };
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| zip_err(path, e))?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().map_err(|e| zip_err(path, e))?.to_string();
        if entry.is_symlink() || entry.enclosed_name().is_none() {
            return Err(bad(path, &format!("unsafe entry in package: {name:?}")));
        }
        check_entry(path, &name)?;
        let size = entry.size();
        budget.take(path, &name, size)?;
        let mut data = Vec::with_capacity(usize::try_from(size).unwrap_or(0).min(1 << 20));
        // Read one byte past the declared size, so a lying header cannot
        // smuggle in more than the budget allows.
        (&mut entry)
            .take(size.saturating_add(1))
            .read_to_end(&mut data)
            .map_err(|e| io(path, e))?;
        if data.len() as u64 != size {
            return Err(bad(path, &format!("{name:?}: size does not match its header")));
        }
        if files.insert(name.clone(), data).is_some() {
            return Err(bad(path, &format!("{name:?} appears twice")));
        }
    }
    Ok(files)
}

fn read_folder(root: &Path) -> Result<BTreeMap<String, Vec<u8>>, LoadError> {
    let mut files = BTreeMap::new();
    let mut budget = Budget { entries: 0, bytes: 0 };
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        let dir = root.join(&rel);
        let mut entries: Vec<_> = fs::read_dir(&dir)
            .map_err(|e| io(&dir, e))?
            .collect::<Result<_, _>>()
            .map_err(|e| io(&dir, e))?;
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let os_name = entry.file_name();
            let Some(part) = os_name.to_str() else {
                return Err(bad(root, "a file name in the package is not UTF-8"));
            };
            // Editor backups and system clutter are not part of the screen.
            if part.starts_with('.') || part.ends_with('~') {
                continue;
            }
            let rel_path = rel.join(part);
            let name = rel_path.to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/");
            let meta = fs::symlink_metadata(entry.path()).map_err(|e| io(&entry.path(), e))?;
            if meta.is_symlink() {
                return Err(bad(
                    root,
                    &format!("{name:?} is a link; packages cannot contain links"),
                ));
            }
            if meta.is_dir() {
                if rel.as_os_str().is_empty() && !ASSET_DIRS.contains(&part) {
                    return Err(bad(
                        root,
                        &format!("folder {name:?} is not allowed: use img/, snd/ or fonts/"),
                    ));
                }
                stack.push(rel_path);
                continue;
            }
            check_entry(root, &name)?;
            budget.take(root, &name, meta.len())?;
            let data = fs::read(entry.path()).map_err(|e| io(&entry.path(), e))?;
            files.insert(name, data);
        }
    }
    Ok(files)
}

fn io(path: &Path, source: std::io::Error) -> LoadError {
    LoadError::Io {
        path: path.to_path_buf(),
        source,
    }
}

fn zip_err(path: &Path, e: zip::result::ZipError) -> LoadError {
    LoadError::Zip {
        path: path.to_path_buf(),
        message: e.to_string(),
    }
}

fn bad(path: &Path, message: &str) -> LoadError {
    LoadError::Package {
        path: path.to_path_buf(),
        message: message.to_string(),
    }
}
