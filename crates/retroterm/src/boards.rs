//! The board list (terminal.md §2), kept in the caller's config folder.
//!
//! The file holds login tokens and pinned keys, so it is written readable
//! by its owner only, and replaced whole (written aside, then renamed).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    /// `host` or `host:port`; `[v6 address]:port` for IPv6.
    pub address: String,
    #[serde(default)]
    pub notes: String,
    /// Unix seconds.
    #[serde(default)]
    pub last_visit: Option<i64>,
    /// The remember-me token, if the caller ticked "remember me".
    #[serde(default)]
    pub token: Option<String>,
    /// The board's key, learned on the first call (D-08).
    #[serde(default)]
    pub pin: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct File {
    boards: Vec<Entry>,
}

#[derive(Debug)]
pub struct Boards {
    pub list: Vec<Entry>,
    path: PathBuf,
}

impl Boards {
    /// Reads the list; a missing file is an empty list.
    pub fn load(path: &Path) -> Result<Boards, String> {
        let list = match std::fs::read_to_string(path) {
            Ok(text) => {
                ron::from_str::<File>(&text)
                    .map_err(|e| format!("{}: {e}", path.display()))?
                    .boards
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        Ok(Boards {
            list,
            path: path.to_path_buf(),
        })
    }

    pub fn save(&self) -> Result<(), String> {
        let text = ron::ser::to_string_pretty(
            &File {
                boards: self.list.clone(),
            },
            ron::ser::PrettyConfig::default(),
        )
        .map_err(|e| e.to_string())?;
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let aside = self.path.with_extension("ron.new");
        write_private(&aside, text.as_bytes()).map_err(|e| format!("{}: {e}", aside.display()))?;
        std::fs::rename(&aside, &self.path).map_err(|e| format!("{}: {e}", self.path.display()))
    }
}

#[cfg(unix)]
pub(crate) fn write_private(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let _ = std::fs::remove_file(path);
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    f.write_all(data)?;
    f.sync_all()
}

#[cfg(not(unix))]
pub(crate) fn write_private(path: &Path, data: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, data)
}

/// Splits `host[:port]`, with the default port when none is given.
pub fn parse_address(address: &str) -> Result<(String, u16), String> {
    let a = address.trim();
    if a.is_empty() {
        return Err("the address is empty".into());
    }
    let (host, port) = if let Some(rest) = a.strip_prefix('[') {
        let (h, after) = rest.split_once(']').ok_or("a [ without its ]")?;
        match after.strip_prefix(':') {
            Some(p) => (h, Some(p)),
            None if after.is_empty() => (h, None),
            None => return Err(format!("{a:?} is not host:port")),
        }
    } else {
        match a.rsplit_once(':') {
            Some((h, p)) if !h.contains(':') => (h, Some(p)),
            Some(_) => return Err("put an IPv6 address in brackets: [::1]:28800".into()),
            None => (a, None),
        }
    };
    if host.is_empty() || host.chars().any(|c| c.is_whitespace() || c == '/') {
        return Err(format!("{host:?} is not a host name"));
    }
    let port = match port {
        None => retrobbs_net::PORT,
        Some(p) => p
            .parse::<u16>()
            .ok()
            .filter(|p| *p > 0)
            .ok_or_else(|| format!("{p:?} is not a port number"))?,
    };
    Ok((host.to_string(), port))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn addresses() {
        assert_eq!(
            parse_address("bbs.example.org").unwrap(),
            ("bbs.example.org".into(), 28800)
        );
        assert_eq!(
            parse_address(" localhost:2900 ").unwrap(),
            ("localhost".into(), 2900)
        );
        assert_eq!(parse_address("[::1]:5").unwrap(), ("::1".into(), 5));
        assert_eq!(parse_address("[::1]").unwrap(), ("::1".into(), 28800));
        for bad in ["", "host:0", "host:99999", "::1:5", "a b", "host:x", "[::1"] {
            assert!(parse_address(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn saved_privately_and_read_back() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("cfg/boards.ron");
        let mut b = Boards::load(&p).unwrap();
        assert!(b.list.is_empty());
        b.list.push(Entry {
            name: "Castle".into(),
            address: "localhost:28800".into(),
            token: Some("secret".into()),
            ..Entry::default()
        });
        b.save().unwrap();
        let again = Boards::load(&p).unwrap();
        assert_eq!(again.list, b.list);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }
}
