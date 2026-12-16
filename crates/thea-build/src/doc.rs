//! The screen being built: the screen itself, its pictures and sounds, what
//! the builder keeps for itself, and undo (plan-m10.md 10.2, 10.6). The
//! builder saves to a **draft** members never see (D-93); publishing is
//! 10.7's.

use crate::snap::SnapBox;
use crate::tree::{self, ItemPath, Mark};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use thea_screen::package::Package;
use thea_screen::types::Screen;

/// How many steps undo goes back.
const UNDO_STEPS: usize = 500;

/// Where a board keeps its screens, and the builder its drafts.
#[derive(Debug, Clone)]
pub struct Dirs {
    /// The board's screens: what members see.
    pub screens: PathBuf,
    /// Drafts, one packed file per screen: `screen-drafts/main.screen`.
    pub drafts: PathBuf,
    /// Layouts new screens start from (10.5): `screen-layouts/menu.screen`.
    pub layouts: PathBuf,
    /// Published versions (10.7): `screen-history/main/1765800000.screen`.
    pub history: PathBuf,
    /// The board's folder.
    pub board: PathBuf,
}

impl Dirs {
    /// The folders of the board in `board` (the folder holding
    /// `thea-server.toml`, or that file).
    pub fn of_board(board: &Path) -> Result<Dirs, String> {
        let file = if board.is_dir() {
            board.join("thea-server.toml")
        } else {
            board.to_path_buf()
        };
        let config = thea_server::config::Config::load(&file)?;
        let dir = file.parent().map(Path::to_path_buf).unwrap_or_default();
        Ok(Dirs {
            screens: config.path(&config.paths.screens),
            drafts: dir.join("screen-drafts"),
            layouts: dir.join("screen-layouts"),
            history: dir.join("screen-history"),
            board: dir,
        })
    }

    /// The same places, as the board's publishing sees them.
    pub fn places(&self) -> thea_server::publish::Places {
        thea_server::publish::Places {
            screens: self.screens.clone(),
            drafts: self.drafts.clone(),
            history: self.history.clone(),
        }
    }

    /// The published screen `name`, as one file or a folder.
    pub fn published(&self, name: &str) -> PathBuf {
        self.screens.join(format!("{name}.screen"))
    }

    pub fn draft(&self, name: &str) -> PathBuf {
        self.drafts.join(format!("{name}.screen"))
    }

    pub fn layout(&self, name: &str) -> PathBuf {
        self.layouts.join(format!("{name}.screen"))
    }

    /// The board's own layouts, by name.
    pub fn layout_names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.layouts)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                e.file_name()
                    .to_str()?
                    .strip_suffix(".screen")
                    .filter(|n| valid_name(n))
                    .map(str::to_string)
            })
            .collect();
        names.sort();
        names
    }
}

/// Whether `name` can be a screen's name: letters, digits, `_` and `-`,
/// with `/` between folders.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.split('/').all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
        && Path::new(name)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

/// The builder's own settings for a screen, kept in `builder.ron` in its
/// package; the board never reads them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Extras {
    pub grid: Grid,
    /// Snap to other items' edges and middles, the canvas and guides.
    pub snap_items: bool,
    /// Guide lines dragged out of the rulers: x of each line down, y of
    /// each line across.
    pub guides_x: Vec<i32>,
    pub guides_y: Vec<i32>,
    /// Snap boxes (10.5), drawn bottom first.
    pub boxes: Vec<SnapBox>,
    /// Items hidden, locked or folded in the builder (10.6).
    pub marks: Vec<Mark>,
}

impl Default for Extras {
    fn default() -> Extras {
        Extras {
            grid: Grid::default(),
            snap_items: true,
            guides_x: Vec::new(),
            guides_y: Vec::new(),
            boxes: Vec::new(),
            marks: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Grid {
    /// Canvas units between lines.
    pub size: u32,
    pub show: bool,
    pub snap: bool,
}

impl Default for Grid {
    fn default() -> Grid {
        Grid {
            size: 20,
            show: true,
            snap: true,
        }
    }
}

/// One undo step: the screen and its snap boxes as they were, its files
/// too when the step changed them (Files tab), and what the change was
/// called.
#[derive(Debug, Clone)]
struct Step {
    screen: Screen,
    boxes: Vec<SnapBox>,
    assets: Option<BTreeMap<String, Vec<u8>>>,
    what: String,
}

/// The screen on the builder's canvas.
#[derive(Debug)]
pub struct Document {
    pub name: String,
    pub screen: Screen,
    pub assets: BTreeMap<String, Vec<u8>>,
    pub extras: Extras,
    /// Changed since it was last saved.
    pub dirty: bool,
    /// Opened from a draft, not the published screen.
    pub draft: bool,
    /// Its `screen.ron` had comments, which writing it again loses (the
    /// builder says so once).
    pub had_comments: bool,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// What the last step was made by, when more of the same may join it.
    joining: Option<String>,
    /// The screen as last saved (or opened), so undoing back to it is
    /// unchanged again.
    clean: Option<Box<Clean>>,
}

/// A document as saved: its screen, the builder's settings and its files
/// (by name and size: their bytes only change with a name or a step).
#[derive(Debug, PartialEq)]
struct Clean {
    screen: Screen,
    extras: Extras,
    files: Vec<(String, usize)>,
}

fn files_of(assets: &BTreeMap<String, Vec<u8>>) -> Vec<(String, usize)> {
    assets.iter().map(|(n, b)| (n.clone(), b.len())).collect()
}

impl Document {
    /// Moves the builder's marks to where their items went.
    fn follow(&mut self, old: &Screen) {
        if !self.extras.marks.is_empty() {
            self.extras.marks = tree::follow(old, &self.screen, &self.extras.marks);
        }
    }

    /// Changes an item's mark (hide, lock, fold): saved, but no undo step.
    pub fn mark(&mut self, path: &ItemPath, f: impl FnOnce(&mut Mark)) {
        let marks = &mut self.extras.marks;
        let i = match marks.iter().position(|m| &m.path == path) {
            Some(i) => i,
            None => {
                marks.push(Mark {
                    path: path.clone(),
                    ..Mark::default()
                });
                marks.len() - 1
            }
        };
        f(&mut marks[i]);
        if marks[i].is_blank() {
            marks.remove(i);
        }
        self.dirty = true;
    }

    /// Hidden from the canvas, by its own mark or its group's.
    pub fn hidden(&self, path: &ItemPath) -> bool {
        tree::hidden(&self.extras.marks, path)
    }

    /// Locked against the mouse and the arrow keys.
    pub fn locked(&self, path: &ItemPath) -> bool {
        tree::locked(&self.extras.marks, path)
    }

    /// Left alone by clicks on the canvas: hidden or locked.
    pub fn untouchable(&self, path: &ItemPath) -> bool {
        self.hidden(path) || self.locked(path)
    }

    /// An item's own mark.
    pub fn mark_of(&self, path: &ItemPath) -> Mark {
        self.extras
            .marks
            .iter()
            .find(|m| &m.path == path)
            .cloned()
            .unwrap_or_default()
    }

    /// A new, empty screen.
    pub fn blank(name: &str) -> Document {
        let screen: Screen =
            thea_screen::package::parse(Path::new(name), r##"(format: 1, background: Solid("#202030"))"##)
                .unwrap_or_else(|_| unreachable!("the blank screen parses"));
        Document {
            name: name.to_string(),
            screen,
            assets: BTreeMap::new(),
            extras: Extras::default(),
            dirty: true,
            draft: true,
            had_comments: false,
            undo: Vec::new(),
            redo: Vec::new(),
            joining: None,
            clean: None,
        }
    }

    /// Opens screen `name`: its draft if it has one, else the published
    /// screen.
    pub fn open(dirs: &Dirs, name: &str) -> Result<Document, String> {
        if !valid_name(name) {
            return Err(format!("{name:?} is not a screen name"));
        }
        let draft = dirs.draft(name);
        let (path, is_draft) = if draft.exists() {
            (draft, true)
        } else {
            (dirs.published(name), false)
        };
        let pkg = Package::load(&path).map_err(|e| e.to_string())?;
        Ok(Document::from_package(name, pkg, is_draft))
    }

    pub fn from_package(name: &str, pkg: Package, draft: bool) -> Document {
        let extras = pkg
            .builder
            .as_deref()
            .and_then(|b| ron::from_str(b).ok())
            .unwrap_or_default();
        let mut d = Document {
            name: name.to_string(),
            had_comments: thea_screen::write::has_comments(&pkg.source),
            screen: pkg.screen,
            assets: pkg.assets,
            extras,
            dirty: false,
            draft,
            undo: Vec::new(),
            redo: Vec::new(),
            joining: None,
            clean: None,
        };
        d.keep_clean();
        d
    }

    /// Notes the screen as it is now as the one saved.
    fn keep_clean(&mut self) {
        self.clean = Some(Box::new(Clean {
            screen: self.screen.clone(),
            extras: self.extras.clone(),
            files: files_of(&self.assets),
        }));
    }

    /// Unchanged again if an undo or redo brought it back to as saved.
    fn settle(&mut self) {
        let same = self.clean.as_deref().is_some_and(|c| {
            c.screen == self.screen && c.extras == self.extras && c.files == files_of(&self.assets)
        });
        self.dirty = !same;
    }

    /// The screen as a package, as it would be saved.
    pub fn package(&self) -> Result<Package, String> {
        let builder = ron::ser::to_string_pretty(&self.extras, ron::ser::PrettyConfig::new())
            .map_err(|e| e.to_string())?;
        Ok(Package {
            source: thea_screen::write::to_ron(&self.screen)?,
            screen: self.screen.clone(),
            assets: self.assets.clone(),
            builder: Some(builder),
        })
    }

    /// The whole screen, shared, as members see it: what the builder hides
    /// too (Try it).
    pub fn as_members_see_it(&self) -> Arc<Package> {
        Arc::new(Package {
            source: String::new(),
            screen: self.screen.clone(),
            assets: self.assets.clone(),
            builder: None,
        })
    }

    /// The screen as the canvas draws it: without what the builder hides.
    pub fn shared(&self) -> Arc<Package> {
        let hidden: Vec<ItemPath> = self
            .extras
            .marks
            .iter()
            .filter(|m| m.hidden)
            .map(|m| m.path.clone())
            .collect();
        Arc::new(Package {
            source: String::new(),
            screen: if hidden.is_empty() {
                self.screen.clone()
            } else {
                tree::without(&self.screen, &hidden)
            },
            assets: self.assets.clone(),
            builder: None,
        })
    }

    /// Saves the draft. The published screen is untouched.
    pub fn save_draft(&mut self, dirs: &Dirs) -> Result<PathBuf, String> {
        let path = dirs.draft(&self.name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        // Written beside it, then put in place: a draft is never half written.
        let part = path.with_extension("screen.part");
        self.package()?.write_packed(&part).map_err(|e| e.to_string())?;
        std::fs::rename(&part, &path).map_err(|e| format!("{}: {e}", path.display()))?;
        self.dirty = false;
        self.keep_clean();
        self.draft = true;
        // A save ends the run of nudges: Undo stops at what was saved.
        self.joining = None;
        Ok(path)
    }

    /// Saves the screen, with its pictures and snap boxes, as the layout
    /// `layout` that new screens can start from (10.5).
    pub fn save_layout(&self, dirs: &Dirs, layout: &str) -> Result<PathBuf, String> {
        if !valid_name(layout) {
            return Err(format!("{layout:?} is not a name: letters, digits, _ and -"));
        }
        let path = dirs.layout(layout);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        let part = path.with_extension("screen.part");
        self.package()?.write_packed(&part).map_err(|e| e.to_string())?;
        std::fs::rename(&part, &path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(path)
    }

    /// A new screen `name` made from a layout: everything in it, snap boxes
    /// too, as a draft not yet saved.
    pub fn from_layout(name: &str, layout: Package) -> Document {
        let mut d = Document::from_package(name, layout, true);
        d.dirty = true;
        d
    }

    /// Throws the draft away: the published screen is what's open again.
    pub fn discard_draft(dirs: &Dirs, name: &str) -> Result<(), String> {
        let path = dirs.draft(name);
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    /// Changes the screen, as one step undo can take back. `what` names it
    /// for the undo history ("Move", "Delete 3 items").
    /// Changes the screen as one undo step named `what`; says whether
    /// anything changed (no step is kept when nothing did).
    pub fn change(&mut self, what: &str, f: impl FnOnce(&mut Screen)) -> bool {
        self.change_all(what, |s, _| f(s))
    }

    /// Changes the screen and its snap boxes together, as one undo step.
    pub fn change_all(&mut self, what: &str, f: impl FnOnce(&mut Screen, &mut Vec<SnapBox>)) -> bool {
        self.joining = None;
        let before = (self.screen.clone(), self.extras.boxes.clone());
        f(&mut self.screen, &mut self.extras.boxes);
        if self.screen == before.0 && self.extras.boxes == before.1 {
            return false;
        }
        self.follow(&before.0);
        self.push(Step {
            screen: before.0,
            boxes: before.1,
            assets: None,
            what: what.to_string(),
        });
        true
    }

    /// Changes the screen and its files (pictures, sounds) together, as
    /// one undo step: adding, replacing or removing a file is undone like
    /// any other change.
    pub fn change_files(
        &mut self,
        what: &str,
        f: impl FnOnce(&mut Screen, &mut BTreeMap<String, Vec<u8>>),
    ) -> bool {
        self.joining = None;
        let before = (self.screen.clone(), self.assets.clone());
        f(&mut self.screen, &mut self.assets);
        if self.screen == before.0 && self.assets == before.1 {
            return false;
        }
        self.follow(&before.0);
        self.push(Step {
            screen: before.0,
            boxes: self.extras.boxes.clone(),
            assets: Some(before.1),
            what: what.to_string(),
        });
        true
    }

    fn push(&mut self, step: Step) {
        self.undo.push(step);
        if self.undo.len() > UNDO_STEPS {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
    }

    /// Changes the screen as part of the last step (a drag, as it goes):
    /// no new undo step.
    pub fn change_more(&mut self, f: impl FnOnce(&mut Screen)) {
        self.change_all_more(|s, _| f(s));
    }

    pub fn change_all_more(&mut self, f: impl FnOnce(&mut Screen, &mut Vec<SnapBox>)) {
        let before = (self.screen.clone(), self.extras.boxes.clone());
        f(&mut self.screen, &mut self.extras.boxes);
        if self.screen != before.0 || self.extras.boxes != before.1 {
            self.follow(&before.0);
            self.redo.clear();
            self.dirty = true;
        }
    }

    fn swap(&mut self, step: Step) -> Step {
        let was = Step {
            screen: std::mem::replace(&mut self.screen, step.screen),
            boxes: std::mem::replace(&mut self.extras.boxes, step.boxes),
            assets: step.assets.map(|a| std::mem::replace(&mut self.assets, a)),
            what: step.what,
        };
        self.follow(&was.screen);
        was
    }

    /// Like [`Document::change`], but a change made with the same `by`
    /// right after joins the last step (a number held down, a color
    /// dragged round the wheel) instead of making a new one.
    pub fn change_joining(&mut self, what: &str, by: &str, f: impl FnOnce(&mut Screen)) -> bool {
        if self.joining.as_deref() == Some(by) && self.undo.last().is_some_and(|s| s.what == what) {
            let before = self.screen.clone();
            self.change_more(f);
            return self.screen != before;
        }
        let changed = self.change(what, f);
        if changed {
            self.joining = Some(by.to_string());
        }
        changed
    }

    /// Marks the screen published: nothing left unsaved, and the next
    /// change starts its own undo step.
    pub fn mark_published(&mut self) {
        self.draft = false;
        self.dirty = false;
        self.keep_clean();
        self.joining = None;
    }

    /// Takes the last change back; says what it was.
    pub fn undo(&mut self) -> Option<String> {
        self.joining = None;
        let step = self.undo.pop()?;
        let now = self.swap(step);
        let what = now.what.clone();
        self.redo.push(now);
        self.settle();
        Some(what)
    }

    pub fn redo(&mut self) -> Option<String> {
        self.joining = None;
        let step = self.redo.pop()?;
        let now = self.swap(step);
        let what = now.what.clone();
        self.undo.push(now);
        self.settle();
        Some(what)
    }

    /// What undo and redo would take back or do again.
    pub fn undo_name(&self) -> Option<&str> {
        self.undo.last().map(|s| s.what.as_str())
    }

    pub fn redo_name(&self) -> Option<&str> {
        self.redo.last().map(|s| s.what.as_str())
    }

    /// Undoes until `keep` steps are left (the history list's "back to
    /// here"); says how many it undid.
    pub fn back_to(&mut self, keep: usize) -> usize {
        let mut n = 0;
        while self.undo.len() > keep && self.undo().is_some() {
            n += 1;
        }
        n
    }

    /// Redoes up to `n` steps; says how many it redid.
    pub fn forward(&mut self, n: usize) -> usize {
        (0..n).take_while(|_| self.redo().is_some()).count()
    }

    /// What redo would do, the next first.
    pub fn future(&self) -> Vec<&str> {
        self.redo.iter().rev().map(|s| s.what.as_str()).collect()
    }

    /// The undo history, oldest first, for the history list.
    pub fn history(&self) -> Vec<&str> {
        self.undo.iter().map(|s| s.what.as_str()).collect()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn dirs(root: &Path) -> Dirs {
        Dirs {
            screens: root.join("screens"),
            drafts: root.join("screen-drafts"),
            history: root.join("screen-history"),
            board: root.to_path_buf(),
            layouts: root.join("screen-layouts"),
        }
    }

    #[test]
    fn names_are_checked() {
        assert!(valid_name("main") && valid_name("admin/console") && valid_name("a-b_c2"));
        for bad in ["", "../x", "a//b", "/abs", "a b", "a.b", "a/"] {
            assert!(!valid_name(bad), "{bad}");
        }
    }

    #[test]
    fn undo_and_redo_take_steps_back_and_forth() {
        let mut d = Document::blank("x");
        d.change("Title", |s| s.title = "One".into());
        d.change("Title", |s| s.title = "Two".into());
        d.change("Nothing", |_| {});
        assert_eq!(
            d.history(),
            ["Title", "Title"],
            "a change that changes nothing isn't a step"
        );
        assert_eq!(d.undo().as_deref(), Some("Title"));
        assert_eq!(d.screen.title, "One");
        assert_eq!(d.redo_name(), Some("Title"));
        d.redo();
        assert_eq!(d.screen.title, "Two");
        d.undo();
        d.change("Canvas", |s| s.canvas = Some((800, 600)));
        assert_eq!(d.redo_name(), None, "a new change ends what redo had");
        // A drag: one step, however many moves.
        d.change("Move", |s| s.title = "a".into());
        d.change_more(|s| s.title = "b".into());
        d.change_more(|s| s.title = "c".into());
        d.undo();
        assert_eq!(d.screen.canvas, Some((800, 600)));
        assert_eq!(d.screen.title, "One");
    }

    #[test]
    fn files_are_undone_with_the_rest() {
        let mut d = Document::blank("x");
        d.change_files("Add", |_, a| {
            a.insert("img/a.png".into(), vec![1]);
        });
        d.change("Title", |s| s.title = "T".into());
        d.change_files("Replace", |_, a| {
            a.remove("img/a.png");
            a.insert("img/a.jpg".into(), vec![2]);
        });
        assert_eq!(d.undo().as_deref(), Some("Replace"), "not the step before it");
        assert_eq!(d.assets.get("img/a.png"), Some(&vec![1]));
        assert!(!d.assets.contains_key("img/a.jpg"));
        d.undo();
        assert_eq!(d.assets.len(), 1, "a step without files leaves them");
        d.undo();
        assert!(d.assets.is_empty());
        d.forward(3);
        assert_eq!(d.assets.get("img/a.jpg"), Some(&vec![2]));
        assert!(!d.change_files("Nothing", |_, _| {}), "no change, no step");
    }

    #[test]
    fn undoing_every_change_leaves_it_unchanged() {
        let mut d = Document::from_package("x", Document::blank("x").package().unwrap(), false);
        assert!(!d.dirty);
        d.change("Title", |s| s.title = "T".into());
        assert!(d.dirty);
        d.undo();
        assert!(!d.dirty, "back to as opened");
        d.redo();
        assert!(d.dirty);
    }

    #[test]
    fn marks_follow_their_items_through_undo() {
        let mut d = Document::blank("x");
        d.change("Add", |s| {
            for x in [0, 50] {
                let it = crate::make::make(crate::make::Tool::Raised, (x, 0, 40, 20), s);
                s.items.extend(it);
            }
        });
        d.mark(&ItemPath::top(1), |m| m.locked = true);
        d.change("Move", |s| {
            tree::move_to(s, &[ItemPath::top(1)], &ItemPath::top(0));
        });
        assert!(d.mark_of(&ItemPath::top(0)).locked, "the lock went with the item");
        d.undo();
        assert!(d.mark_of(&ItemPath::top(1)).locked, "and came back with it");
        d.mark(&ItemPath::top(1), |m| m.locked = false);
        assert!(d.extras.marks.is_empty(), "a blank mark isn't kept");
    }

    #[test]
    fn publishing_ends_a_run_of_nudges() {
        let mut d = Document::blank("x");
        d.change_joining("Change title", "title", |s| s.title = "A".into());
        d.mark_published();
        d.change_joining("Change title", "title", |s| s.title = "AB".into());
        d.undo();
        assert_eq!(d.screen.title, "A", "Undo stops at what was published");
    }

    #[test]
    fn repeated_changes_to_one_field_are_one_step() {
        let mut d = Document::blank("x");
        let was = d.screen.title.clone();
        for t in ["A", "AB", "ABC"] {
            d.change_joining("Change title", "title", |s| s.title = t.into());
        }
        d.change_joining("Change name", "other", |s| s.title = "Z".into());
        assert_eq!(d.undo().as_deref(), Some("Change name"));
        assert_eq!(d.screen.title, "ABC");
        assert_eq!(d.undo().as_deref(), Some("Change title"));
        assert_eq!(d.screen.title, was);
        assert!(d.undo().is_none());
    }

    #[test]
    fn drafts_are_saved_apart_and_opened_first() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = dirs(tmp.path());
        std::fs::create_dir_all(&dirs.screens).unwrap();
        let mut d = Document::blank("menus/main");
        d.change("Title", |s| s.title = "Draft".into());
        d.extras.grid.size = 16;
        let path = d.save_draft(&dirs).unwrap();
        assert_eq!(path, tmp.path().join("screen-drafts/menus/main.screen"));
        assert!(!d.dirty);
        assert!(
            !dirs.published("menus/main").exists(),
            "the published screen is untouched"
        );

        let again = Document::open(&dirs, "menus/main").unwrap();
        assert!(again.draft);
        assert_eq!(again.screen.title, "Draft");
        assert_eq!(again.extras.grid.size, 16, "builder.ron came back");

        Document::discard_draft(&dirs, "menus/main").unwrap();
        assert!(
            Document::open(&dirs, "menus/main").is_err(),
            "nothing published yet"
        );
    }

    #[test]
    fn hand_written_comments_are_noticed() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = dirs(tmp.path());
        let dir = dirs.published("main");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("screen.ron"),
            "// the main menu\n(format: 1, background: Solid(\"#000000\"))",
        )
        .unwrap();
        let d = Document::open(&dirs, "main").unwrap();
        assert!(d.had_comments && !d.draft);
    }
}
