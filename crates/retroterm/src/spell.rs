//! The terminal's spell checking (D-42, D-43): on or off, which spelling,
//! and the caller's own words. All of it stays on the caller's machine.

use crate::boards::write_private;
use retrobbs_spell::{Checker, Spelling, english};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// What `spelling.ron` holds.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    on: bool,
    spelling: String,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            on: true,
            spelling: Spelling::default().word().into(),
        }
    }
}

#[derive(Debug)]
pub struct Spell {
    pub on: bool,
    pub spelling: Spelling,
    pub checker: Checker,
    /// Goes up whenever what counts as right changes, so editors check
    /// their text again.
    pub version: u64,
    dir: PathBuf,
}

impl Spell {
    /// Reads the settings and own words from the config folder; missing
    /// or unreadable files mean the defaults.
    pub fn load(dir: &Path) -> Spell {
        let settings: Settings = std::fs::read_to_string(dir.join("spelling.ron"))
            .ok()
            .and_then(|t| ron::from_str(&t).ok())
            .unwrap_or_default();
        let spelling = Spelling::parse(&settings.spelling).unwrap_or_default();
        let mut checker = Checker::new(english(spelling));
        if let Ok(text) = std::fs::read_to_string(dir.join("my-words.txt")) {
            checker.load_personal(&text);
        }
        Spell {
            on: settings.on,
            spelling,
            checker,
            version: 0,
            dir: dir.to_path_buf(),
        }
    }

    fn save_settings(&self) {
        let s = Settings {
            on: self.on,
            spelling: self.spelling.word().into(),
        };
        if let Ok(text) = ron::ser::to_string_pretty(&s, ron::ser::PrettyConfig::default()) {
            self.write("spelling.ron", &text);
        }
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.dir.join(name);
        let result = std::fs::create_dir_all(&self.dir).and_then(|()| write_private(&path, text.as_bytes()));
        if let Err(e) = result {
            eprintln!("retroterm: {}: {e}", path.display());
        }
    }

    pub fn set_on(&mut self, on: bool) {
        if self.on != on {
            self.on = on;
            self.version += 1;
            self.save_settings();
        }
    }

    pub fn set_spelling(&mut self, spelling: Spelling) {
        if self.spelling != spelling {
            self.spelling = spelling;
            self.checker.set_dictionary(english(spelling));
            self.version += 1;
            self.save_settings();
        }
    }

    /// Adds a word to the caller's own list, kept in `my-words.txt`.
    pub fn add(&mut self, word: &str) {
        if self.checker.add(word) {
            self.version += 1;
            self.write("my-words.txt", &self.checker.personal_text());
        }
    }

    /// Accepts a word until the message is sent.
    pub fn ignore(&mut self, word: &str) {
        self.checker.ignore(word);
        self.version += 1;
    }

    /// The spelling errors in a text (none when checking is off).
    pub fn check(&self, text: &str) -> Vec<std::ops::Range<usize>> {
        if self.on {
            self.checker.check(text)
        } else {
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn settings_and_own_words_are_kept() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Spell::load(d.path());
        assert!(s.on);
        assert_eq!(s.spelling, Spelling::American);
        assert_eq!(s.check("the colour").len(), 1);
        s.set_spelling(Spelling::Both);
        assert!(s.check("the colour").is_empty());
        assert_eq!(s.check("Zorbulon").len(), 1);
        s.add("Zorbulon");
        s.set_on(false);

        let s = Spell::load(d.path());
        assert!(!s.on);
        assert_eq!(s.spelling, Spelling::Both);
        assert!(s.checker.knows("Zorbulon"));
    }
}
