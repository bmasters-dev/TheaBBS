//! How the window was left: its size and where the dividers between the
//! docks were, kept in `~/.config/theabbs/thea-build-window.ron` and put
//! back the next time the builder opens.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
    /// The left dock's width.
    pub left: i32,
    /// The height of Screens, above the toolbox.
    pub screens: i32,
    /// The right dock's width, with the divider beside it.
    pub right: i32,
    /// The height of Items and Files, above Selected.
    pub items: i32,
    /// The Items list shows what is drawn on top first.
    pub newest_first: bool,
    /// What the viewer chosen in See it as doesn't see is drawn faded
    /// (else not at all).
    pub faded: bool,
}

impl Default for Look {
    fn default() -> Self {
        Look {
            width: 1400,
            height: 860,
            maximized: false,
            left: 230,
            screens: 300,
            right: 360,
            items: 460,
            newest_first: false,
            faded: true,
        }
    }
}

fn file() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("theabbs").join("thea-build-window.ron"))
}

impl Look {
    /// What was saved, or the usual look if nothing was (or it can't be read).
    pub fn load() -> Look {
        file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .and_then(|t| ron::from_str::<Look>(&t).ok())
            .map(Look::sane)
            .unwrap_or_default()
    }

    /// Keeps sizes a hand-edited file might spoil within reason.
    fn sane(self) -> Look {
        let d = Look::default();
        let pick = |v: i32, lo: i32, hi: i32, def: i32| if (lo..=hi).contains(&v) { v } else { def };
        Look {
            width: pick(self.width, 640, 16000, d.width),
            height: pick(self.height, 480, 16000, d.height),
            maximized: self.maximized,
            left: pick(self.left, 120, 4000, d.left),
            screens: pick(self.screens, 40, 8000, d.screens),
            right: pick(self.right, 120, 4000, d.right),
            items: pick(self.items, 40, 8000, d.items),
            newest_first: self.newest_first,
            faded: self.faded,
        }
    }

    /// Saves it; a failure only means the next start looks as usual.
    pub fn save(&self) {
        let Some(f) = file() else { return };
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default()) {
            let part = f.with_extension("ron.part");
            if std::fs::write(&part, text).is_ok() {
                let _ = std::fs::rename(&part, &f);
            }
        }
    }
}
