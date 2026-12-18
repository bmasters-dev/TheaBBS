//! File libraries on disk (M5 step 5.1): where a library's folder is, and
//! the scan that brings the records in line with it.

use crate::config::Config;
use crate::facts::{Table, condition};
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use thea_proto::files::{FileAsk, FileInfo, FileNews, FileRights, LibraryInfo, MAX_NEW_FILES, MediaKind};
use thea_screen::AssetHash;
use thea_store::files::{FileRow, FileStatus, Library, Media, NewFile, file_name_problem};
use thea_store::permissions::Scope;
use thea_store::{Store, StoreError};
use tracing::warn;

/// The flag of members whose uploads skip moderation (D-62).
pub const TRUSTED: &str = "trusted_uploader";
/// Setting (#76), JSON `true`/`false`: uploads keep the camera's notes
/// (where and when a photo was taken). Off, or unset, members' terminals
/// leave them out unless the member says otherwise.
pub const KEEP_CAMERA_NOTES: &str = "files.keep_camera_notes";

pub async fn keep_camera_notes(store: &Store) -> bool {
    store.setting(KEEP_CAMERA_NOTES).await.ok().flatten().as_deref() == Some("true")
}

pub async fn set_keep_camera_notes(store: &Store, keep: bool) -> Result<(), StoreError> {
    store
        .set_setting(KEEP_CAMERA_NOTES, if keep { "true" } else { "false" })
        .await?;
    // Open Files windows learn it with their libraries.
    store.bump_accounts_version().await
}

/// What the board says about the setting, everywhere.
pub fn camera_notes_line(keep: bool) -> &'static str {
    if keep {
        "Uploads keep the camera's notes, such as where a photo was taken; members are warned before sending one."
    } else {
        "Members' terminals leave the camera's notes (such as where a photo was taken) out of uploads, unless a member keeps them."
    }
}

/// The folder a library's path names: as given when absolute, else under
/// the board folder (the starter ones are `files/<name>`).
pub fn folder(config: &Config, library: &Library) -> PathBuf {
    config.path(Path::new(&library.path))
}

/// A folder's path for comparing: the real path where it exists, else
/// the path with `.` and `..` worked out.
fn plain(p: &Path) -> PathBuf {
    if let Ok(real) = std::fs::canonicalize(p) {
        return real;
    }
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// Checks `path` as the new folder of the library `id`, among the board's
/// `libraries`, and makes it if it is not there (the guide test's A19).
/// Two libraries on one folder, or one inside the other, would each
/// delete the other's files, so that is refused.
pub fn new_folder(config: &Config, libraries: &[Library], id: i64, path: &str) -> Result<PathBuf, String> {
    let path = path.trim();
    if path.is_empty() {
        return Err("a library needs a folder".into());
    }
    let wanted = plain(&config.path(Path::new(path)));
    for l in libraries.iter().filter(|l| l.id != id) {
        let theirs = plain(&folder(config, l));
        if wanted.starts_with(&theirs) || theirs.starts_with(&wanted) {
            return Err(format!(
                "{} already keeps its files in {}: two libraries on one folder would delete each other's files",
                l.name,
                theirs.display()
            ));
        }
    }
    std::fs::create_dir_all(&wanted).map_err(|e| format!("{}: {e}", wanted.display()))?;
    Ok(wanted)
}

/// What to ask before a library's folder goes outside the board folder
/// (the guide test's A22): `None` inside it.
pub fn outside_question(config: &Config, path: &str) -> Option<String> {
    let wanted = plain(&config.path(Path::new(path.trim())));
    let board = plain(&config.dir);
    (!wanted.starts_with(&board)).then(|| {
        format!(
            "The folder {} is outside the board folder {}: members may download whatever is put in it, a backup never takes its files, and a scan reads all of it.",
            wanted.display(),
            board.display()
        )
    })
}

/// The folder a new library gets when the admin names none.
pub fn default_path(name: &str) -> String {
    format!("files/{}", name.to_lowercase())
}

/// What a scan did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Scanned {
    /// New files recorded.
    pub added: Vec<String>,
    /// Recorded files whose bytes changed.
    pub changed: Vec<String>,
    /// Recorded files no longer in the folder.
    pub missing: Vec<String>,
    /// Files marked missing before that are back.
    pub back: Vec<String>,
    /// What was not taken, and why.
    pub skipped: Vec<(String, String)>,
}

/// Hashes a file with BLAKE3, a piece at a time.
pub fn hash_file(path: &Path) -> std::io::Result<[u8; 32]> {
    let mut hasher = blake3::Hasher::new();
    let mut f = std::fs::File::open(path)?;
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(*hasher.finalize().as_bytes())
}

/// Brings a library's records in line with its folder: new files are
/// added as approved (the admin put them there), changed ones rehashed,
/// gone ones marked missing. Only the folder itself is read, not folders
/// inside it, and links are not followed.
/// Whether [`describe`] has anything to do for a file of this name.
pub fn describable(name: &str) -> bool {
    crate::media::kind(name).is_some() || crate::listing::kind(name).is_some()
}

/// Notes what a file is and makes its thumbnail (D-54), or lists what an
/// archive holds (plan-m5.md 5.5).
pub async fn describe(
    store: &Store,
    config: &Config,
    id: i64,
    path: &Path,
    name: &str,
) -> Result<(), thea_store::StoreError> {
    if crate::media::kind(name).is_some() {
        let d = crate::media::describe(config, path, name).await;
        store
            .set_file_media(id, d.media, d.thumbnail.as_ref().map(|h| &h[..]), d.duration)
            .await?;
    }
    if let Some(kind) = crate::listing::kind(name) {
        let p = path.to_path_buf();
        let listed = tokio::task::spawn_blocking(move || crate::listing::list(&p, kind))
            .await
            .unwrap_or_else(|e| Err(e.to_string()));
        // A list that cannot be read is kept too, saying why, so a scan
        // does not try it again and the member is told.
        let listing = listed.unwrap_or_else(|why| thea_proto::files::Listing {
            problem: Some(format!("The list of what it holds could not be read: {why}.")),
            ..Default::default()
        });
        match thea_proto::msg::encode(&listing) {
            Ok(cbor) => store.set_file_listing(id, Some(&cbor)).await?,
            Err(e) => warn!("listing {name}: {e}"),
        }
    }
    Ok(())
}

pub async fn scan(store: &Store, config: &Config, library: &Library) -> Result<Scanned, ScanError> {
    let dir = folder(config, library);
    let entries = std::fs::read_dir(&dir).map_err(|e| ScanError::Folder(dir.clone(), e))?;
    let mut out = Scanned::default();
    let mut seen = HashSet::new();
    for entry in entries {
        let entry = entry.map_err(|e| ScanError::Folder(dir.clone(), e))?;
        let name = match entry.file_name().into_string() {
            Ok(n) => n,
            Err(raw) => {
                out.skipped.push((
                    raw.to_string_lossy().into_owned(),
                    "a name that is not UTF-8".into(),
                ));
                continue;
            }
        };
        // Hidden: the board's own (.media, .incoming) and the system's.
        if name.starts_with('.') {
            continue;
        }
        let kind = match entry.file_type() {
            Ok(k) => k,
            Err(e) => {
                out.skipped.push((name, e.to_string()));
                continue;
            }
        };
        if kind.is_dir() {
            out.skipped.push((
                name,
                "a folder (only files directly in the library are taken)".into(),
            ));
            continue;
        }
        if !kind.is_file() {
            out.skipped.push((name, "a link or special file".into()));
            continue;
        }
        if let Some(why) = file_name_problem(&name) {
            out.skipped.push((name, why.into()));
            continue;
        }
        let path = entry.path();
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(e) => {
                out.skipped.push((name, e.to_string()));
                continue;
            }
        };
        let size = i64::try_from(meta.len()).unwrap_or(i64::MAX);
        let date = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
        seen.insert(name.clone());
        let known = store.file_by_name(library.id, &name).await?;
        if let Some(f) = &known
            && f.size == size
            && f.file_date == date
        {
            // Recorded before galleries, or before a thumbnail could be made.
            let undescribed = (f.media.is_none() && crate::media::kind(&name).is_some())
                || (f.listing.is_none() && crate::listing::kind(&name).is_some());
            if undescribed {
                describe(store, config, f.id, &path, &name).await?;
            }
            if f.missing {
                store.set_file_missing(f.id, false).await?;
                out.back.push(name);
            }
            continue;
        }
        let hash = {
            let p = path.clone();
            match tokio::task::spawn_blocking(move || hash_file(&p)).await {
                Ok(Ok(h)) => h,
                Ok(Err(e)) => {
                    out.skipped.push((name, e.to_string()));
                    continue;
                }
                Err(e) => {
                    out.skipped.push((name, e.to_string()));
                    continue;
                }
            }
        };
        match known {
            Some(f) => {
                store.set_file_bytes(f.id, size, &hash, date).await?;
                describe(store, config, f.id, &path, &name).await?;
                out.changed.push(name);
            }
            None => {
                let f = store
                    .add_file(&NewFile {
                        library: library.id,
                        name: &name,
                        title: "",
                        description: b"",
                        description_text: "",
                        size,
                        hash,
                        file_date: date,
                        uploaded_by: None,
                        status: FileStatus::Approved,
                    })
                    .await?;
                describe(store, config, f.id, &path, &name).await?;
                out.added.push(name);
            }
        }
    }
    for f in store.files(library.id, true, None).await? {
        if !f.missing && !seen.contains(&f.name) {
            store.set_file_missing(f.id, true).await?;
            out.missing.push(f.name);
        }
    }
    for list in [&mut out.added, &mut out.changed, &mut out.missing, &mut out.back] {
        list.sort();
    }
    out.skipped.sort();
    Ok(out)
}

#[derive(Debug)]
pub enum ScanError {
    Folder(PathBuf, std::io::Error),
    Store(StoreError),
}

impl From<StoreError> for ScanError {
    fn from(e: StoreError) -> ScanError {
        ScanError::Store(e)
    }
}

impl std::fmt::Display for ScanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ScanError::Folder(p, e) => write!(f, "the folder {}: {e}", p.display()),
            ScanError::Store(e) => write!(f, "database: {e}"),
        }
    }
}

impl std::error::Error for ScanError {}

/// Who is asking.
#[derive(Debug, Clone, Copy)]
pub struct Who<'a> {
    pub user: i64,
    pub guest: bool,
    /// Their facts, for permission expressions.
    pub table: &'a Table,
}

/// What the member may do in a library (accounts.md §4.1, D-53).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct May {
    pub view: bool,
    pub download: bool,
    /// See files waiting for approval (their own they always see).
    pub view_new: bool,
    pub download_new: bool,
    pub upload: bool,
    pub replace: bool,
    /// `admin.files`.
    pub manage: bool,
    /// Has an account: may view pictures and stream (D-57).
    pub member: bool,
}

impl May {
    /// The library shows in lists at all.
    pub fn visible(self) -> bool {
        self.view || self.upload
    }

    pub fn rights(self) -> FileRights {
        FileRights {
            download: self.download,
            upload: self.upload,
            manage: self.manage,
            view: self.member,
        }
    }
}

/// Whether the member meets a permission the admin set for the library
/// (or its forum, or the board); `None` if nobody set it.
async fn set(store: &Store, who: &Who<'_>, library: &Library, p: &str) -> Option<bool> {
    let scope = Scope::Library {
        id: library.id,
        forum: library.forum_id,
    };
    match store.permission_set(scope, p).await {
        Ok(e) => e.map(|e| condition(who.table, &e)),
        Err(e) => {
            warn!("permission {p}: {e}");
            Some(false)
        }
    }
}

/// What the member may do in a library. A permission the admin set gives
/// the ones it implies (`download` gives `view`); an unset `download`
/// follows `view`, so closing `view` closes the library (as D-44 does for
/// forums). Unset `view` and `upload` follow a `read` that the library's
/// forum sets, so a staff-only forum keeps its libraries to
/// itself too (the guide test's A4). `view_new`, `download_new` and `replace` are closed until set
/// (D-16, D-53). Downloads and uploads need an account (D-57); uploads
/// also a writable library.
pub async fn may(store: &Store, who: &Who<'_>, library: &Library) -> May {
    let member = !who.guest;
    if member && condition(who.table, "user.may.admin.files") {
        return May {
            view: true,
            download: true,
            view_new: true,
            download_new: true,
            upload: true,
            replace: true,
            manage: true,
            member: true,
        };
    }
    let forum = match store
        .permission_here(Scope::Forum(library.forum_id), "read")
        .await
    {
        Ok(e) => e.map(|e| condition(who.table, &e)),
        Err(e) => {
            warn!("permission read: {e}");
            Some(false)
        }
    };
    let view = set(store, who, library, "view").await.or(forum);
    let download = set(store, who, library, "download").await;
    let view_new = set(store, who, library, "view_new").await == Some(true);
    let download_new = set(store, who, library, "download_new").await == Some(true);
    let upload = set(store, who, library, "upload").await.or(forum);
    let replace = set(store, who, library, "replace").await == Some(true);
    let view_new = view_new || download_new;
    let view = view.unwrap_or(true) || download == Some(true) || view_new;
    // Guests see file lists and nothing more (D-57).
    let download = member && (download.unwrap_or(view) || download_new);
    let upload = member && library.writable && (upload.unwrap_or(true) || replace);
    May {
        view,
        download,
        view_new,
        download_new: member && download_new,
        upload,
        replace: member && replace,
        manage: false,
        member,
    }
}

/// Whether the member sees `file` (of `library`) in the Files window.
pub async fn sees(store: &Store, who: &Who<'_>, library: &Library, file: &FileRow) -> bool {
    if !who.guest && file.uploaded_by == Some(who.user) {
        return true;
    }
    let may = may(store, who, library).await;
    may.view && (file.status == FileStatus::Approved || may.view_new)
}

/// Approved files the member may see, in every library (`bbs.files`): a
/// hidden library's are not counted.
pub async fn file_count(store: &Store, table: &Table, user: i64, guest: bool) -> i64 {
    let who = Who { user, guest, table };
    let mut n = 0;
    for l in store.libraries(None).await.unwrap_or_default() {
        if may(store, &who, &l).await.view {
            n += store.library_file_count(l.id).await.unwrap_or(0);
        }
    }
    n
}

/// New approved files since the member's last look, in every library they
/// may see (`user.new.files`).
pub async fn new_files(store: &Store, table: &Table, user: i64, guest: bool) -> i64 {
    // Guests share one account and are shown no files as new (#75).
    if guest {
        return 0;
    }
    let who = Who { user, guest, table };
    let mut n = 0;
    for l in store.libraries(None).await.unwrap_or_default() {
        if may(store, &who, &l).await.view {
            n += store.new_files(user, l.id).await.unwrap_or(0);
        }
    }
    n
}

fn file_info(f: &FileRow, l: (&str, i64), seen_until: i64, who: Option<&Who<'_>>) -> FileInfo {
    let (library_title, library_price) = l;
    let guest = who.is_some_and(|w| w.guest);
    // The uploader never pays for their own file.
    let theirs = who.is_some_and(|w| !w.guest && f.uploaded_by == Some(w.user));
    FileInfo {
        // Its own price, else its library's (D-73): shown before Download.
        price: if theirs {
            0
        } else if f.price > 0 {
            f.price
        } else {
            library_price
        },
        id: f.id,
        library: f.library_id,
        library_title: library_title.to_string(),
        name: f.name.clone(),
        title: f.title.clone(),
        size: u64::try_from(f.size).unwrap_or(0),
        hash: f.hash.clone(),
        file_date: f.file_date,
        uploaded_at: f.uploaded_at,
        uploader: f.uploader.clone(),
        downloads: u32::try_from(f.download_count).unwrap_or(u32::MAX),
        pending: f.status == FileStatus::Pending,
        missing: f.missing,
        new: f.status == FileStatus::Approved && f.uploaded_at > seen_until,
        media: f.media.map(|m| match m {
            Media::Picture => MediaKind::Picture,
            Media::Video => MediaKind::Video,
            Media::Music => MediaKind::Music,
        }),
        // Guests see lists only (D-57).
        thumbnail: if guest {
            None
        } else {
            f.thumbnail
                .as_deref()
                .and_then(|h| <[u8; 32]>::try_from(h).ok())
                .map(AssetHash)
        },
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "seconds, rounded, for people"
        )]
        seconds: f
            .duration
            .map(|d| d.round().clamp(0.0, f64::from(u32::MAX)) as u32),
        summary: summary(f),
        rating: thea_proto::files::tenths(f.rating),
        ratings: u32::try_from(f.ratings).unwrap_or(u32::MAX),
        // The session fills in the member's own stars.
        mine: 0,
        rateable: rateable(f, who),
    }
}

/// May this member rate this file (D-105)? A picture, video or song that
/// is approved, not their own upload, and never for guests.
fn rateable(f: &FileRow, who: Option<&Who<'_>>) -> bool {
    who.is_some_and(|w| !w.guest && f.uploaded_by != Some(w.user))
        && f.media.is_some()
        && f.status == FileStatus::Approved
}

/// Rates a file (D-105): 1 to 5 stars, or 0 to take the rating back.
async fn rate(store: &Store, who: &Who<'_>, file: i64, stars: u8) -> FileNews {
    let Ok(Some(f)) = store.file(file).await else {
        return FileNews::Refused(NO_FILE.into());
    };
    let Ok(Some(l)) = store.library(f.library_id).await else {
        return FileNews::Refused(NO_FILE.into());
    };
    if !may(store, who, &l).await.view {
        return FileNews::Refused(NO_FILE.into());
    }
    if who.guest {
        return FileNews::Refused("Guests see ratings but don't rate. Join the board to rate files.".into());
    }
    if f.uploaded_by == Some(who.user) {
        return FileNews::Refused("You can't rate your own upload.".into());
    }
    if !rateable(&f, Some(who)) {
        return FileNews::Refused("Only pictures, videos and music are rated.".into());
    }
    let stars = (stars > 0).then_some(stars);
    if let Err(e) = store.rate_file(f.id, who.user, stars).await {
        return FileNews::Refused(e.to_string());
    }
    let now = store.file(file).await.ok().flatten().unwrap_or(f);
    FileNews::Rated {
        file,
        rating: thea_proto::files::tenths(now.rating),
        ratings: u32::try_from(now.ratings).unwrap_or(u32::MAX),
        mine: stars.unwrap_or(0),
    }
}

/// The most characters of a list's one-line summary.
const SUMMARY_CHARS: usize = 120;

/// The title, or else the description's first line, for lists (D-54).
fn summary(f: &FileRow) -> String {
    let line = if f.title.trim().is_empty() {
        thea_rtext::Doc::from_cbor(&f.description)
            .map(|d| {
                thea_rtext::plain(&d)
                    .lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .unwrap_or_default()
                    .to_string()
            })
            .unwrap_or_default()
    } else {
        f.title.trim().to_string()
    };
    if line.chars().count() > SUMMARY_CHARS {
        let mut s: String = line.chars().take(SUMMARY_CHARS - 1).collect();
        s.push('\u{2026}');
        s
    } else {
        line
    }
}

/// The files of a library the member sees: approved ones (if they may
/// view), pending ones if they may see those, and always their own.
async fn visible_files(store: &Store, who: &Who<'_>, library: &Library, may: May) -> Vec<FileRow> {
    let own = (!who.guest).then_some(who.user);
    let all = store
        .files(library.id, may.view_new, own)
        .await
        .unwrap_or_default();
    if may.view {
        all
    } else {
        all.into_iter()
            .filter(|f| f.uploaded_by == own && own.is_some())
            .collect()
    }
}

async fn library_info(store: &Store, who: &Who<'_>, library: &Library, may: May) -> LibraryInfo {
    let files = visible_files(store, who, library, may).await;
    let new = if who.guest {
        0
    } else {
        store.new_files(who.user, library.id).await.unwrap_or(0)
    };
    LibraryInfo {
        id: library.id,
        name: library.name.clone(),
        title: library.title.clone(),
        description: library.description.clone(),
        files: u32::try_from(files.len()).unwrap_or(u32::MAX),
        new: u32::try_from(new).unwrap_or(u32::MAX),
        thumbnails: !who.guest && library.view == thea_store::files::View::Thumbnails,
        straight_in: !who.guest && straight_in(who, library, may),
        keeps_camera_notes: keep_camera_notes(store).await,
        // So an uploader sees where theirs wait (C25).
        yours_waiting: if who.guest {
            0
        } else {
            u32::try_from(
                files
                    .iter()
                    .filter(|f| f.status == FileStatus::Pending && f.uploaded_by == Some(who.user))
                    .count(),
            )
            .unwrap_or(u32::MAX)
        },
    }
}

/// Whether the member's uploads into `library` skip moderation: they
/// moderate it, the admin switched moderation off there, or they hold the
/// trusted flag (D-62).
pub fn straight_in(who: &Who<'_>, library: &Library, may: May) -> bool {
    may.manage || !library.moderated || who.table.flags.contains(TRUSTED)
}

/// The libraries of a forum the member may see.
pub async fn libraries(store: &Store, who: &Who<'_>, forum: i64) -> Vec<LibraryInfo> {
    let mut out = Vec::new();
    for l in store.libraries(Some(forum)).await.unwrap_or_default() {
        let may = may(store, who, &l).await;
        if may.visible() {
            out.push(library_info(store, who, &l, may).await);
        }
    }
    out
}

const NOT_THERE: &str = "That library is not on this board, or not open to you.";
const NO_FILE: &str = "That file is not on this board, or not open to you.";

/// Answers what a Files window asked. `forum` is the window's.
pub async fn answer(store: &Store, who: &Who<'_>, forum: i64, ask: FileAsk) -> FileNews {
    match ask {
        FileAsk::Libraries => FileNews::Libraries(libraries(store, who, forum).await),
        FileAsk::Library { library } => {
            let Ok(Some(l)) = store.library(library).await else {
                return FileNews::Refused(NOT_THERE.into());
            };
            let may = may(store, who, &l).await;
            if !may.visible() {
                return FileNews::Refused(NOT_THERE.into());
            }
            let seen = if who.guest {
                i64::MAX
            } else {
                store.library_seen_until(who.user, l.id).await.unwrap_or(0)
            };
            let files = visible_files(store, who, &l, may)
                .await
                .iter()
                .map(|f| file_info(f, (&l.title, l.price), seen, Some(who)))
                .collect();
            if !who.guest
                && let Err(e) = store.mark_library_seen(who.user, l.id).await
            {
                warn!("library seen: {e}");
            }
            FileNews::Files {
                library: library_info(store, who, &l, may).await,
                files,
                rights: may.rights(),
            }
        }
        FileAsk::Details { file } => {
            let Ok(Some(f)) = store.file(file).await else {
                return FileNews::Refused(NO_FILE.into());
            };
            let Ok(Some(l)) = store.library(f.library_id).await else {
                return FileNews::Refused(NO_FILE.into());
            };
            let may = may(store, who, &l).await;
            let own = !who.guest && f.uploaded_by == Some(who.user);
            let pending = f.status == FileStatus::Pending;
            let shown = own || if pending { may.view_new } else { may.view };
            if !shown {
                return FileNews::Refused(NO_FILE.into());
            }
            let seen = if who.guest {
                i64::MAX
            } else {
                store.library_seen_until(who.user, l.id).await.unwrap_or(0)
            };
            let mut rights = may.rights();
            rights.download = if pending {
                may.download_new || own
            } else {
                may.download
            };
            let listing = f
                .listing
                .as_deref()
                .and_then(|b| thea_proto::msg::decode(b).ok())
                .map(Box::new);
            FileNews::Details {
                listing,
                file: Box::new(file_info(&f, (&l.title, l.price), seen, Some(who))),
                description: f.description,
                pictures: Vec::new(),
                rights,
                looks_like: Vec::new(),
            }
        }
        // The session answers these: they need the call's state.
        FileAsk::View { file } => FileNews::ViewRefused {
            file,
            why: NO_FILE.into(),
        },
        FileAsk::Stream { id, .. } | FileAsk::StreamAck { id, .. } | FileAsk::StreamStop { id } => {
            FileNews::StreamRefused {
                id,
                why: NO_FILE.into(),
            }
        }
        FileAsk::Waiting => FileNews::Waiting(waiting(store, who).await),
        FileAsk::Rate { file, stars } => rate(store, who, file, stars).await,
        // The session answers these: it knows the board's settings.
        FileAsk::Approve { .. } | FileAsk::Reject { .. } => FileNews::Refused(NO_FILE.into()),
        // Asked on the screen's channel, answered by the session (D-113).
        FileAsk::Find { library, name } => FileNews::NotFound {
            library,
            name,
            why: NO_FILE.into(),
        },
        FileAsk::NewFiles => {
            let mut out = Vec::new();
            if !who.guest {
                for l in store.libraries(None).await.unwrap_or_default() {
                    if !may(store, who, &l).await.view {
                        continue;
                    }
                    let seen = store.library_seen_until(who.user, l.id).await.unwrap_or(0);
                    for f in store.files(l.id, false, None).await.unwrap_or_default() {
                        if f.uploaded_at > seen && !f.missing {
                            out.push(file_info(&f, (&l.title, l.price), seen, Some(who)));
                        }
                    }
                }
            }
            out.sort_by(|a, b| b.uploaded_at.cmp(&a.uploaded_at).then(a.name.cmp(&b.name)));
            out.truncate(MAX_NEW_FILES);
            FileNews::NewFiles(out)
        }
    }
}

// ----- moderation (D-61) -----------------------------------------------------

/// A file's "looks like" fingerprint, worked out from its thumbnail and
/// kept the first time it is needed.
async fn look_of(store: &Store, config: &Config, f: &FileRow) -> Option<u64> {
    if let Some(l) = f.look {
        return Some(u64::from_ne_bytes(l.to_ne_bytes()));
    }
    let look = crate::media::look(config, f.thumbnail.as_deref()?).await?;
    if let Err(e) = store
        .set_file_look(f.id, i64::from_ne_bytes(look.to_ne_bytes()))
        .await
    {
        warn!("keeping a look: {e}");
    }
    Some(look)
}

/// Files on the board that look like `f` (a near-copy, perhaps), as
/// "library/name", closest first; past [`LOOK_LIST`], a last line says
/// how many more.
pub async fn looks_like(store: &Store, config: &Config, f: &FileRow) -> Vec<String> {
    let Some(mine) = look_of(store, config, f).await else {
        return Vec::new();
    };
    let names: std::collections::HashMap<i64, String> = store
        .libraries(None)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|l| (l.id, l.name))
        .collect();
    let mut alike = Vec::new();
    for other in store.files_with_thumbnails().await.unwrap_or_default() {
        if other.id == f.id {
            continue;
        }
        if let Some(look) = look_of(store, config, &other).await
            && crate::media::alike(mine, look)
        {
            let lib = names.get(&other.library_id).map_or("?", String::as_str);
            let pending = if other.status == FileStatus::Pending {
                " (also waiting)"
            } else {
                ""
            };
            alike.push((
                (mine ^ look).count_ones(),
                format!("{lib}/{}{pending}", other.name),
            ));
        }
    }
    alike.sort();
    let more = alike.len().saturating_sub(LOOK_LIST);
    let mut out: Vec<String> = alike.into_iter().take(LOOK_LIST).map(|(_, n)| n).collect();
    if more > 0 {
        out.push(format!("and {more} more"));
    }
    out
}

/// The most look-alikes named.
const LOOK_LIST: usize = 5;

/// Uploads waiting for approval in the libraries the member moderates,
/// oldest first.
pub async fn waiting(store: &Store, who: &Who<'_>) -> Vec<FileInfo> {
    let mut titles = std::collections::HashMap::new();
    for l in store.libraries(None).await.unwrap_or_default() {
        if may(store, who, &l).await.manage {
            titles.insert(l.id, (l.title, l.price));
        }
    }
    store
        .pending_files()
        .await
        .unwrap_or_default()
        .iter()
        .filter_map(|f| {
            let (title, price) = titles.get(&f.library_id)?;
            Some(file_info(f, (title, *price), 0, Some(who)))
        })
        .collect()
}

/// Approves a pending upload (D-61): with a one-off `bonus` for the
/// uploader, and a letter telling them. Returns what to tell the moderator.
pub async fn approve(store: &Store, config: &Config, f: &FileRow, bonus_mib: u32) -> Result<String, String> {
    let bonus = i64::from(bonus_mib).saturating_mul(1024 * 1024);
    let mut lines = vec![format!(
        "Your upload {} was approved: everyone who may see its library can now find it.",
        f.name
    )];
    if bonus > 0 {
        lines.push(format!(
            "The moderator added {} to your download allowance for it.",
            size_words(u64::try_from(bonus).unwrap_or(0))
        ));
    }
    if config.files.upload_credit > 0 && config.files.credit_cap > 0 {
        lines.push(format!(
            "Each time another member downloads it, you earn {}% of its size in download allowance (for up to {} members).",
            config.files.upload_credit, config.files.credit_cap
        ));
    }
    let subject = format!("Your upload {} was approved", f.name);
    let body = crate::mail::body(&lines.join("\n"));
    match store.approve_file(f.id, bonus, Some((&subject, &body))).await {
        Ok(true) => Ok(if bonus > 0 {
            format!(
                "Approved {}, with a bonus of {}.",
                f.name,
                size_words(u64::try_from(bonus).unwrap_or(0))
            )
        } else {
            format!("Approved {}.", f.name)
        }),
        Ok(false) => Err(format!("{} is not waiting for approval.", f.name)),
        Err(e) => Err(e.to_string()),
    }
}

/// Turns a pending upload down (D-61): deletes it and tells the uploader
/// why. Returns what to tell the moderator.
pub async fn reject(
    store: &Store,
    config: &Config,
    library: &Library,
    f: &FileRow,
    reason: &str,
) -> Result<String, String> {
    let reason = reason.trim();
    let mut lines = vec![format!(
        "Your upload {} was turned down, and the board has deleted it.",
        f.name
    )];
    if !reason.is_empty() {
        lines.push(format!("The moderator's reason: {reason}"));
    }
    let subject = format!("Your upload {} was turned down", f.name);
    let body = crate::mail::body(&lines.join("\n"));
    match store.reject_file(f.id, Some((&subject, &body))).await {
        Ok(true) => {}
        Ok(false) => return Err(format!("{} is not waiting for approval.", f.name)),
        Err(e) => return Err(e.to_string()),
    }
    let path = folder(config, library).join(&f.name);
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(format!("Turned down {}, and deleted it.", f.name)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Ok(format!("Turned down {} (its file was already gone).", f.name))
        }
        Err(e) => Ok(format!(
            "Turned down {}, but {} could not be deleted: {e}",
            f.name,
            path.display()
        )),
    }
}

/// Bytes the way people say them: 512 bytes, 1.5 KB, 12.3 MB.
pub fn size_words(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return if bytes == 1 {
            "1 byte".into()
        } else {
            format!("{bytes} bytes")
        };
    }
    #[expect(clippy::cast_precision_loss, reason = "a size for people to read")]
    let mut n = bytes as f64 / 1024.0;
    let mut unit = 0;
    while n >= 1024.0 && unit + 1 < UNITS.len() {
        n /= 1024.0;
        unit += 1;
    }
    format!("{n:.1} {}", UNITS[unit])
}
