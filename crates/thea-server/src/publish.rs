//! Putting screens live (plan-m10.md 10.7, D-93): the screen builder
//! saves to a draft in `screen-drafts/` beside the board's settings, which
//! members never see; publishing puts the draft in the screens folder in
//! one step (live reload shows it at once) and keeps it in
//! `screen-history/<screen>/`, the last [`KEEP`] of each. A draft may be
//! set to publish at a time; the running board does that (D-89: only while
//! it is open), and on opening publishes any whose time passed while it
//! was closed.

use std::path::{Path, PathBuf};

use thea_screen::package::Package;
use thea_store::Store;
use thea_store::activity::{Entry, Kind};

use crate::config::Config;

/// How many published versions of each screen are kept.
pub const KEEP: usize = 20;

/// Where a board keeps its screens, drafts and their history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Places {
    /// The screens members see.
    pub screens: PathBuf,
    /// Drafts, one packed file each: `screen-drafts/main.screen`.
    pub drafts: PathBuf,
    /// Published versions: `screen-history/main/1765800000.screen`.
    pub history: PathBuf,
}

/// One published version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    /// When it was published (Unix seconds).
    pub at: i64,
    pub path: PathBuf,
}

impl Places {
    /// The places of the board `config` belongs to.
    pub fn of(config: &Config) -> Places {
        Places {
            screens: config.path(&config.paths.screens),
            drafts: config.dir.join("screen-drafts"),
            history: config.dir.join("screen-history"),
        }
    }

    pub fn published(&self, name: &str) -> PathBuf {
        self.screens.join(format!("{name}.screen"))
    }

    pub fn draft(&self, name: &str) -> PathBuf {
        self.drafts.join(format!("{name}.screen"))
    }

    /// The file saying when a draft is to be published.
    fn schedule_file(&self, name: &str) -> PathBuf {
        self.drafts.join(format!("{name}.publish-at"))
    }

    fn history_of(&self, name: &str) -> PathBuf {
        self.history.join(name)
    }

    /// The published versions of `name`, newest first.
    pub fn history(&self, name: &str) -> Vec<Version> {
        let mut out: Vec<Version> = std::fs::read_dir(self.history_of(name))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let file = e.file_name();
                let at = file.to_str()?.strip_suffix(".screen")?.parse().ok()?;
                Some(Version { at, path: e.path() })
            })
            .collect();
        out.sort_by_key(|v| std::cmp::Reverse(v.at));
        out
    }

    /// When the draft of `name` is set to be published, if it is.
    pub fn scheduled(&self, name: &str) -> Option<i64> {
        std::fs::read_to_string(self.schedule_file(name))
            .ok()?
            .trim()
            .parse()
            .ok()
    }

    /// Sets the draft of `name` to be published at `at`, or (with none)
    /// not any more.
    pub fn schedule(&self, name: &str, at: Option<i64>) -> Result<(), String> {
        let file = self.schedule_file(name);
        match at {
            Some(at) => {
                if !self.draft(name).is_file() {
                    return Err(format!("{name} has no draft to publish"));
                }
                write_atomically(&file, at.to_string().as_bytes())
            }
            None => remove_if_there(&file),
        }
    }

    /// Every draft set to be published, with when.
    pub fn all_scheduled(&self) -> Vec<(String, i64)> {
        let mut out = Vec::new();
        walk(&self.drafts, &self.drafts, &mut |rel| {
            if let Some(name) = rel.strip_suffix(".publish-at")
                && let Some(at) = self.scheduled(name)
            {
                out.push((name.to_string(), at));
            }
        });
        out.sort();
        out
    }

    /// Puts `pkg` live as screen `name` at time `now`: written in the form
    /// the published screen has (one file, or a folder), swapped in whole;
    /// kept in the history (with the version it replaces, the first time);
    /// the draft and any set time gone.
    pub fn publish(&self, name: &str, pkg: &Package, now: i64) -> Result<(), String> {
        let live = self.published(name);
        // The screen as it is, when no version kept has it: the one before
        // the first publish here, or one changed by hand since.
        if let Ok(old) = Package::load(&live) {
            let newest = self.history(name).into_iter().next();
            let kept = newest
                .as_ref()
                .and_then(|v| Package::load(&v.path).ok())
                .is_some_and(|k| same(&k, &old));
            if !kept {
                let changed = changed_at(&live).unwrap_or(now - 1);
                let after = newest.map_or(i64::MIN, |v| v.at + 1);
                self.keep(name, &old, changed.max(after).min(now - 1))?;
            }
        }
        if let Some(parent) = live.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        let part = live.with_extension("screen.part");
        let _ = std::fs::remove_dir_all(&part);
        let _ = std::fs::remove_file(&part);
        if live.is_dir() {
            pkg.write_unpacked(&part).map_err(|e| e.to_string())?;
            // Swapped in one step, so the board never sees it half there.
            rustix::fs::renameat_with(
                rustix::fs::CWD,
                &part,
                rustix::fs::CWD,
                &live,
                rustix::fs::RenameFlags::EXCHANGE,
            )
            .map_err(|e| format!("{}: {e}", live.display()))?;
            let _ = std::fs::remove_dir_all(&part);
        } else {
            pkg.write_packed(&part).map_err(|e| e.to_string())?;
            std::fs::rename(&part, &live).map_err(|e| format!("{}: {e}", live.display()))?;
        }
        self.keep(name, pkg, now)?;
        remove_if_there(&self.draft(name))?;
        remove_if_there(&self.schedule_file(name))?;
        Ok(())
    }

    /// Whether the published `name` is other than the newest version kept:
    /// changed by hand (or by anything else that keeps no version) since
    /// it was last published here.
    pub fn changed_since_published(&self, name: &str) -> bool {
        let Ok(live) = Package::load(&self.published(name)) else {
            return false;
        };
        match self.history(name).first() {
            None => false,
            Some(v) => Package::load(&v.path).map_or(true, |k| !same(&k, &live)),
        }
    }

    /// Takes screen `name` off the board at time `now`: the live version
    /// is kept in the history first (so it can be put back), then it, the
    /// draft and any set time go. Says whether it was published.
    pub fn delete(&self, name: &str, now: i64) -> Result<bool, String> {
        let live = self.published(name);
        let was = live.exists();
        if was {
            let old = Package::load(&live).map_err(|e| format!("{}: {e}", live.display()))?;
            self.keep(name, &old, now)?;
            if live.is_dir() {
                std::fs::remove_dir_all(&live).map_err(|e| format!("{}: {e}", live.display()))?;
            } else {
                remove_if_there(&live)?;
            }
        }
        remove_if_there(&self.draft(name))?;
        remove_if_there(&self.schedule_file(name))?;
        Ok(was)
    }

    /// Adds a version to the history and lets the oldest go past [`KEEP`].
    fn keep(&self, name: &str, pkg: &Package, at: i64) -> Result<(), String> {
        let dir = self.history_of(name);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let file = dir.join(format!("{at}.screen"));
        let part = dir.join(format!("{at}.screen.part"));
        pkg.write_packed(&part).map_err(|e| e.to_string())?;
        std::fs::rename(&part, &file).map_err(|e| format!("{}: {e}", file.display()))?;
        for old in self.history(name).into_iter().skip(KEEP) {
            let _ = std::fs::remove_file(old.path);
        }
        Ok(())
    }
}

/// Whether two packages are the same screen with the same files
/// (comments aside).
fn same(a: &Package, b: &Package) -> bool {
    a.screen == b.screen && a.assets == b.assets
}

/// When the screen at `path` (a file, or a folder of them) last changed.
fn changed_at(path: &Path) -> Option<i64> {
    let secs = |p: &Path| {
        std::fs::metadata(p)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
    };
    let mut newest = secs(path);
    if path.is_dir() {
        walk(path, path, &mut |rel| newest = newest.max(secs(&path.join(rel))));
    }
    newest
}

/// Calls `f` with each file under `dir`, by its path from `root`.
fn walk(root: &Path, dir: &Path, f: &mut dyn FnMut(&str)) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = e.path();
        if path.is_dir() {
            walk(root, &path, f);
        } else if let Ok(rel) = path.strip_prefix(root)
            && let Some(rel) = rel.to_str()
        {
            f(rel);
        }
    }
}

fn write_atomically(file: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let part = file.with_extension("part");
    std::fs::write(&part, data).map_err(|e| format!("{}: {e}", part.display()))?;
    std::fs::rename(&part, file).map_err(|e| format!("{}: {e}", file.display()))
}

fn remove_if_there(file: &Path) -> Result<(), String> {
    match std::fs::remove_file(file) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{}: {e}", file.display())),
    }
}

/// The screens a board can't do without: those shown before signing in,
/// the one after it, the one when time runs out, and its home screen.
pub fn needed(home: &str) -> Vec<String> {
    let mut v: Vec<String> = crate::session::OPEN.iter().map(|s| s.to_string()).collect();
    v.push("welcome".into());
    v.push(crate::session::clock::OUT_OF_TIME.into());
    v.push(home.to_string());
    v
}

/// Whether `pkg` may go live as `name` with nobody there to say "publish
/// anyway": as the builder's Publish, nothing a screen reader can't say
/// (D-95), and no problem the board finds; or why not.
pub fn ready(
    folder: &thea_screen::Folder,
    name: &str,
    pkg: &Package,
    known: Option<&crate::screen_check::Known>,
) -> Result<(), String> {
    match thea_screen::spoken::unspoken(&pkg.screen) {
        0 => {}
        1 => return Err("1 thing on it needs words for screen readers".into()),
        n => return Err(format!("{n} things on it need words for screen readers")),
    }
    let found = crate::screen_check::check_draft(folder, name, pkg, known);
    match found.len() {
        0 => Ok(()),
        1 => Err(format!("the board found a problem in it: {}", found[0])),
        n => Err(format!(
            "the board found {n} problems in it: {}",
            found.join("; ")
        )),
    }
}

/// A scheduler tick more than this late means the board was closed.
const LATE: i64 = 120;

/// Publishes the drafts whose set time has come (the scheduler calls
/// this). Says, and notes in the activity log, what it did.
pub async fn publish_due(store: &Store, config: &Config, now: i64) -> Vec<String> {
    let places = Places::of(config);
    let due: Vec<(String, i64)> = places
        .all_scheduled()
        .into_iter()
        .filter(|(_, at)| *at <= now)
        .collect();
    if due.is_empty() {
        return Vec::new();
    }
    let tz = crate::scheduler::board_time_zone(store).await;
    let known = crate::screen_check::Known::read(store, config).await;
    let folder = thea_screen::Folder::new(&places.screens);
    let mut said = Vec::new();
    for (name, at) in due {
        let text = match Package::load(&places.draft(&name))
            .map_err(|e| e.to_string())
            .and_then(|pkg| {
                ready(&folder, &name, &pkg, known.as_ref())?;
                places.publish(&name, &pkg, now)
            }) {
            Ok(()) if now - at > LATE => format!(
                "published the screen {name}, set for {} while the board was closed",
                crate::scheduler::when(at, &tz)
            ),
            Ok(()) => format!("published the screen {name} at its set time"),
            Err(e) => {
                // Not tried again every tick: the set time is dropped, the
                // draft stays.
                let _ = places.schedule(&name, None);
                format!("did not publish the screen {name} at its set time: {e}. It stays a draft")
            }
        };
        let _ = store
            .log_activity(&Entry::new(Kind::Screen, None, text.clone()))
            .await;
        said.push(text);
    }
    said
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn places(root: &Path) -> Places {
        Places {
            screens: root.join("screens"),
            drafts: root.join("screen-drafts"),
            history: root.join("screen-history"),
        }
    }

    fn screen(title: &str) -> Package {
        Package::from_source(
            Path::new("t"),
            &format!(r##"(format: 1, title: {title:?}, background: Solid("#000000"))"##),
        )
        .unwrap()
    }

    #[test]
    fn a_screen_changed_by_hand_is_kept_before_it_is_replaced() {
        let tmp = tempfile::tempdir().unwrap();
        let p = places(tmp.path());
        std::fs::create_dir_all(&p.screens).unwrap();
        p.publish("arr", &screen("One"), 1000).unwrap();
        assert!(!p.changed_since_published("arr"));
        screen("By hand").write_packed(&p.published("arr")).unwrap();
        assert!(p.changed_since_published("arr"));
        p.publish("arr", &screen("Two"), 5000).unwrap();
        let titles: Vec<String> = p
            .history("arr")
            .iter()
            .map(|v| Package::load(&v.path).unwrap().screen.title)
            .collect();
        assert_eq!(titles, ["Two", "By hand", "One"]);
        // Publishing again keeps no extra copy of the same screen.
        p.publish("arr", &screen("Three"), 6000).unwrap();
        assert_eq!(p.history("arr").len(), 4);
    }

    #[test]
    fn a_deleted_screen_stays_in_its_history() {
        let tmp = tempfile::tempdir().unwrap();
        let p = places(tmp.path());
        std::fs::create_dir_all(&p.screens).unwrap();
        std::fs::create_dir_all(&p.drafts).unwrap();
        screen("Live").write_packed(&p.published("games")).unwrap();
        screen("Draft").write_packed(&p.draft("games")).unwrap();
        p.schedule("games", Some(9000)).unwrap();
        assert!(p.delete("games", 3000).unwrap());
        assert!(!p.published("games").exists());
        assert!(!p.draft("games").exists());
        assert!(p.all_scheduled().is_empty());
        let h = p.history("games");
        assert_eq!(h.len(), 1);
        assert_eq!(Package::load(&h[0].path).unwrap().screen.title, "Live");
        // A draft never published: only the draft goes.
        screen("New").write_packed(&p.draft("fresh")).unwrap();
        assert!(!p.delete("fresh", 3001).unwrap());
        assert!(!p.draft("fresh").exists());
        assert!(needed("main").contains(&"sign_in".to_string()));
        assert!(needed("main").contains(&"main".to_string()));
    }

    #[test]
    fn publishing_keeps_the_history_and_clears_the_draft() {
        let tmp = tempfile::tempdir().unwrap();
        let p = places(tmp.path());
        std::fs::create_dir_all(&p.screens).unwrap();
        screen("Before").write_packed(&p.published("main")).unwrap();
        std::fs::create_dir_all(&p.drafts).unwrap();
        screen("Draft").write_packed(&p.draft("main")).unwrap();
        p.schedule("main", Some(5000)).unwrap();
        assert_eq!(p.all_scheduled(), [("main".to_string(), 5000)]);

        p.publish("main", &screen("One"), 1000).unwrap();
        assert_eq!(Package::load(&p.published("main")).unwrap().screen.title, "One");
        assert!(!p.draft("main").exists(), "the draft is gone");
        assert_eq!(p.scheduled("main"), None, "and its set time");
        let h = p.history("main");
        assert_eq!(h.len(), 2, "the new version and the one it replaced");
        assert_eq!(h[0].at, 1000);
        assert_eq!(Package::load(&h[1].path).unwrap().screen.title, "Before");

        for i in 0..30 {
            p.publish("main", &screen(&format!("v{i}")), 2000 + i).unwrap();
        }
        let h = p.history("main");
        assert_eq!(h.len(), KEEP);
        assert_eq!(h[0].at, 2029);
    }

    #[test]
    fn a_folder_screen_stays_a_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let p = places(tmp.path());
        std::fs::create_dir_all(p.screens.join("admin")).unwrap();
        screen("Old")
            .write_unpacked(&p.published("admin/console"))
            .unwrap();
        p.publish("admin/console", &screen("New"), 100).unwrap();
        assert!(p.published("admin/console").is_dir());
        assert_eq!(
            Package::load(&p.published("admin/console")).unwrap().screen.title,
            "New"
        );
        assert!(!p.screens.join("admin/console.screen.part").exists());
        // A screen in a folder can be set to publish too.
        std::fs::create_dir_all(p.drafts.join("admin")).unwrap();
        screen("D").write_packed(&p.draft("admin/console")).unwrap();
        p.schedule("admin/console", Some(7)).unwrap();
        assert_eq!(p.all_scheduled(), [("admin/console".to_string(), 7)]);
        assert!(p.schedule("nothing", Some(7)).is_err(), "no draft, no set time");
    }

    #[tokio::test]
    async fn the_board_publishes_at_the_set_time_and_says_when_late() {
        let tmp = tempfile::tempdir().unwrap();
        let config = Config::parse("[board]\nname = \"T\"\n", tmp.path()).unwrap();
        let store = Store::open(&tmp.path().join("board.db")).await.unwrap();
        let p = Places::of(&config);
        std::fs::create_dir_all(&p.drafts).unwrap();
        screen("Soon").write_packed(&p.draft("soon")).unwrap();
        p.schedule("soon", Some(1000)).unwrap();
        screen("Late").write_packed(&p.draft("late")).unwrap();
        p.schedule("late", Some(500)).unwrap();

        assert!(
            publish_due(&store, &config, 999).await.len() == 1,
            "only the late one is due"
        );
        let said = publish_due(&store, &config, 1030).await;
        assert_eq!(said, ["published the screen soon at its set time"]);
        assert!(publish_due(&store, &config, 1060).await.is_empty(), "once each");
        assert_eq!(Package::load(&p.published("soon")).unwrap().screen.title, "Soon");
        let log = store
            .activity(&thea_store::activity::Filter::default())
            .await
            .unwrap();
        let texts: Vec<&str> = log.iter().map(|r| r.text.as_str()).collect();
        assert!(
            texts
                .iter()
                .any(|t| t.contains("late, set for") && t.contains("while the board was closed")),
            "{texts:?}"
        );
    }

    #[tokio::test]
    async fn the_set_time_publishes_only_what_publish_would() {
        let tmp = tempfile::tempdir().unwrap();
        let config = Config::parse("[board]\nname = \"T\"\n", tmp.path()).unwrap();
        let store = Store::open(&tmp.path().join("board.db")).await.unwrap();
        let p = Places::of(&config);
        std::fs::create_dir_all(&p.drafts).unwrap();
        let with = |items: &str| {
            Package::from_source(
                Path::new("t"),
                &format!(r##"(format: 1, title: "Lab", background: Solid("#000000"), items: [{items}])"##),
            )
            .unwrap()
        };
        // A hotspot with no words: a screen reader can say nothing for it.
        with(r#"Button(rect: (0, 0, 9, 9), style: Hotspot, actions: [])"#)
            .write_packed(&p.draft("mute"))
            .unwrap();
        p.schedule("mute", Some(100)).unwrap();
        // A button to a screen that isn't there.
        with(r#"Button(rect: (0, 0, 9, 9), style: Raised(caption: "Go"), actions: [Goto("nowhere")])"#)
            .write_packed(&p.draft("lost"))
            .unwrap();
        p.schedule("lost", Some(100)).unwrap();

        let said = publish_due(&store, &config, 130).await;
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(
            said[0].contains("lost") && said[0].contains("problem"),
            "{said:?}"
        );
        assert!(
            said[1].contains("mute") && said[1].contains("screen readers"),
            "{said:?}"
        );
        for name in ["mute", "lost"] {
            assert!(!p.published(name).exists(), "{name} is not live");
            assert!(p.draft(name).exists(), "{name} stays a draft");
            assert_eq!(p.scheduled(name), None, "and isn't tried every tick");
        }
    }
}
