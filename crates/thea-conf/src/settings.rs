//! `thea-server.toml`, edited in place: comments and order stay as the
//! admin left them, each change is checked the way the board checks the
//! file when it starts, and a refused change leaves the file untouched.

use std::path::{Path, PathBuf};
use thea_server::config::Config;
use toml_edit::{DocumentMut, Item, Value};

#[derive(Debug, Clone)]
pub struct Settings {
    path: PathBuf,
    doc: DocumentMut,
}

/// A setting's value, as the page shows it.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Number(i64),
    Switch(bool),
    Text(String),
    /// A list of text, shown comma separated.
    List(Vec<String>),
}

/// One setting of the file.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub section: String,
    pub key: String,
    pub value: Kind,
    /// The comment above it in the file, without the `#`s, or the app's
    /// own words for it when the file has none.
    pub help: String,
    /// Whether the page may change it ([`editable`]).
    pub editable: bool,
}

/// Sections the page shows but does not change: the folders and files
/// the board is made of. Changing one would point the board at another
/// database or certificate, so it is done by hand with the board stopped.
pub const LOCKED: [&str; 1] = ["paths"];

pub fn editable(section: &str) -> bool {
    !LOCKED.contains(&section)
}

/// Words for settings that come without a comment in older files.
fn builtin_help(section: &str, key: &str) -> &'static str {
    match (section, key) {
        ("board", "name") => "The board's name, {bbs.name} on screens.",
        ("board", "admin" | "sysop") => "Your name as the admin, {bbs.admin} on screens.",
        ("server", "listen") => {
            "Addresses and ports the board listens on, comma separated: 0.0.0.0:28800 is every network, port 28800."
        }
        ("server", "names") => "The names members dial, which the board's certificate is made for.",
        ("server", "greeting") => {
            "Sent to members who are not using the TheaBBS terminal; then the line drops."
        }
        ("server", "home") => "The first screen after signing in, and where Home goes.",
        ("mail", "attachment_mib") => "The size of one letter's files together, in MiB.",
        ("server", "min_terminal") => "Terminals older than this version are asked to update.",
        ("paths", _) => {
            "A folder or file of the board, relative to the board folder. Edit the settings file by hand, with the board stopped, to move it."
        }
        _ => "",
    }
}

impl Settings {
    pub fn load(path: &Path) -> Result<Settings, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let doc: DocumentMut = text.parse().map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Settings {
            path: path.to_path_buf(),
            doc,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn dir(&self) -> PathBuf {
        self.path.parent().map(Path::to_path_buf).unwrap_or_default()
    }

    /// The settings as the board reads them.
    pub fn config(&self) -> Result<Config, String> {
        Config::parse(&self.doc.to_string(), &self.dir())
    }

    /// Every setting the page can edit, section by section, in file order.
    pub fn entries(&self) -> Vec<Entry> {
        let mut out = Vec::new();
        for (section, item) in self.doc.iter() {
            let Some(table) = item.as_table() else { continue };
            for (key, item) in table.iter() {
                let Some(v) = item.as_value() else { continue };
                let value = match v {
                    Value::Integer(n) => Kind::Number(*n.value()),
                    Value::Boolean(b) => Kind::Switch(*b.value()),
                    Value::String(s) => Kind::Text(s.value().clone()),
                    Value::Array(a) if a.iter().all(Value::is_str) => {
                        Kind::List(a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
                    }
                    _ => continue,
                };
                let help = table
                    .key(key)
                    .and_then(|k| k.leaf_decor().prefix())
                    .and_then(|p| p.as_str())
                    .map(comment_text)
                    .filter(|h| !h.is_empty())
                    .unwrap_or_else(|| builtin_help(section, key).to_string());
                out.push(Entry {
                    section: section.to_string(),
                    key: key.to_string(),
                    value,
                    help,
                    editable: editable(section),
                });
            }
        }
        out
    }

    /// Changes one setting and saves the file, if the board would accept
    /// the result; otherwise says why, and nothing changes.
    pub fn set(&mut self, section: &str, key: &str, value: &Kind) -> Result<(), String> {
        if !editable(section) {
            return Err(format!(
                "[{section}] is changed by hand in the settings file, with the board stopped"
            ));
        }
        let mut doc = self.doc.clone();
        let Some(table) = doc.get_mut(section).and_then(Item::as_table_mut) else {
            return Err(format!("there is no [{section}] section"));
        };
        let Some(item) = table.get_mut(key) else {
            return Err(format!("there is no {section}.{key}"));
        };
        *item = match value {
            Kind::Number(n) => toml_edit::value(*n),
            Kind::Switch(b) => toml_edit::value(*b),
            Kind::Text(s) => toml_edit::value(s.as_str()),
            Kind::List(l) => {
                let mut a = toml_edit::Array::new();
                for s in l {
                    a.push(s.as_str());
                }
                toml_edit::value(a)
            }
        };
        let text = doc.to_string();
        Config::parse(&text, &self.dir())
            .map_err(|e| format!("not saved: {}", plain_error(section, key, &e)))?;
        let tmp = self.path.with_extension("toml.saving");
        std::fs::write(&tmp, &text).map_err(|e| format!("{}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, &self.path).map_err(|e| format!("{}: {e}", self.path.display()))?;
        self.doc = doc;
        Ok(())
    }
}

/// The board's word for a refused value, in one line for the status bar:
/// a TOML error's own line, not the file around it (the guide test's A21).
fn plain_error(section: &str, key: &str, e: &str) -> String {
    if !e.starts_with("TOML parse error") {
        return e.to_string();
    }
    let last = e.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or(e).trim();
    if last.contains("integer `-") && last.contains("expected u") {
        return format!("{section}.{key} can't be below 0");
    }
    if last.contains("out of range") || last.contains("too large") || last.contains("invalid value: integer")
    {
        return format!("{section}.{key} is too big");
    }
    format!("{section}.{key}: {last}")
}

/// `# A comment\n# more` as `A comment more`.
fn comment_text(prefix: &str) -> String {
    prefix
        .lines()
        .filter_map(|l| l.trim().strip_prefix('#'))
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board() -> (tempfile::TempDir, Settings) {
        let d = tempfile::tempdir().expect("dir");
        let p = d.path().join("thea-server.toml");
        std::fs::write(&p, thea_server::config::template("Castle BBS")).expect("write");
        let s = Settings::load(&p).expect("load");
        (d, s)
    }

    #[test]
    fn entries_come_with_their_comments() {
        let (_d, s) = board();
        let all = s.entries();
        let name = all.iter().find(|e| e.key == "name").expect("name");
        assert_eq!(
            (name.section.as_str(), &name.value),
            ("board", &Kind::Text("Castle BBS".into()))
        );
        let edit = all
            .iter()
            .find(|e| e.key == "edit_minutes")
            .expect("edit_minutes");
        assert_eq!(edit.value, Kind::Number(15));
        assert!(edit.help.starts_with("How long after posting"), "{}", edit.help);
        let uploads = all.iter().find(|e| e.key == "stop_for_uploads").expect("stop");
        assert_eq!(uploads.value, Kind::Switch(true));
        assert!(
            all.iter()
                .any(|e| e.key == "hide_documents" && e.value == Kind::List(vec![]))
        );
        let listen = all.iter().find(|e| e.key == "listen").expect("listen");
        assert!(listen.help.contains("28800") && listen.editable, "built-in help");
        let db = all.iter().find(|e| e.key == "database").expect("database");
        assert!(!db.editable);
    }

    #[test]
    fn a_change_is_saved_with_the_comments_kept_and_a_bad_one_refused() {
        let (_d, mut s) = board();
        s.set("forums", "edit_minutes", &Kind::Number(30)).expect("set");
        let text = std::fs::read_to_string(s.path()).expect("read");
        assert!(text.contains("edit_minutes = 30"), "{text}");
        assert!(text.contains("# How long after posting"), "comments kept");
        assert_eq!(s.config().expect("config").forums.edit_minutes, 30);

        let e = s
            .set("paths", "database", &Kind::Text("other.db".into()))
            .expect_err("paths");
        assert!(e.contains("by hand"), "{e}");
        let e = s
            .set("board", "name", &Kind::Text("  ".into()))
            .expect_err("empty name");
        assert!(e.contains("board.name is empty"), "{e}");
        let e = s
            .set("forums", "edit_minutes", &Kind::Number(-1))
            .expect_err("negative");
        assert_eq!(e, "not saved: forums.edit_minutes can't be below 0");
        let e = s
            .set("forums", "edit_minutes", &Kind::Number(99_999_999_999))
            .expect_err("huge");
        assert_eq!(e, "not saved: forums.edit_minutes is too big");
        let e = s
            .set("files", "credit_share_percent", &Kind::Number(150))
            .expect_err("over 100");
        assert!(e.contains("0 to 100"), "{e}");
        assert!(
            std::fs::read_to_string(s.path())
                .expect("read")
                .contains("edit_minutes = 30")
        );
        assert_eq!(s.config().expect("config").board.name, "Castle BBS");
    }
}
