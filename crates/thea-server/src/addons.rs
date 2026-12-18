//! Add-ons on the board (M7 step 7.1, D-80): installing one from a folder
//! or a `.theaaddon` file, granting it what it asks for, and keeping the
//! running add-ons the same as what the admin set.
//!
//! Each running add-on has a thread of its own holding its instance; the
//! board hands it calls and waits for the answers. Every second the board
//! compares what runs with the `addons` table and the add-ons' folders:
//! an add-on switched on, granted or changed is (re)started, one switched
//! off or removed is stopped. A changed add-on waits until nobody has its
//! window open. One that cannot start keeps the version that ran, and the
//! reason is written for the admin.
//!
//! What an add-on asks the board to do for members (draw in a window,
//! notify) goes to the members' sessions as live events (M7 step 7.2);
//! add-ons with a window open somewhere hear `tick` once a second.

use crate::activity::{self, Entry, Kind};
use crate::board::{Board, Live};
use crate::config::Config;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant, SystemTime};
pub use thea_addon::manifest::{SettingKind, plain};
use thea_addon::{Capability, Files, Hook, Host, Instance, Level, Loaded, Manifest, Member, Out, Services};
use thea_proto::live::{Notice, NoticeKind};
use thea_store::Store;
use tokio::sync::oneshot;
use tracing::{info, warn};

/// What an add-on file is called.
pub const EXTENSION: &str = "theaaddon";
/// The most an add-on may hold, unpacked.
pub const MAX_BYTES: u64 = 64 << 20;
/// How long a stopped add-on waits before it is started again.
const RESTART_AFTER: Duration = Duration::from_secs(30);

/// The board's add-ons folder.
pub fn folder(config: &Config) -> PathBuf {
    config.path(&config.paths.addons)
}

/// An add-on just installed.
#[derive(Debug, Clone)]
pub struct Installed {
    pub manifest: Manifest,
    /// The board did not know it before.
    pub new: bool,
    /// What it asks for that is not granted yet.
    pub ungranted: Vec<Capability>,
    /// What it replaced: the version and author installed before.
    pub replaced: Option<(String, String)>,
}

/// What a capability lets an add-on do, as the admin reads it:
/// "give or take members' credits (users.credits)".
pub fn asks(manifest: &Manifest) -> Vec<String> {
    manifest
        .capabilities
        .iter()
        .map(|c| match c {
            Capability::UsersFlags if manifest.flags.is_empty() => {
                format!("read members' flags ({})", c.name())
            }
            Capability::UsersFlags => format!(
                "read members' flags, and set and clear these: {} ({})",
                manifest.flags.join(", "),
                c.name()
            ),
            _ => format!("{} ({})", c.words(), c.name()),
        })
        .collect()
}

fn granted_of(names: &[String]) -> Vec<Capability> {
    names.iter().filter_map(|n| Capability::parse(n)).collect()
}

/// Why an add-on was not installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// It would replace one the board has in a way that needs saying so
    /// (`replace`): another author's, or not a newer version.
    Replace(String),
    Other(String),
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::Replace(s) | Refused::Other(s) => f.write_str(s),
        }
    }
}

impl From<String> for Refused {
    fn from(s: String) -> Refused {
        Refused::Other(s)
    }
}

impl From<Refused> for String {
    fn from(r: Refused) -> String {
        r.to_string()
    }
}

/// Installs the add-on in `from` (a folder, or a `.theaaddon` file) into
/// the board's add-ons folder. It is checked first: its manifest, and that
/// its component loads and uses no more than it asks for. A new add-on is
/// off, with nothing granted.
///
/// An add-on of the same name is replaced only by a newer version from
/// the same author, keeping what was granted; anything else (an older or
/// the same version, or another author's) only with `replace`, and
/// another author's then starts afresh: off, with nothing granted and none
/// of the old one's settings or notes (S5).
pub async fn install(
    store: &Store,
    config: &Config,
    from: &Path,
    replace: bool,
) -> Result<Installed, Refused> {
    let dir = folder(config);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let staging = dir.join(format!(".installing-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    let (from2, staging2) = (from.to_path_buf(), staging.clone());
    let checked = tokio::task::spawn_blocking(move || stage(&from2, &staging2).map(|l| l.manifest))
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r);
    let manifest = match checked {
        Ok(m) => m,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(e.into());
        }
    };
    // Its title is what members see on its notices and windows: not the
    // board's own name, nor another installed add-on's title (S21).
    let same = |t: &str| {
        t.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
            == manifest
                .title
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase()
    };
    let clash = if same(&config.board.name) {
        Some("the board's own name".to_string())
    } else {
        store
            .addons()
            .await
            .unwrap_or_default()
            .iter()
            .filter(|r| r.name != manifest.name)
            .filter_map(|r| Manifest::load(&dir.join(&r.name)).ok())
            .find(|m| same(&m.title))
            .map(|m| format!("the title of the add-on {}", m.name))
    };
    if let Some(what) = clash {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(format!(
            "This add-on's title, {}, is {what}; members could not tell them apart.",
            plain(&manifest.title, 40)
        )
        .into());
    }
    let dest = dir.join(&manifest.name);
    let before = Manifest::load(&dest).ok();
    let other_author = before.as_ref().is_some_and(|b| b.author != manifest.author);
    if let (Some(b), false) = (&before, replace) {
        let refused = if other_author {
            Some(format!(
                "The board already has an add-on called {}: {} by {}. This one is by {}; \
                 put in that one's place, it would start afresh: off, with nothing granted \
                 and none of that one's settings or notes.",
                manifest.name,
                plain(&b.title, 40),
                plain(&b.author, 60),
                plain(&manifest.author, 60),
            ))
        } else if thea_addon::manifest::compare_versions(&manifest.version, &b.version)
            != std::cmp::Ordering::Greater
        {
            Some(format!(
                "{} {} is installed, and this is {}, which is not newer.",
                plain(&b.title, 40),
                plain(&b.version, 20),
                manifest.version,
            ))
        } else {
            None
        };
        if let Some(why) = refused {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(Refused::Replace(why));
        }
    }
    if dest.exists() {
        let old = dir.join(format!(".replaced-{}-{}", manifest.name, std::process::id()));
        let _ = std::fs::remove_dir_all(&old);
        std::fs::rename(&dest, &old).map_err(|e| format!("{}: {e}", dest.display()))?;
        let r = std::fs::rename(&staging, &dest);
        if let Err(e) = r {
            let _ = std::fs::rename(&old, &dest);
            return Err(format!("{}: {e}", dest.display()).into());
        }
        let _ = std::fs::remove_dir_all(&old);
    } else {
        std::fs::rename(&staging, &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    }
    let known = store.addon(&manifest.name).await.map_err(|e| e.to_string())?;
    let now = thea_store::now();
    store
        .note_addon(&manifest.name, &manifest.version, now)
        .await
        .map_err(|e| e.to_string())?;
    if other_author && known.is_some() {
        // Switched off too, so the old author's code stops at once rather
        // than running on while the new one waits for its grant.
        store
            .start_addon_afresh(&manifest.name)
            .await
            .map_err(|e| e.to_string())?;
    }
    // Its jobs: on the timetable at once, and those it no longer has gone.
    if let Some(b) = &before {
        for j in &b.jobs {
            if !manifest.jobs.iter().any(|n| n.name == j.name) {
                let _ = store.remove_job(&format!("{}.{}", manifest.name, j.name)).await;
            }
        }
    }
    for j in &manifest.jobs {
        if let Ok(t) = thea_store::jobs::Timetable::parse(&j.when) {
            let _ = store
                .ensure_job(&format!("{}.{}", manifest.name, j.name), t, now)
                .await;
        }
    }
    let granted = if other_author {
        Vec::new()
    } else {
        known.as_ref().map(|k| granted_of(&k.granted)).unwrap_or_default()
    };
    let ungranted = manifest
        .capabilities
        .iter()
        .copied()
        .filter(|c| !granted.contains(c))
        .collect();
    Ok(Installed {
        manifest,
        new: known.is_none(),
        ungranted,
        replaced: before.map(|b| (b.version, b.author)),
    })
}

/// The manifest of an installed add-on.
pub fn manifest(config: &Config, name: &str) -> Result<Manifest, String> {
    thea_addon::manifest::check_name(name)?;
    Manifest::load(&folder(config).join(name))
}

/// Grants an installed add-on what its manifest asks for; says what.
pub async fn grant(store: &Store, config: &Config, name: &str) -> Result<Vec<Capability>, String> {
    let m = manifest(config, name)?;
    let names: Vec<String> = m.capabilities.iter().map(|c| c.name().to_string()).collect();
    if !store
        .set_addon_granted(name, &names)
        .await
        .map_err(|e| e.to_string())?
    {
        return Err(format!("The board has no add-on called {name}."));
    }
    // The board's note that it waited for a grant is out of date now;
    // the board writes a new one if it still can't start (A12, A13).
    if let Ok(Some(row)) = store.addon(name).await
        && row.problem.contains("not granted")
    {
        let _ = store.set_addon_problem(name, "").await;
    }
    Ok(m.capabilities)
}

/// Removes an add-on: its folder, grants, settings and notes.
pub async fn remove(store: &Store, config: &Config, name: &str) -> Result<(), String> {
    thea_addon::manifest::check_name(name)?;
    let known = store.remove_addon(name).await.map_err(|e| e.to_string())?;
    store
        .remove_jobs(&format!("{name}."))
        .await
        .map_err(|e| e.to_string())?;
    let dir = folder(config).join(name);
    let had = dir.exists();
    if had {
        std::fs::remove_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    if !known && !had {
        return Err(format!("The board has no add-on called {name}."));
    }
    Ok(())
}

/// What happens after a setting changes, for an add-on that is on or off
/// (the guide test's A9 and C15).
pub fn when_set(on: bool) -> &'static str {
    if on {
        "It starts again with it once nobody has its window open, and the add-on list says so while it waits."
    } else {
        "It is off: it gets the setting when you switch it on."
    }
}

/// Checks a setting's value against the add-on's manifest, and keeps it.
pub async fn set_setting(
    store: &Store,
    config: &Config,
    name: &str,
    key: &str,
    value: &str,
) -> Result<String, String> {
    let m = manifest(config, name)?;
    let s = m
        .settings
        .iter()
        .find(|s| s.key == key)
        .ok_or_else(|| format!("{} has no setting called {key}.", m.title))?;
    let v = s.check(value)?;
    store
        .set_addon_setting(name, key, &v)
        .await
        .map_err(|e| e.to_string())?;
    Ok(v)
}

/// Puts the add-on at `from` in `staging` as a board keeps it, and checks
/// it: its manifest, and that its component loads and uses no more than
/// it asks for. `from` is the add-on's folder, a `.theaaddon` file, or
/// the folder of an add-on's Rust project (`addon new`), built.
pub(crate) fn stage(from: &Path, staging: &Path) -> Result<Loaded, String> {
    if from.join("Cargo.toml").is_file() && from.join(thea_addon::manifest::MANIFEST).is_file() {
        copy_project(from, staging)?;
    } else if from.is_dir() {
        copy_folder(from, staging)?;
    } else {
        unpack(from, staging)?;
    }
    // Plain words for what a package is missing, not the board's
    // temporary folder (the guide test's C6 and B9).
    let toml = staging.join(thea_addon::manifest::MANIFEST);
    let text = std::fs::read_to_string(&toml)
        .map_err(|_| "This add-on has no addon.toml at the top of its folder or file.".to_string())?;
    let m = Manifest::parse(&text).map_err(|e| format!("This add-on's addon.toml: {e}."))?;
    if !staging.join(&m.wasm).is_file() {
        // A .wasm named after the folder, not the add-on (S24).
        let other = std::fs::read_dir(staging)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .find(|n| n.ends_with(".wasm"));
        if let Some(other) = other {
            return Err(format!(
                "This add-on has no {} beside its addon.toml, only {}. The .wasm is named after \
                 the add-on's name in addon.toml ({}), whatever the folder is called: rename \
                 it, or say `wasm = \"{}\"` in addon.toml.",
                m.wasm,
                plain(&other, 60),
                m.name,
                plain(&other, 60),
            ));
        }
        return Err(format!(
            "This add-on has no {} beside its addon.toml. Build it first \
             (cargo build --release --target wasm32-wasip2) and put the .wasm there.",
            m.wasm
        ));
    }
    // Only what the board runs is kept: the manifest, the component,
    // and its pictures and sounds (interface 1.1); add-ons read no
    // other files of their own.
    for entry in std::fs::read_dir(staging).map_err(|e| e.to_string())?.flatten() {
        let name = entry.file_name();
        if name != thea_addon::manifest::MANIFEST && *name != *m.wasm && name != "img" && name != "sound" {
            let p = entry.path();
            let _ = if p.is_dir() {
                std::fs::remove_dir_all(&p)
            } else {
                std::fs::remove_file(&p)
            };
        }
    }
    let host = Host::new().map_err(|e| e.to_string())?;
    let loaded = host
        .load(staging, &Capability::ALL)
        .map_err(|e| this_addon(&e.to_string()))?;
    for j in &loaded.manifest.jobs {
        thea_store::jobs::Timetable::parse(&j.when)
            .map_err(|e| format!("This add-on's job {}: {e}", j.name))?;
    }
    Ok(loaded)
}

/// A loading error as a sentence about the add-on: the host's "it uses …"
/// becomes "This add-on uses …".
fn this_addon(e: &str) -> String {
    match e.strip_prefix("it ") {
        Some(rest) => format!("This add-on {rest}."),
        None => format!("This add-on: {e}."),
    }
}

/// An add-on's Rust project: its `addon.toml`, `img/` and `sound/`, and
/// its component, beside `addon.toml` or where cargo builds it (in the
/// project, or in the workspace that holds it).
fn copy_project(from: &Path, to: &Path) -> Result<(), String> {
    let toml = from.join(thea_addon::manifest::MANIFEST);
    let text = std::fs::read_to_string(&toml).map_err(|e| format!("{}: {e}", toml.display()))?;
    let m = Manifest::parse(&text).map_err(|e| format!("This add-on's addon.toml: {e}."))?;
    let mut built = vec![
        from.join(&m.wasm),
        from.join("target/wasm32-wasip2/release").join(&m.wasm),
        // A project in a cargo workspace (as in TheaBBS's own addons/)
        // is built into the workspace's target folder.
        from.join("../target/wasm32-wasip2/release").join(&m.wasm),
    ];
    if let Some(t) = std::env::var_os("CARGO_TARGET_DIR") {
        built.push(PathBuf::from(t).join("wasm32-wasip2/release").join(&m.wasm));
    }
    let Some(wasm) = built.iter().find(|p| p.is_file()) else {
        return Err(format!(
            "This add-on is not built yet: there is no {} in target/wasm32-wasip2/release. \
             Build it in its folder with `cargo board` (or `cargo build --release --target \
             wasm32-wasip2`).",
            m.wasm
        ));
    };
    std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    std::fs::copy(&toml, to.join(thea_addon::manifest::MANIFEST)).map_err(|e| e.to_string())?;
    std::fs::copy(wasm, to.join(&m.wasm)).map_err(|e| format!("{}: {e}", wasm.display()))?;
    let mut total = 0;
    for folder in ["img", "sound"] {
        if from.join(folder).is_dir() {
            copy_into(&from.join(folder), &to.join(folder), 1, &mut total)?;
        }
    }
    Ok(())
}

fn copy_folder(from: &Path, to: &Path) -> Result<(), String> {
    let mut total = 0_u64;
    copy_into(from, to, 0, &mut total)
}

fn copy_into(from: &Path, to: &Path, depth: usize, total: &mut u64) -> Result<(), String> {
    if depth > 6 {
        return Err(format!("{}: folders too deep", from.display()));
    }
    std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    let entries = std::fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))?;
    for e in entries.flatten() {
        let name = e.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let Ok(kind) = e.file_type() else { continue };
        if kind.is_dir() {
            copy_into(&e.path(), &to.join(&name), depth + 1, total)?;
        } else if kind.is_file() {
            *total += e.metadata().map(|m| m.len()).unwrap_or(0);
            if *total > MAX_BYTES {
                return Err("This add-on is larger than 64 MB.".into());
            }
            std::fs::copy(e.path(), to.join(&name))
                .map_err(|err| format!("{}: {err}", e.path().display()))?;
        }
    }
    Ok(())
}

/// Unpacks a `.theaaddon` file (a zip of the add-on's folder, or of a
/// folder holding it).
fn unpack(file: &Path, to: &Path) -> Result<(), String> {
    let f = std::fs::File::open(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut zip =
        zip::ZipArchive::new(f).map_err(|e| format!("{}: not an add-on file ({e})", file.display()))?;
    let names: Vec<PathBuf> = (0..zip.len())
        .filter_map(|i| zip.by_index(i).ok().and_then(|f| f.enclosed_name()))
        .collect();
    // One folder around everything, and no manifest outside it: strip it.
    let top: Option<PathBuf> = match names.first().and_then(|n| n.components().next()) {
        Some(Component::Normal(first))
            if !names
                .iter()
                .any(|n| n == Path::new(thea_addon::manifest::MANIFEST))
                && names.iter().all(|n| n.starts_with(first)) =>
        {
            Some(PathBuf::from(first))
        }
        _ => None,
    };
    let mut total = 0_u64;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let Some(name) = entry.enclosed_name() else {
            return Err(format!("{}: a file in it points outside it", file.display()));
        };
        let rel = match &top {
            Some(t) => name.strip_prefix(t).map(Path::to_path_buf).unwrap_or(name),
            None => name,
        };
        total += entry.size();
        if total > MAX_BYTES {
            return Err("This add-on is larger than 64 MB.".into());
        }
        let out = to.join(&rel);
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        let mut w = std::fs::File::create(&out).map_err(|e| format!("{}: {e}", out.display()))?;
        std::io::copy(&mut (&mut entry).take(MAX_BYTES), &mut w)
            .map_err(|e| format!("{}: {e}", out.display()))?;
    }
    Ok(())
}

use std::io::Read as _;

// ---- Running ----

type Job = Box<dyn FnOnce(&mut Instance) + Send>;

/// The thread holding one add-on's instance.
struct Worker {
    tx: std::sync::mpsc::Sender<Job>,
}

impl Worker {
    /// Starts the instance on a thread of its own and runs its `init`.
    /// Blocks until it is ready.
    fn start(
        name: &str,
        host: Host,
        loaded: Loaded,
        services: Box<dyn Services>,
        settings: Vec<(String, String)>,
    ) -> Result<(Worker, std::sync::mpsc::Receiver<()>), String> {
        let (tx, rx) = std::sync::mpsc::channel::<Job>();
        let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
        // Says the instance is gone, its `shutdown` done.
        let (done_tx, done_rx) = std::sync::mpsc::sync_channel::<()>(1);
        std::thread::Builder::new()
            .name(format!("addon {name}"))
            .spawn(
                move || match Instance::start(&host, &loaded, services, &settings) {
                    Ok(mut i) => {
                        let _ = ready_tx.send(Ok(()));
                        while let Ok(job) = rx.recv() {
                            job(&mut i);
                        }
                        if i.broken().is_none() {
                            let _ = i.shutdown();
                        }
                        drop(i);
                        let _ = done_tx.send(());
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e.to_string()));
                    }
                },
            )
            .map_err(|e| e.to_string())?;
        ready_rx
            .recv()
            .unwrap_or_else(|_| Err("it stopped while starting".into()))?;
        Ok((Worker { tx }, done_rx))
    }
}

/// Stops a running add-on and waits (a few seconds at most) until its
/// `shutdown` has run, so that it comes before a new version's `init`
/// and before the database closes (the guide test's A14 and A16).
async fn stop(r: Running) {
    let Running { worker, done, .. } = r;
    drop(worker);
    let _ = tokio::task::spawn_blocking(move || done.recv_timeout(Duration::from_secs(5))).await;
}

/// What makes a running add-on out of date when it changes.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Stamp {
    files: Vec<(String, u64, Option<SystemTime>)>,
    granted: Vec<String>,
    settings: BTreeMap<String, String>,
}

fn files_of(dir: &Path) -> Vec<(String, u64, Option<SystemTime>)> {
    let mut v: Vec<_> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|e| {
                    let m = e.metadata().ok()?;
                    m.is_file().then(|| {
                        (
                            e.file_name().to_string_lossy().into_owned(),
                            m.len(),
                            m.modified().ok(),
                        )
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

struct Running {
    stamp: Stamp,
    version: String,
    title: String,
    worker: Arc<Worker>,
    /// What it does beyond starting and stopping.
    hooks: Vec<Hook>,
    manifest: Arc<Manifest>,
    /// Its pictures and sounds.
    files: Arc<Files>,
    /// Members with its window open.
    windows: BTreeSet<u64>,
    /// A tick is under way: the next waits for it.
    ticking: Arc<AtomicBool>,
    /// When it stopped working, if it did.
    broken: Option<Instant>,
    /// Hears when its instance is gone ([`stop`]).
    done: std::sync::mpsc::Receiver<()>,
}

/// One running add-on, as the admin sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningAddon {
    pub name: String,
    pub version: String,
    pub windows: usize,
}

/// The board's running add-ons.
pub struct Runtime {
    host: Result<Host, String>,
    running: Mutex<BTreeMap<String, Running>>,
    /// What could not start, so it is not tried again until it changes.
    failed: Mutex<BTreeMap<String, Stamp>>,
    /// When each add-on last showed notices (the limit in [`LIMITS`]).
    notices: Mutex<BTreeMap<String, BTreeMap<&'static str, std::collections::VecDeque<Instant>>>>,
    /// Every installed add-on's manifest, running or not: screens know
    /// an add-on's names while it is off, and show them blank (A8).
    installed: Mutex<BTreeMap<String, Arc<Manifest>>>,
}

impl std::fmt::Debug for Runtime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Runtime")
            .field("running", &self.running())
            .finish()
    }
}

impl Default for Runtime {
    fn default() -> Runtime {
        Runtime {
            host: Host::new().map_err(|e| e.to_string()),
            running: Mutex::new(BTreeMap::new()),
            failed: Mutex::new(BTreeMap::new()),
            installed: Mutex::new(BTreeMap::new()),
            notices: Mutex::new(BTreeMap::new()),
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn sentence(e: &str) -> String {
    let mut c = e.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect::<String>() + ".",
        None => String::new(),
    }
}

impl Runtime {
    /// The add-ons running now, by name.
    pub fn running(&self) -> Vec<RunningAddon> {
        lock(&self.running)
            .iter()
            .map(|(name, r)| RunningAddon {
                name: name.clone(),
                version: r.version.clone(),
                windows: r.windows.len(),
            })
            .collect()
    }

    /// Runs `f` on the add-on's instance; nothing if it is not running.
    pub async fn call<R: Send + 'static>(
        &self,
        board: &Board,
        name: &str,
        f: impl FnOnce(&mut Instance) -> R + Send + 'static,
    ) -> Option<R> {
        let rx = self.send(name, f)?;
        self.finish(board, name, rx).await
    }

    /// Queues `f` on the add-on's thread at once, so calls made one
    /// after another run in that order.
    fn send<R: Send + 'static>(
        &self,
        name: &str,
        f: impl FnOnce(&mut Instance) -> R + Send + 'static,
    ) -> Option<oneshot::Receiver<(R, Option<String>)>> {
        let worker = {
            let running = lock(&self.running);
            let r = running.get(name)?;
            if r.broken.is_some() {
                return None;
            }
            r.worker.clone()
        };
        let (tx, rx) = oneshot::channel();
        let job: Job = Box::new(move |i| {
            let r = f(i);
            let _ = tx.send((r, i.broken().map(str::to_string)));
        });
        worker.tx.send(job).ok()?;
        Some(rx)
    }

    /// Waits for a call [`Runtime::send`] queued; notes it if the add-on
    /// stopped working.
    async fn finish<R>(
        &self,
        board: &Board,
        name: &str,
        rx: oneshot::Receiver<(R, Option<String>)>,
    ) -> Option<R> {
        let (r, broken) = rx.await.ok()?;
        if let Some(why) = broken {
            let stopped = {
                let mut running = lock(&self.running);
                running.get_mut(name).and_then(|r| {
                    (r.broken.is_none()).then(|| {
                        r.broken = Some(Instant::now());
                        (r.title.clone(), std::mem::take(&mut r.windows))
                    })
                })
            };
            if let Some((title, windows)) = stopped {
                // Its windows close: what they showed is gone with it.
                for session in windows {
                    let connection = session as u32;
                    board.post(
                        connection,
                        Live::AddOn {
                            addon: name.to_string(),
                            out: Out::Close { session },
                        },
                    );
                    let text = format!("{title} stopped working. Please try again in a minute.");
                    board.post(connection, Live::Notice(Notice::new(NoticeKind::Board, text)));
                }
                let text = sentence(&why);
                warn!(addon = name, "{text}");
                let _ = board.store.set_addon_problem(name, &text).await;
                activity::log(
                    &board.store,
                    Entry::new(
                        Kind::Addon,
                        None,
                        format!("{title}: {text} It starts again in 30 seconds."),
                    ),
                )
                .await;
            }
        }
        Some(r)
    }

    /// Runs `f` on the add-on's instance, then does what the add-on asked
    /// for members meanwhile. `None` if it is not running, or stopped.
    pub async fn act<R: Send + 'static>(
        &self,
        board: &Board,
        name: &str,
        f: impl FnOnce(&mut Instance) -> R + Send + 'static,
    ) -> Option<R> {
        let (r, out) = self
            .call(board, name, move |i| {
                let r = f(i);
                (r, i.take_out())
            })
            .await?;
        dispatch(board, name, out);
        Some(r)
    }

    /// Tells every running add-on that listens what happened (M7 step
    /// 7.4). Nobody waits: the calls are queued now, in order, and
    /// finished in the background.
    pub fn event(&self, board: &Arc<Board>, event: thea_addon::Event) {
        let names: Vec<String> = lock(&self.running)
            .iter()
            .filter(|(_, r)| r.broken.is_none() && r.hooks.contains(&Hook::Events))
            .map(|(n, _)| n.clone())
            .collect();
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        for name in names {
            let e = event.clone();
            let Some(rx) = self.send(&name, move |i| {
                let r = i.event(&e);
                (r, i.take_out())
            }) else {
                continue;
            };
            let board = board.clone();
            runtime.spawn(async move {
                if let Some((r, out)) = board.addons.finish(&board, &name, rx).await {
                    if let Err(e) = r {
                        warn!(addon = %name, "an event: {e}");
                    }
                    dispatch(&board, &name, out);
                }
            });
        }
    }

    /// The jobs of the running add-ons that can run them: the add-on's
    /// name and title, and the job.
    pub fn jobs(&self) -> Vec<(String, String, thea_addon::JobDecl)> {
        lock(&self.running)
            .iter()
            .filter(|(_, r)| r.broken.is_none() && r.hooks.contains(&Hook::Scheduled))
            .flat_map(|(n, r)| {
                r.manifest
                    .jobs
                    .iter()
                    .map(|j| (n.clone(), r.title.clone(), j.clone()))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// What the running add-ons declare for screens (M7 step 7.3).
    pub fn declared(&self) -> thea_expr::Declared {
        let mut d = thea_expr::Declared::default();
        for m in lock(&self.installed).values() {
            m.declare(&mut d);
        }
        for r in lock(&self.running).values().filter(|r| r.broken.is_none()) {
            r.manifest.declare(&mut d);
        }
        d
    }

    /// A running add-on's title.
    pub fn title(&self, name: &str) -> Option<String> {
        lock(&self.running).get(name).map(|r| r.title.clone())
    }

    /// A running add-on's pictures and sounds.
    pub fn files(&self, name: &str) -> Option<Arc<Files>> {
        lock(&self.running).get(name).map(|r| r.files.clone())
    }

    /// Whether an add-on has stopped working and waits to start again
    /// (its members with a window open have been told).
    pub fn is_broken(&self, name: &str) -> bool {
        lock(&self.running).get(name).is_some_and(|r| r.broken.is_some())
    }

    /// The manifest of a running add-on that has `hook`.
    pub fn with_hook(&self, name: &str, hook: Hook) -> Option<Arc<Manifest>> {
        let running = lock(&self.running);
        let r = running.get(name)?;
        (r.broken.is_none() && r.hooks.contains(&hook)).then(|| r.manifest.clone())
    }

    /// The title of a running add-on with a window, for a member to open.
    pub fn window_title(&self, name: &str) -> Option<String> {
        let running = lock(&self.running);
        let r = running.get(name)?;
        (r.broken.is_none() && r.hooks.contains(&Hook::Window)).then(|| r.title.clone())
    }

    /// Ticks every add-on with a window open somewhere; one still busy
    /// with its last tick is skipped.
    pub fn tick(&self, board: &Arc<Board>) {
        let due: Vec<(String, Arc<AtomicBool>)> = lock(&self.running)
            .iter()
            .filter(|(_, r)| r.broken.is_none() && !r.windows.is_empty() && r.hooks.contains(&Hook::Window))
            .filter(|(_, r)| !r.ticking.swap(true, Ordering::AcqRel))
            .map(|(n, r)| (n.clone(), r.ticking.clone()))
            .collect();
        for (name, ticking) in due {
            let board = board.clone();
            tokio::spawn(async move {
                let now = thea_store::now();
                let _ = board.addons.act(&board, &name, move |i| i.tick(now)).await;
                ticking.store(false, Ordering::Release);
            });
        }
    }

    /// A member opened (or closed) an add-on's window.
    pub fn window(&self, name: &str, session: u64, open: bool) {
        if let Some(r) = lock(&self.running).get_mut(name) {
            if open {
                r.windows.insert(session);
            } else {
                r.windows.remove(&session);
            }
        }
    }

    /// Stops every add-on, each after its `shutdown`: when the board
    /// stops, before the database closes.
    pub async fn stop_all(&self) {
        let all: Vec<Running> = std::mem::take(&mut *lock(&self.running)).into_values().collect();
        for r in all {
            stop(r).await;
        }
    }

    /// Makes what runs match the `addons` table and the add-ons' folders.
    pub async fn reconcile(&self, board: &Arc<Board>) {
        let store = &board.store;
        let rows = match store.addons().await {
            Ok(r) => r,
            Err(e) => return warn!("reading the add-ons: {e}"),
        };
        let changed = {
            let dir = folder(&board.config);
            let mut installed = lock(&self.installed);
            let before: Vec<String> = installed.keys().cloned().collect();
            installed.retain(|n, _| rows.iter().any(|r| &r.name == n));
            for r in &rows {
                if let Ok(m) = Manifest::load(&dir.join(&r.name)) {
                    if installed.get(&r.name).is_none_or(|old| **old != m) {
                        installed.insert(r.name.clone(), Arc::new(m));
                    }
                } else {
                    installed.remove(&r.name);
                }
            }
            !installed.keys().eq(before.iter())
        };
        // Screens naming an add-on that came or went are checked again,
        // so the problems show at once (the guide test's C11).
        if changed {
            board.clone().check_screens().await;
        }
        // Stop what is switched off or gone.
        let gone: Vec<(String, Running)> = {
            let mut running = lock(&self.running);
            let names: Vec<String> = running.keys().cloned().collect();
            names
                .into_iter()
                .filter(|n| !rows.iter().any(|r| &r.name == n && r.enabled))
                .filter_map(|n| running.remove(&n).map(|r| (n, r)))
                .collect()
        };
        let mut stopped_any = false;
        for (name, r) in gone {
            let title = r.title.clone();
            // Its windows close, and their members are told why (A7).
            for &session in &r.windows {
                let connection = session as u32;
                board.post(
                    connection,
                    Live::AddOn {
                        addon: name.clone(),
                        out: Out::Close { session },
                    },
                );
                let text = format!("{title} is no longer running on this board.");
                board.post(connection, Live::Notice(Notice::new(NoticeKind::Board, text)));
            }
            stop(r).await;
            info!(addon = %name, "stopped");
            activity::log(store, Entry::new(Kind::Addon, None, format!("{title}: stopped."))).await;
            stopped_any = true;
        }
        // Open screens are drawn again, so a page showing a stopped or
        // removed add-on's values and items loses them at once (S10).
        if (stopped_any || changed)
            && let Err(e) = store.bump_accounts_version().await
        {
            warn!("drawing screens again after add-ons changed: {e}");
        }
        let Ok(host) = &self.host else {
            return;
        };
        // What waits for windows to close, said where the admin looks
        // (`addon list`, thea-conf), not left to look in force (A9, A13).
        let mut waiting: Vec<(String, usize)> = Vec::new();
        for row in rows.iter().filter(|r| r.enabled) {
            let dir = folder(&board.config).join(&row.name);
            let settings = store.addon_settings(&row.name).await.unwrap_or_default();
            let stamp = Stamp {
                files: files_of(&dir),
                granted: row.granted.clone(),
                settings: settings.clone(),
            };
            let (now_runs, retry) = {
                let running = lock(&self.running);
                match running.get(&row.name) {
                    None => (false, true),
                    Some(r) if r.broken.is_some_and(|t| t.elapsed() >= RESTART_AFTER) => (true, true),
                    // A changed add-on waits until nobody has it open.
                    Some(r) if r.stamp != stamp && r.broken.is_none() => {
                        let open = r.windows.len();
                        if open > 0 {
                            waiting.push((row.name.clone(), open));
                        }
                        (true, open == 0)
                    }
                    Some(_) => (true, false),
                }
            };
            if !retry {
                continue;
            }
            let broken = lock(&self.running)
                .get(&row.name)
                .is_some_and(|r| r.broken.is_some());
            if !broken && lock(&self.failed).get(&row.name) == Some(&stamp) {
                continue;
            }
            if stamp.files.is_empty() {
                let _ = store
                    .set_addon_problem(&row.name, "Its folder is missing or empty.")
                    .await;
                lock(&self.failed).insert(row.name.clone(), stamp);
                continue;
            }
            // Checked first, while the old version runs on; then the old
            // one stops (its shutdown done) before the new one's init.
            let mut stopped_old = false;
            let started = match self.load(host, &dir, &row.granted).await {
                Err(e) => Err(e),
                Ok(loaded) => {
                    let files = loaded.1.files.clone();
                    let old = lock(&self.running).remove(&row.name);
                    let windows = old.as_ref().map(|r| r.windows.clone()).unwrap_or_default();
                    if let Some(old) = old {
                        stopped_old = true;
                        stop(old).await;
                    }
                    self.start(board, &row.name, loaded, &settings)
                        .await
                        .map(|(m, h, w, d)| (m, h, w, d, windows, files))
                }
            };
            match started {
                Ok((manifest, hooks, worker, done, windows, files)) => {
                    let (title, version) = (manifest.title.clone(), manifest.version.clone());
                    lock(&self.failed).remove(&row.name);
                    lock(&self.running).insert(
                        row.name.clone(),
                        Running {
                            stamp,
                            version: version.clone(),
                            title: title.clone(),
                            worker: Arc::new(worker),
                            hooks,
                            manifest: Arc::new(manifest),
                            files,
                            windows,
                            ticking: Arc::new(AtomicBool::new(false)),
                            broken: None,
                            done,
                        },
                    );
                    let _ = store.set_addon_problem(&row.name, "").await;
                    info!(addon = %row.name, %version, "started");
                    activity::log(
                        store,
                        Entry::new(Kind::Addon, None, format!("{title}: started, version {version}.")),
                    )
                    .await;
                }
                Err(e) => {
                    let text = sentence(&e);
                    lock(&self.failed).insert(row.name.clone(), stamp);
                    let what = if now_runs && !broken && !stopped_old {
                        format!("{text} The version that ran before keeps running.")
                    } else {
                        text.clone()
                    };
                    warn!(addon = %row.name, "{what}");
                    let _ = store.set_addon_problem(&row.name, &what).await;
                    activity::log(
                        store,
                        Entry::new(
                            Kind::Addon,
                            None,
                            format!("{}: could not start. {what}", row.name),
                        ),
                    )
                    .await;
                }
            }
        }
        for (name, open) in waiting {
            let text = format!(
                "Changed: the change takes effect once nobody has its window open ({open} open now)."
            );
            let _ = store.set_addon_problem(&name, &text).await;
        }
    }

    /// Loads and checks an add-on's component, without starting it.
    async fn load(&self, host: &Host, dir: &Path, granted: &[String]) -> Result<(Host, Loaded), String> {
        let (host, dir, granted) = (host.clone(), dir.to_path_buf(), granted_of(granted));
        tokio::task::spawn_blocking(move || {
            let loaded = host.load(&dir, &granted).map_err(|e| e.to_string())?;
            Ok((host, loaded))
        })
        .await
        .map_err(|e| e.to_string())?
    }

    /// Starts a loaded add-on: its instance, and its `init`.
    #[allow(clippy::type_complexity)]
    async fn start(
        &self,
        board: &Arc<Board>,
        name: &str,
        (host, loaded): (Host, Loaded),
        settings: &BTreeMap<String, String>,
    ) -> Result<(Manifest, Vec<Hook>, Worker, std::sync::mpsc::Receiver<()>), String> {
        let settings = settings.clone();
        let services = BoardServices {
            name: name.to_string(),
            title: name.to_string(),
            flags: Vec::new(),
            recent: BTreeMap::new(),
            board: Arc::downgrade(board),
            runtime: tokio::runtime::Handle::current(),
        };
        let name = name.to_string();
        tokio::task::spawn_blocking(move || {
            let (manifest, hooks) = (loaded.manifest.clone(), loaded.hooks.clone());
            let title = manifest.title.clone();
            let values = loaded.manifest.settings_with(&settings);
            let services = BoardServices {
                title: title.clone(),
                flags: manifest.flags.clone(),
                ..services
            };
            let (worker, done) = Worker::start(&name, host, loaded, Box::new(services), values)?;
            Ok((manifest, hooks, worker, done))
        })
        .await
        .map_err(|e| e.to_string())?
    }
}

/// Checks the add-ons every second, for as long as the board is there.
pub async fn run(board: Weak<Board>) {
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    loop {
        tick.tick().await;
        let Some(b) = board.upgrade() else {
            return;
        };
        b.addons.reconcile(&b).await;
        b.addons.tick(&b);
    }
}

/// The most a notice from an add-on may say, in characters.
const MAX_NOTICE: usize = 500;

/// Does what an add-on asked for members: its windows' changes go to the
/// members' sessions, notices to whom they are for.
fn dispatch(board: &Board, name: &str, out: Vec<Out>) {
    // Signed with the add-on's title, so a member can tell who speaks (C2).
    let title = board.addons.title(name).unwrap_or_else(|| name.to_string());
    let notice = |text: &str| {
        let text: String = text.chars().take(MAX_NOTICE).collect();
        Live::Notice(Notice::new(NoticeKind::Board, format!("{title}: {text}")))
    };
    for o in out {
        if matches!(
            o,
            Out::NotifyVisitor { .. } | Out::NotifyMember { .. } | Out::NotifyEveryone { .. }
        ) {
            let mut all = lock(&board.addons.notices);
            if let Err(e) = within(all.entry(name.to_string()).or_default(), "notices") {
                warn!(addon = name, "a notice not shown: {e}");
                continue;
            }
        }
        match o {
            Out::Show { session, .. }
            | Out::Close { session }
            | Out::Goto { session, .. }
            | Out::PlaySound { session, .. } => {
                board.post(
                    session as u32,
                    Live::AddOn {
                        addon: name.to_string(),
                        out: o,
                    },
                );
            }
            Out::NotifyVisitor { session, text } => {
                board.post(session as u32, notice(&text));
            }
            Out::NotifyMember { member, text } => {
                board.post_user(Some(member), &notice(&text));
            }
            Out::NotifyEveryone { text } => {
                board.post_user(None, &notice(&text));
            }
        }
    }
}

/// The most an add-on's notes may take, keys and values, in bytes.
const MAX_NOTES: i64 = 16 * 1024 * 1024;

/// The most credits an add-on gives or takes in one go.
const MAX_CREDITS: i64 = 1_000_000;

/// The board's side of the capabilities, for one add-on. It runs on the
/// add-on's thread, so it waits for the database there.
struct BoardServices {
    name: String,
    title: String,
    /// The flags its manifest lists: the only ones it may set or clear.
    flags: Vec<String>,
    /// When it last did each limited thing ([`LIMITS`]).
    recent: BTreeMap<&'static str, std::collections::VecDeque<Instant>>,
    board: Weak<Board>,
    runtime: tokio::runtime::Handle,
}

/// How often an add-on may do each thing that reaches people or the
/// logs, in a minute: so one cannot fill a mailbox or the activity log
/// (the guide test's C10).
const LIMITS: [(&str, usize); 5] = [
    ("letters", 10),
    ("activity lines", 30),
    ("credit changes", 60),
    ("flag changes", 60),
    ("notices", 30),
];

/// Whether one more `what` fits in the last minute's `recent`; notes it.
fn within(
    recent: &mut BTreeMap<&'static str, std::collections::VecDeque<Instant>>,
    what: &'static str,
) -> Result<(), String> {
    let most = LIMITS
        .iter()
        .find(|(w, _)| *w == what)
        .map_or(usize::MAX, |(_, n)| *n);
    let times = recent.entry(what).or_default();
    let now = Instant::now();
    while times
        .front()
        .is_some_and(|t| now.duration_since(*t) >= Duration::from_secs(60))
    {
        times.pop_front();
    }
    if times.len() >= most {
        return Err(format!("at most {most} {what} a minute"));
    }
    times.push_back(now);
    Ok(())
}

impl BoardServices {
    fn on<T>(&self, f: impl AsyncFnOnce(&Board) -> T) -> Option<T> {
        let b = self.board.upgrade()?;
        Some(self.runtime.block_on(f(&b)))
    }
}

fn member_of(u: thea_store::User) -> Member {
    Member {
        id: u.id,
        username: u.username,
        admin: u.admin,
    }
}

impl Services for BoardServices {
    fn log(&mut self, level: Level, text: &str) {
        match level {
            Level::Info => info!(addon = %self.name, "{text}"),
            Level::Warn => warn!(addon = %self.name, "{text}"),
        }
    }

    fn activity(&mut self, text: &str) {
        if let Err(e) = within(&mut self.recent, "activity lines") {
            return warn!(addon = %self.name, "not written to the activity log: {e}");
        }
        let line = format!("{}: {}", self.title, text.chars().take(500).collect::<String>());
        self.on(async |b| activity::log(&b.store, Entry::new(Kind::Addon, None, line)).await);
    }

    fn now(&self) -> i64 {
        thea_store::now()
    }

    fn zone(&self) -> String {
        self.on(async |b| {
            crate::scheduler::board_time_zone(&b.store)
                .await
                .iana_name()
                .unwrap_or("UTC")
                .to_string()
        })
        .unwrap_or_else(|| "UTC".into())
    }

    fn get(&mut self, member: Option<i64>, key: &str) -> Option<String> {
        let name = self.name.clone();
        self.on(async |b| b.store.addon_note(&name, member, key).await.ok().flatten())
            .flatten()
    }

    fn set(&mut self, member: Option<i64>, key: &str, value: &str) -> Result<(), String> {
        let name = self.name.clone();
        self.on(async |b| {
            let used = b.store.addon_notes_size(&name).await.map_err(|e| e.to_string())?;
            let adding = i64::try_from(key.len() + value.len()).unwrap_or(i64::MAX);
            if used.saturating_add(adding) > MAX_NOTES {
                return Err("its notes are full (16 MB): delete some first".to_string());
            }
            b.store
                .set_addon_note(&name, member, key, value)
                .await
                .map_err(|e| {
                    warn!(addon = %name, "keeping a note: {e}");
                    "the board could not keep the note".to_string()
                })
        })
        .unwrap_or_else(|| Err("the board is stopping".into()))
    }

    fn delete(&mut self, member: Option<i64>, key: &str) {
        let name = self.name.clone();
        self.on(async |b| {
            let _ = b.store.delete_addon_note(&name, member, key).await;
        });
    }

    fn keys(&mut self, prefix: &str) -> Vec<String> {
        let name = self.name.clone();
        self.on(async |b| b.store.addon_note_keys(&name, prefix).await.unwrap_or_default())
            .unwrap_or_default()
    }

    fn window_open(&mut self, session: u64) -> bool {
        self.board.upgrade().is_some_and(|b| {
            lock(&b.addons.running)
                .get(&self.name)
                .is_some_and(|r| r.windows.contains(&session))
        })
    }

    fn member(&mut self, id: i64) -> Option<Member> {
        self.on(async |b| b.store.user(id).await.ok().flatten().map(member_of))
            .flatten()
    }

    fn by_username(&mut self, username: &str) -> Option<Member> {
        self.on(async |b| {
            b.store
                .user_by_username(username)
                .await
                .ok()
                .flatten()
                .map(member_of)
        })
        .flatten()
    }

    fn has_flag(&mut self, member: i64, flag: &str) -> bool {
        let flag = flag.to_ascii_lowercase();
        self.on(async |b| {
            b.store
                .flags_of(member)
                .await
                .map(|f| f.contains(&flag))
                .unwrap_or(false)
        })
        .unwrap_or(false)
    }

    fn set_flag(&mut self, member: i64, flag: &str, on: bool) -> Result<(), String> {
        let flag = flag.trim().to_ascii_lowercase();
        if !self.flags.contains(&flag) {
            return Err(if self.flags.is_empty() {
                "it lists no flags in addon.toml, so it may set none".to_string()
            } else {
                format!("it may set only the flags it lists: {}", self.flags.join(", "))
            });
        }
        within(&mut self.recent, "flag changes")?;
        let flag = flag.as_str();
        let title = self.title.clone();
        self.on(async |b| {
            let r = if on {
                b.store.add_flag(member, flag).await
            } else {
                b.store.remove_flag(member, flag).await
            };
            let changed = r.map_err(|e| e.to_string())?;
            if changed {
                let what = if on { "gave" } else { "took" };
                activity::log(
                    &b.store,
                    Entry::new(
                        Kind::Addon,
                        Some(member),
                        format!("{title} {what} the flag {flag}"),
                    ),
                )
                .await;
            }
            Ok(())
        })
        .unwrap_or_else(|| Err("the board is stopping".into()))
    }

    fn balance(&mut self, member: i64) -> i64 {
        self.on(async |b| b.store.balance(member).await.unwrap_or(0))
            .unwrap_or(0)
    }

    fn give(&mut self, member: i64, amount: i64, reason: &str) -> Result<i64, String> {
        if amount.abs() > MAX_CREDITS {
            return Err(format!("at most {MAX_CREDITS} credits at a time"));
        }
        within(&mut self.recent, "credit changes")?;
        let title = self.title.clone();
        let reason: String = reason.chars().take(200).collect();
        self.on(async |b| {
            let before = b.store.balance(member).await.map_err(|e| e.to_string())?;
            if amount == 0 {
                return Ok(before);
            }
            let why = format!("{title}: {reason}");
            let n = b
                .store
                .add_credits(member, amount, thea_store::credits::Source::Addon, &why)
                .await
                .map_err(|e| e.to_string())?;
            // What changed, not what was asked: a take stops at nothing (A18).
            let changed = n - before;
            if changed != 0 {
                let sign = if changed > 0 { "+" } else { "-" };
                let what = format!(
                    "{sign}{} from {why}",
                    crate::words::count(changed.unsigned_abs(), "credit", "credits")
                );
                activity::log(&b.store, Entry::new(Kind::Credit, Some(member), what.clone())).await;
                // The member hears of it, with the reason (C12).
                b.post_user(Some(member), &Live::Notice(Notice::new(NoticeKind::Board, what)));
            }
            Ok(n)
        })
        .unwrap_or_else(|| Err("the board is stopping".into()))
    }

    fn mail(&mut self, member: i64, subject: &str, body: &str) -> Result<(), String> {
        within(&mut self.recent, "letters")?;
        let title = self.title.clone();
        self.on(async |b| {
            let u = b
                .store
                .user(member)
                .await
                .map_err(|e| e.to_string())?
                .ok_or("there is no such member")?;
            let body = crate::mail::body(&format!("{body}\n\n— {title}"));
            let subject: String = subject.chars().take(120).collect();
            crate::mail::system_mail(b, u.id, &u.username, &subject, &body).await;
            activity::log(
                &b.store,
                Entry::new(
                    Kind::Addon,
                    Some(u.id),
                    format!("{title} mailed {}: {subject}", u.username),
                ),
            )
            .await;
            Ok(())
        })
        .unwrap_or_else(|| Err("the board is stopping".into()))
    }
}
