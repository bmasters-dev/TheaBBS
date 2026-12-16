//! One builder per board, and a builder that notices what changes on disk
//! while it is open: a publish at the set time, a screen changed by hand,
//! screens made or removed (#112).

use super::{Shared, Ui, fill_screens, open, refresh, say};
use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::Duration;
use thea_build::doc::Dirs;

/// How often the builder looks.
const EVERY: Duration = Duration::from_secs(2);

/// The lock held while a builder is open on a board.
fn lock_file(dirs: &Dirs) -> PathBuf {
    dirs.drafts.join(".builder.lock")
}

/// Where a second start leaves the screen it was asked to open.
fn knock_file(dirs: &Dirs) -> PathBuf {
    dirs.drafts.join(".builder.open")
}

/// Takes the board's builder lock, kept while the returned file lives.
/// If another builder holds it, leaves `screen` for that one to open and
/// gives `None`.
pub fn hold(dirs: &Dirs, screen: Option<&str>) -> Result<Option<File>, String> {
    std::fs::create_dir_all(&dirs.drafts).map_err(|e| format!("{}: {e}", dirs.drafts.display()))?;
    let path = lock_file(dirs);
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    match file.try_lock() {
        Ok(()) => {
            let _ = std::fs::remove_file(knock_file(dirs));
            Ok(Some(file))
        }
        Err(std::fs::TryLockError::WouldBlock) => {
            std::fs::write(knock_file(dirs), screen.unwrap_or(""))
                .map_err(|e| format!("{}: {e}", knock_file(dirs).display()))?;
            Ok(None)
        }
        Err(std::fs::TryLockError::Error(e)) => Err(format!("{}: {e}", path.display())),
    }
}

/// What the builder last saw of the open screen and the board's screens.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Stamp {
    name: String,
    live: Option<i64>,
    draft: bool,
    set_for: Option<i64>,
    names: Vec<(String, bool)>,
}

/// When the screen at `path` (a file, or a folder of them) last changed,
/// in nanoseconds.
fn changed_at(path: &Path) -> Option<i64> {
    fn walk(p: &Path, newest: &mut Option<i64>) {
        let at = std::fs::metadata(p)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_nanos() as i64);
        *newest = (*newest).max(at);
        if p.is_dir() {
            for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
                walk(&e.path(), newest);
            }
        }
    }
    let mut newest = None;
    walk(path, &mut newest);
    newest
}

/// Whether the published `name` changed after its draft was last saved.
pub fn draft_behind(dirs: &Dirs, name: &str) -> bool {
    match (changed_at(&dirs.published(name)), changed_at(&dirs.draft(name))) {
        (Some(live), Some(draft)) => live > draft,
        _ => false,
    }
}

fn look(dirs: &Dirs, name: &str) -> Stamp {
    Stamp {
        name: name.to_string(),
        live: changed_at(&dirs.published(name)),
        draft: dirs.draft(name).exists(),
        set_for: dirs.places().scheduled(name),
        names: super::screen_names(dirs),
    }
}

/// Notes what is on disk now, so the builder's own saves and publishes
/// aren't taken for changes made elsewhere.
pub fn seen(app: &Shared) {
    let mut a = app.borrow_mut();
    let name = a.doc.as_ref().map(|d| d.name.clone()).unwrap_or_default();
    a.stamp = look(&a.dirs, &name);
}

/// Looks every two seconds, for as long as the window is open.
pub fn start(app: &Shared, ui: &Ui) {
    seen(app);
    let (app, ui) = (app.clone(), ui.clone());
    glib::timeout_add_local(EVERY, move || {
        tick(&app, &ui);
        glib::ControlFlow::Continue
    });
}

fn tick(app: &Shared, ui: &Ui) {
    let dirs = app.borrow().dirs.clone();
    // Another start of the builder asked for a screen.
    if let Ok(asked) = std::fs::read_to_string(knock_file(&dirs)) {
        let _ = std::fs::remove_file(knock_file(&dirs));
        let asked = asked.trim();
        if !asked.is_empty() && !open(app, ui, asked) {
            return;
        }
        ui.window.present();
        say(
            ui,
            Ok(match asked {
                "" => "The builder is open here already.".to_string(),
                n => format!("The builder is open here already: it opened {n}."),
            }),
        );
    }
    let (old, name, draft, dirty) = {
        let a = app.borrow();
        let d = a.doc.as_ref();
        (
            a.stamp.clone(),
            d.map(|d| d.name.clone()).unwrap_or_default(),
            d.is_some_and(|d| d.draft),
            d.is_some_and(|d| d.dirty),
        )
    };
    let now = look(&dirs, &name);
    if now == old {
        return;
    }
    app.borrow_mut().stamp = now.clone();
    if now.names != old.names {
        fill_screens(app, ui);
    }
    if name.is_empty() || now.name != old.name {
        return;
    }
    let live_changed = now.live != old.live;
    if old.set_for.is_some() && now.set_for.is_none() && !now.draft && live_changed && now.live.is_some() {
        // The board published it at its set time.
        if dirty {
            published_under(app, ui, &name);
        } else {
            if open(app, ui, &name) {
                say(
                    ui,
                    Ok(format!(
                        "The board published {name} at its set time: members see it now."
                    )),
                );
            }
        }
    } else if old.set_for.is_some_and(|t| t <= unix_now())
        && now.set_for.is_none()
        && now.draft
        && !live_changed
        && app.borrow().set_for.is_some()
    {
        // Its time came, but the board found it not ready (D-95, or problems).
        app.borrow_mut().set_for = None;
        refresh(app, ui);
        say(
            ui,
            Err(format!(
                "The board didn't publish {name} at its set time: something on it needs words for screen readers, or the board found a problem (the activity log says which). It stays a draft."
            )),
        );
    } else if now.live.is_none() && old.live.is_some() && !now.draft && !dirty {
        app.borrow_mut().set_for = None;
        refresh(app, ui);
        say(
            ui,
            Err(format!(
                "{name} was deleted outside the builder: what you see here is gone from the board."
            )),
        );
    } else if live_changed && now.live.is_some() {
        if draft || dirty {
            app.borrow_mut().changed_outside = true;
            say(
                ui,
                Err(format!(
                    "The published {name} was changed outside the builder since your draft began. Publish will ask before replacing it."
                )),
            );
        } else {
            if open(app, ui, &name) {
                say(
                    ui,
                    Ok(format!(
                        "{name} was changed outside the builder: this is it as it is now."
                    )),
                );
            }
        }
    } else if old.draft && !now.draft && draft && !dirty {
        // The draft was thrown away (or published) elsewhere.
        let _ = open(app, ui, &name);
    } else if now.set_for != old.set_for {
        app.borrow_mut().set_for = now.set_for;
        refresh(app, ui);
    }
}

/// The board published the draft at its set time while there were newer
/// changes here: those stay a draft.
fn published_under(app: &Shared, ui: &Ui, name: &str) {
    app.borrow_mut().set_for = None;
    refresh(app, ui);
    say(
        ui,
        Ok(format!(
            "The board published {name} at its set time, as the draft was then. Your changes since stay a draft."
        )),
    );
}

fn unix_now() -> i64 {
    glib::DateTime::now_utc().map_or(0, |d| d.to_unix())
}
