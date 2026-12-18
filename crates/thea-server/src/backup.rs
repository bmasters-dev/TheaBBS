//! Backing up a board to one zip file, and restoring it (M6 step 6.5).
//!
//! A backup holds `backup.json` (what it is), `database.db` (a consistent
//! snapshot of the database, taken while the board runs) and `board/`, the
//! board folder's files: the settings, screens, documents, certificates
//! and mail attachments. Library files are in it only when asked for, and
//! only those inside the board folder.
//!
//! The two-step key (`keys/secret.key`) is never in it: it unseals the
//! two-step secrets in the database, so it is kept apart from backups, and
//! a restore leaves the board's own key where it is.
//!
//! A restore refuses while the board runs, holds the board's lock while it
//! works, and deletes nothing: what it replaces goes to a
//! `before-restore-<when>` folder in the board folder.

use crate::config::Config;
use crate::lock;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use thea_store::Store;

/// The folder backups go to by default, in the board folder.
pub const BACKUPS_DIR: &str = "backups";
/// The settings file a board folder has.
pub const SETTINGS_FILE: &str = "thea-server.toml";
const MANIFEST: &str = "backup.json";
const DATABASE: &str = "database.db";
const BOARD: &str = "board/";
const FORMAT: u32 = 1;
/// The folder libraries are kept in, unless one names another.
const LIBRARIES_DIR: &str = "files";

/// What a restore moves the board's old files to, then a time.
pub const ASIDE_PREFIX: &str = "before-restore-";
const STAGING_PREFIX: &str = ".restoring-";

/// What backups made by hand are called, then a time.
pub const HAND_PREFIX: &str = "theabbs-backup-";
/// What scheduled backups are called, then a time. Only these are ever
/// deleted, when there are more than the schedule keeps.
pub const SCHEDULED_PREFIX: &str = "theabbs-auto-";
/// How many scheduled backups are kept unless the admin says.
pub const KEEP: u32 = 7;
pub const MAX_KEEP: u32 = 365;
const KEEP_SETTING: &str = "backup.keep";
const FILES_SETTING: &str = "backup.library_files";
const FOLDER_SETTING: &str = "backup.folder";

/// What the scheduled backup job does (its timetable is the job's).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Schedule {
    /// The newest this many scheduled backups are kept.
    pub keep: u32,
    pub library_files: bool,
    /// As typed: empty is the board's `backups` folder, and a relative
    /// folder is in the board folder.
    pub folder: String,
}

impl Schedule {
    /// The folder scheduled backups go to.
    pub fn dir(&self, config: &Config) -> PathBuf {
        let typed = self.folder.trim();
        if typed.is_empty() {
            config.path(Path::new(BACKUPS_DIR))
        } else {
            config.path(Path::new(typed))
        }
    }
}

/// "the newest 7", or "only the newest" when one is kept.
pub fn keep_words(keep: u32) -> String {
    if keep == 1 {
        "only the newest".into()
    } else {
        format!("the newest {keep}")
    }
}

/// What the scheduled backup job does, as the admin set it.
pub async fn schedule(store: &Store) -> Result<Schedule, String> {
    let get = |key| async move { store.setting(key).await.map_err(|e| e.to_string()) };
    Ok(Schedule {
        keep: get(KEEP_SETTING)
            .await?
            .and_then(|v| serde_json::from_str::<u32>(&v).ok())
            .map_or(KEEP, |n| n.clamp(1, MAX_KEEP)),
        library_files: get(FILES_SETTING)
            .await?
            .and_then(|v| serde_json::from_str::<bool>(&v).ok())
            .unwrap_or(false),
        folder: get(FOLDER_SETTING)
            .await?
            .and_then(|v| serde_json::from_str::<String>(&v).ok())
            .unwrap_or_default(),
    })
}

/// Keeps the newest `n` scheduled backups (1 to [`MAX_KEEP`]).
pub async fn set_keep(store: &Store, n: u32) -> Result<(), String> {
    if !(1..=MAX_KEEP).contains(&n) {
        return Err(format!("Keep 1 to {MAX_KEEP} scheduled backups."));
    }
    store
        .set_setting(KEEP_SETTING, &n.to_string())
        .await
        .map_err(|e| e.to_string())
}

/// Whether scheduled backups take library files too.
pub async fn set_library_files(store: &Store, on: bool) -> Result<(), String> {
    store
        .set_setting(FILES_SETTING, if on { "true" } else { "false" })
        .await
        .map_err(|e| e.to_string())
}

/// Where scheduled backups go: empty for the board's `backups` folder.
pub async fn set_folder(store: &Store, folder: &str) -> Result<(), String> {
    let json = serde_json::to_string(folder.trim()).map_err(|e| e.to_string())?;
    store
        .set_setting(FOLDER_SETTING, &json)
        .await
        .map_err(|e| e.to_string())
}

/// The scheduled backup job: makes a backup as the schedule says, then
/// deletes the oldest scheduled backups past the number kept. Says what
/// it did.
pub async fn scheduled(store: &Store, config: &Config) -> Result<String, String> {
    let s = schedule(store).await?;
    let dir = s.dir(config);
    let made = make(store, config, Some(&dir), s.library_files, SCHEDULED_PREFIX).await?;
    let name = made
        .file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut said = format!(
        "Made {name} ({}){}.",
        crate::files::size_words(made.bytes),
        if s.library_files {
            " with library files"
        } else {
            ""
        }
    );
    let (gone, problems) = prune(&dir, s.keep);
    match gone {
        0 => {}
        1 => said.push_str(" Deleted 1 older one."),
        n => said.push_str(&format!(" Deleted {n} older ones.")),
    }
    if !problems.is_empty() {
        return Err(format!("{said} Could not delete {}.", problems.join("; ")));
    }
    Ok(said)
}

/// Deletes the scheduled backups in `dir` past the newest `keep`; leaves
/// every other file. Says how many went, and what could not.
fn prune(dir: &Path, keep: u32) -> (u32, Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return (0, Vec::new());
    };
    let mut ours: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension().is_some_and(|x| x == "zip")
                && p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with(SCHEDULED_PREFIX))
        })
        .collect();
    // Newest first: the names start with the time.
    ours.sort_by_key(|p| std::cmp::Reverse(when_of(p)));
    let (mut gone, mut problems) = (0, Vec::new());
    for old in ours.iter().skip(keep as usize) {
        match fs::remove_file(old) {
            Ok(()) => gone += 1,
            Err(e) => problems.push(format!("{}: {e}", old.display())),
        }
    }
    (gone, problems)
}

/// What a backup says about itself.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Manifest {
    pub format: u32,
    /// The board's name when it was backed up.
    pub board: String,
    /// When, in the machine's time ("2026-12-14 03:15:22 -05:00").
    pub made: String,
    /// Whether library files inside the board folder are in it.
    pub library_files: bool,
    /// What was not backed up, in words, one thing a line.
    pub left_out: Vec<String>,
    /// Library folders and the two-step key, inside the board folder, that
    /// were not backed up (relative, `/` between names): a restore leaves
    /// them where they are.
    #[serde(default)]
    pub kept: Vec<String>,
}

/// A backup just made.
#[derive(Debug, Clone)]
pub struct Made {
    pub file: PathBuf,
    pub bytes: u64,
    pub manifest: Manifest,
}

/// A backup file found in a folder.
#[derive(Debug, Clone)]
pub struct Found {
    pub file: PathBuf,
    pub bytes: u64,
    /// What the file says it is, or why it is not a backup.
    pub manifest: Result<Manifest, String>,
}

/// A restore just done.
#[derive(Debug, Clone)]
pub struct Restored {
    pub manifest: Manifest,
    /// Where the board's old files went.
    pub aside: PathBuf,
}

fn stamp(format: &str) -> String {
    stamp_in(&jiff::tz::TimeZone::system(), format)
}

fn stamp_in(tz: &jiff::tz::TimeZone, format: &str) -> String {
    jiff::Timestamp::now()
        .to_zoned_datetime(tz.clone())
        .strftime(format)
        .to_string()
}

/// The board's time zone, as screens and `backup schedule` use it: backup
/// names and times are in it too (the guide test's A23).
async fn board_zone(store: &Store) -> jiff::tz::TimeZone {
    let name = crate::facts::json_string(
        store
            .setting(crate::facts::TIME_ZONE)
            .await
            .ok()
            .flatten()
            .as_deref(),
    );
    crate::facts::time_zone(None, name.as_deref())
}

/// Whether `path` is `dir` or inside it, comparing the folders as written
/// and as the file system resolves them.
fn within(path: &Path, dir: &Path) -> bool {
    if path.starts_with(dir) {
        return true;
    }
    match (path.canonicalize(), dir.canonicalize()) {
        (Ok(p), Ok(d)) => p.starts_with(d),
        _ => false,
    }
}

/// `path` relative to `dir` when inside it.
fn inside(path: &Path, dir: &Path) -> Option<PathBuf> {
    if let Ok(r) = path.strip_prefix(dir) {
        return Some(r.to_path_buf());
    }
    let (p, d) = (path.canonicalize().ok()?, dir.canonicalize().ok()?);
    p.strip_prefix(d).ok().map(Path::to_path_buf)
}

fn private_dir(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // In a shared board folder (D-86) a new folder is already the
        // group's (set-group-ID, umask 007); a mode set here would clear
        // that bit.
        if thea_store::private_mode(dir) == 0o600 {
            let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
        }
    }
    Ok(())
}

fn private_new_file(path: &Path) -> io::Result<File> {
    let mut o = fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(thea_store::private_mode(path));
    }
    o.open(path)
}

/// Backs the board up into a new file in `to` (made if missing; the board's
/// `backups` folder when `None`). The board may be running.
pub async fn back_up(
    store: &Store,
    config: &Config,
    to: Option<&Path>,
    library_files: bool,
) -> Result<Made, String> {
    make(store, config, to, library_files, HAND_PREFIX).await
}

async fn make(
    store: &Store,
    config: &Config,
    to: Option<&Path>,
    library_files: bool,
    prefix: &str,
) -> Result<Made, String> {
    let board_dir = if config.dir.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        config.dir.clone()
    };
    let to = to.map_or_else(|| board_dir.join(BACKUPS_DIR), Path::to_path_buf);
    private_dir(&to).map_err(|e| format!("{}: {e}", to.display()))?;
    let tz = board_zone(store).await;
    let when = stamp_in(&tz, "%Y-%m-%d-%H%M%S");
    let made_at = stamp_in(&tz, "%Y-%m-%d %H:%M:%S %Z");
    // The name is claimed by making its `.part` file, so two backups
    // started in the same second each get their own (the guide test's A9).
    let mut n = 1;
    let (file, part) = loop {
        let file = if n == 1 {
            to.join(format!("{prefix}{when}.zip"))
        } else {
            to.join(format!("{prefix}{when}-{n}.zip"))
        };
        n += 1;
        let part = file.with_extension("zip.part");
        if file.exists() {
            continue;
        }
        match private_new_file(&part) {
            Ok(_) => break (file, part),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && n < 1000 => {}
            Err(e) => return Err(format!("{}: {e}", part.display())),
        }
    };
    let stem = file
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let snapshot = to.join(format!(".snapshot-{stem}.db"));
    let _ = fs::remove_file(&snapshot);
    if let Err(e) = store.snapshot(&snapshot).await {
        let _ = fs::remove_file(&part);
        let _ = fs::remove_file(&snapshot);
        return Err(format!("copying the database: {e}"));
    }
    let libraries = match store.libraries(None).await {
        Ok(l) => l,
        Err(e) => {
            let _ = fs::remove_file(&part);
            let _ = fs::remove_file(&snapshot);
            return Err(e.to_string());
        }
    };
    let library_dirs: Vec<(String, PathBuf)> = libraries
        .iter()
        .map(|l| (l.name.clone(), crate::files::folder(config, l)))
        .collect();
    let database = config.path(&config.paths.database);
    let secret_key = config.path(&config.paths.secret_key);
    let board = config.board.name.clone();
    // Neither kind of backup takes the other's folder.
    let mut skip_dirs = vec![to.clone()];
    if let Ok(s) = schedule(store).await {
        skip_dirs.push(s.dir(config));
    }
    let (made_file, part2, snap2) = (file.clone(), part.clone(), snapshot.clone());
    let made = tokio::task::spawn_blocking(move || {
        let r = write_zip(
            &board_dir,
            &skip_dirs,
            &part2,
            &snap2,
            &database,
            &secret_key,
            &library_dirs,
            library_files,
            board,
            made_at,
        );
        let _ = fs::remove_file(&snap2);
        match r {
            Ok(m) => fs::rename(&part2, &made_file)
                .map(|()| m)
                .map_err(|e| format!("{}: {e}", made_file.display())),
            Err(e) => {
                let _ = fs::remove_file(&part2);
                Err(e)
            }
        }
    })
    .await
    .map_err(|e| e.to_string())?;
    let manifest = made?;
    let bytes = fs::metadata(&file).map(|m| m.len()).unwrap_or(0);
    Ok(Made {
        file,
        bytes,
        manifest,
    })
}

#[allow(clippy::too_many_arguments)]
fn write_zip(
    board_dir: &Path,
    skip_dirs: &[PathBuf],
    part: &Path,
    snapshot: &Path,
    database: &Path,
    secret_key: &Path,
    library_dirs: &[(String, PathBuf)],
    library_files: bool,
    board: String,
    made: String,
) -> Result<Manifest, String> {
    let io = |p: &Path, e: &dyn std::fmt::Display| format!("{}: {e}", p.display());
    // Made, empty, when its name was claimed.
    let out = fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(part)
        .map_err(|e| io(part, &e))?;
    let mut zip = zip::ZipWriter::new(io::BufWriter::new(out));
    let mut left_out = Vec::new();
    let mut kept = Vec::new();

    // What the walk passes over: the database (the snapshot stands in for
    // it), the lock, backups, and what restores left behind.
    let mut skip: Vec<PathBuf> = vec![board_dir.join(lock::LOCK_FILE)];
    skip.extend(skip_dirs.iter().cloned());
    for end in ["", "-wal", "-shm", "-journal"] {
        let mut p = database.as_os_str().to_owned();
        p.push(end);
        skip.push(PathBuf::from(p));
    }
    skip.push(board_dir.join(BACKUPS_DIR));
    skip.push(secret_key.to_path_buf());
    if let Some(rel) = inside(secret_key, board_dir).and_then(|r| r.to_str().map(|s| s.replace('\\', "/"))) {
        kept.push(rel.clone());
        if secret_key.exists() {
            left_out.push(format!(
                "the two-step key, {rel} (keep a copy apart from backups)"
            ));
        }
    }
    for (name, dir) in library_dirs {
        if !within(dir, board_dir) {
            if library_files {
                left_out.push(format!(
                    "library {name}: its folder {} is outside the board folder",
                    dir.display()
                ));
            }
        } else if !library_files {
            if let Some(rel) = inside(dir, board_dir).and_then(|r| r.to_str().map(|s| s.replace('\\', "/"))) {
                kept.push(rel);
            }
            skip.push(dir.clone());
        }
    }
    if !library_files && !library_dirs.is_empty() {
        left_out.push("library files (not asked for)".into());
    }

    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let database_size = fs::metadata(snapshot).map_err(|e| io(snapshot, &e))?.len();
    zip.start_file(
        DATABASE,
        options
            .unix_permissions(0o600)
            .large_file(database_size >= u64::from(u32::MAX)),
    )
    .map_err(|e| e.to_string())?;
    let mut db = File::open(snapshot).map_err(|e| io(snapshot, &e))?;
    io::copy(&mut db, &mut zip).map_err(|e| io(snapshot, &e))?;

    let mut stack = vec![board_dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let mut entries: Vec<_> = fs::read_dir(&dir)
            .map_err(|e| io(&dir, &e))?
            .filter_map(Result::ok)
            .collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let path = entry.path();
            let rel = path.strip_prefix(board_dir).unwrap_or(&path).to_path_buf();
            let top = rel
                .components()
                .next()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .unwrap_or_default();
            if skip.iter().any(|s| path == *s || within(&path, s) && s.is_dir())
                || (dir == board_dir && (top.starts_with(ASIDE_PREFIX) || top.starts_with(STAGING_PREFIX)))
            {
                continue;
            }
            let Some(name) = rel.to_str().map(|s| s.replace('\\', "/")) else {
                left_out.push(format!("{} (its name is not valid text)", rel.display()));
                continue;
            };
            let meta = fs::symlink_metadata(&path).map_err(|e| io(&path, &e))?;
            if meta.file_type().is_symlink() {
                left_out.push(format!("{name} (a link)"));
                continue;
            }
            #[cfg(unix)]
            let mode = std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o777;
            #[cfg(not(unix))]
            let mode = 0o644;
            if meta.is_dir() {
                zip.add_directory(format!("{BOARD}{name}/"), options.unix_permissions(mode))
                    .map_err(|e| e.to_string())?;
                stack.push(path);
            } else if meta.is_file() {
                zip.start_file(
                    format!("{BOARD}{name}"),
                    options
                        .unix_permissions(mode)
                        .large_file(meta.len() >= u64::from(u32::MAX)),
                )
                .map_err(|e| e.to_string())?;
                let mut f = File::open(&path).map_err(|e| io(&path, &e))?;
                io::copy(&mut f, &mut zip).map_err(|e| io(&path, &e))?;
            }
        }
    }
    let manifest = Manifest {
        format: FORMAT,
        board,
        made,
        library_files,
        left_out,
        kept,
    };
    zip.start_file(MANIFEST, options.unix_permissions(0o600))
        .map_err(|e| e.to_string())?;
    let text = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
    zip.write_all(&text).map_err(|e| io(part, &e))?;
    let out = zip.finish().map_err(|e| e.to_string())?;
    out.into_inner()
        .map_err(|e| io(part, &e.error()))?
        .sync_all()
        .map_err(|e| io(part, &e))?;
    Ok(manifest)
}

fn open_archive(file: &Path) -> Result<zip::ZipArchive<io::BufReader<File>>, String> {
    // Said plainly (the guide test's A25).
    let f = File::open(file).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => format!("there is no file {}", file.display()),
        _ => format!("{}: {e}", file.display()),
    })?;
    zip::ZipArchive::new(io::BufReader::new(f)).map_err(|_| {
        format!(
            "{} is not a TheaBBS backup: it is not even a zip file",
            file.display()
        )
    })
}

fn manifest_of(archive: &mut zip::ZipArchive<io::BufReader<File>>) -> Result<Manifest, String> {
    let m: Manifest = {
        let entry = archive
            .by_name(MANIFEST)
            .map_err(|_| "not a TheaBBS backup (it has no backup.json)".to_string())?;
        serde_json::from_reader(io::BufReader::new(entry)).map_err(|e| format!("backup.json: {e}"))?
    };
    if m.format != FORMAT {
        return Err(format!(
            "made by another TheaBBS (backup format {}; this one reads {FORMAT})",
            m.format
        ));
    }
    if archive.by_name(DATABASE).is_err() {
        return Err("the backup has no database".into());
    }
    if archive.by_name(&format!("{BOARD}{SETTINGS_FILE}")).is_err() {
        return Err(format!("the backup has no {SETTINGS_FILE}"));
    }
    Ok(m)
}

/// What a backup file says it is, after checking it is one this TheaBBS can
/// restore.
pub fn check(file: &Path) -> Result<Manifest, String> {
    manifest_of(&mut open_archive(file)?)
}

/// The backups in `dir`, newest first (by name, which starts with the time).
pub fn list(dir: &Path) -> Vec<Found> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<Found> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "zip") && p.is_file())
        .map(|file| Found {
            bytes: fs::metadata(&file).map(|m| m.len()).unwrap_or(0),
            manifest: check(&file),
            file,
        })
        .collect();
    found.sort_by_key(|f| std::cmp::Reverse(when_of(&f.file)));
    found
}

/// The time a backup's name starts with, after its prefix (made by hand
/// or by the schedule), to sort the two kinds together.
fn when_of(file: &Path) -> String {
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    // Without ".zip", so a second one in the same second ("…-2") sorts
    // after the first.
    let stem = name.strip_suffix(".zip").unwrap_or(&name);
    [HAND_PREFIX, SCHEDULED_PREFIX]
        .iter()
        .find_map(|p| stem.strip_prefix(p))
        .unwrap_or(stem)
        .to_string()
}

/// Moves `from` to `to`, making `to`'s folder.
fn shift(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    fs::rename(from, to).map_err(|e| format!("moving {} to {}: {e}", from.display(), to.display()))
}

/// Restores the board in `board_dir` from `file`. Refused while the board
/// runs. The files it replaces are moved to `before-restore-<when>/`.
pub fn restore(file: &Path, board_dir: &Path) -> Result<Restored, String> {
    let _lock = lock::hold(board_dir)?;
    let mut archive = open_archive(file)?;
    let manifest = manifest_of(&mut archive)?;
    // Two restores in one second (an undo right after another) get
    // folders of their own.
    let second = stamp("%Y-%m-%d-%H%M%S");
    let when = (1..)
        .map(|n| {
            if n == 1 {
                second.clone()
            } else {
                format!("{second}-{n}")
            }
        })
        .find(|w| {
            !board_dir.join(format!("{ASIDE_PREFIX}{w}")).exists()
                && !board_dir.join(format!("{STAGING_PREFIX}{w}")).exists()
        })
        .unwrap_or(second);
    let staging = board_dir.join(format!("{STAGING_PREFIX}{when}"));
    let new_db = board_dir.join(format!("{STAGING_PREFIX}{when}.db"));
    let r = unpack(&mut archive, &staging, &new_db).and_then(|()| {
        put_in_place(
            board_dir,
            &staging,
            &new_db,
            &board_dir.join(format!("{ASIDE_PREFIX}{when}")),
            &manifest.kept,
            manifest.library_files,
        )
    });
    let _ = fs::remove_dir_all(&staging);
    let _ = fs::remove_file(&new_db);
    r.map(|aside| Restored { manifest, aside })
}

fn unpack(
    archive: &mut zip::ZipArchive<io::BufReader<File>>,
    staging: &Path,
    new_db: &Path,
) -> Result<(), String> {
    private_dir(staging).map_err(|e| format!("{}: {e}", staging.display()))?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(name) = entry.enclosed_name() else {
            return Err("the backup holds a file named to land outside the board folder".into());
        };
        if entry.is_symlink() {
            continue;
        }
        let target = if name == Path::new(DATABASE) {
            new_db.to_path_buf()
        } else if let Ok(rel) = name.strip_prefix(BOARD.trim_end_matches('/')) {
            if rel.as_os_str().is_empty() || !rel.components().all(|c| matches!(c, Component::Normal(_))) {
                continue;
            }
            staging.join(rel)
        } else {
            continue;
        };
        // No more than the owner's and readers' bits: never set-id, never
        // writable by others.
        let mode = entry.unix_mode().map_or(0o600, |m| m & 0o755);
        let private = thea_store::private_mode(&target);
        if entry.is_dir() {
            fs::create_dir_all(&target).map_err(|e| format!("{}: {e}", target.display()))?;
            if private == 0o600 {
                set_mode(&target, mode | 0o700);
            }
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        let mut out = private_new_file(&target).map_err(|e| format!("{}: {e}", target.display()))?;
        io::copy(&mut entry, &mut out).map_err(|e| format!("{}: {e}", target.display()))?;
        out.sync_all().map_err(|e| format!("{}: {e}", target.display()))?;
        set_mode(&target, if target == new_db { private } else { mode | private });
    }
    if !new_db.exists() {
        return Err("the backup has no database".into());
    }
    // Damage on disk fails the zip's own checks while unpacking; this
    // catches a database that was no database when the backup was made
    // (the guide test's A8), before anything of the board is touched.
    let mut head = [0u8; 16];
    let readable = File::open(new_db)
        .and_then(|mut f| io::Read::read_exact(&mut f, &mut head))
        .is_ok();
    if !readable || &head != b"SQLite format 3\0" {
        return Err("the backup's database is damaged: it is not a database at all. \
            Nothing was changed; try another backup"
            .into());
    }
    Ok(())
}

fn set_mode(path: &Path, mode: u32) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(mode));
    }
    #[cfg(not(unix))]
    let _ = (path, mode);
}

fn put_in_place(
    board_dir: &Path,
    staging: &Path,
    new_db: &Path,
    aside: &Path,
    kept: &[String],
    library_files: bool,
) -> Result<PathBuf, String> {
    let text = fs::read_to_string(staging.join(SETTINGS_FILE))
        .map_err(|e| format!("{SETTINGS_FILE} in the backup: {e}"))?;
    // The restored settings say where the database goes.
    let config =
        Config::parse(&text, board_dir).map_err(|e| format!("{SETTINGS_FILE} in the backup: {e}"))?;
    let database = config.path(&config.paths.database);
    private_dir(aside).map_err(|e| format!("{}: {e}", aside.display()))?;
    let mut tops: Vec<_> = fs::read_dir(staging)
        .map_err(|e| format!("{}: {e}", staging.display()))?
        .filter_map(Result::ok)
        .map(|e| e.file_name())
        .collect();
    tops.sort();
    for name in tops {
        let now = board_dir.join(&name);
        if fs::symlink_metadata(&now).is_ok() {
            shift(&now, &aside.join(&name))?;
        }
        shift(&staging.join(&name), &now)?;
    }
    // Library folders and the key the backup did not hold went aside with
    // the folder around them: back they come.
    for rel in kept {
        let rel = Path::new(rel);
        if !rel.components().all(|c| matches!(c, Component::Normal(_))) {
            continue;
        }
        let (was, back) = (aside.join(rel), board_dir.join(rel));
        if fs::symlink_metadata(&was).is_ok() {
            if fs::symlink_metadata(&back).is_ok() {
                shift(&back, &aside.join(Path::new("from-backup").join(rel)))?;
            }
            shift(&was, &back)?;
        }
    }
    // A backup without library files holds none of the folders in
    // `files/`: one made after it (a library new since) comes back too,
    // rather than going aside with the rest (the security test's S17).
    if !library_files && let Ok(old) = fs::read_dir(aside.join(LIBRARIES_DIR)) {
        for e in old.flatten() {
            let back = board_dir.join(LIBRARIES_DIR).join(e.file_name());
            if fs::symlink_metadata(&back).is_err() {
                shift(&e.path(), &back)?;
            }
        }
    }
    // The database last: whatever stands at its place, and the old
    // database's journal files, go aside too.
    let away = |p: &Path| -> PathBuf {
        match inside(p, board_dir) {
            Some(rel) => aside.join(rel),
            None => aside
                .join("database-elsewhere")
                .join(p.file_name().unwrap_or_default()),
        }
    };
    for end in ["", "-wal", "-shm", "-journal"] {
        let mut p = database.as_os_str().to_owned();
        p.push(end);
        let p = PathBuf::from(p);
        if fs::symlink_metadata(&p).is_ok() {
            shift(&p, &away(&p))?;
        }
    }
    shift(new_db, &database)?;
    Ok(aside.to_path_buf())
}
