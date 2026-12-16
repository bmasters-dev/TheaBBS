//! The board list (terminal.md §2), kept in the member's config folder.
//!
//! The file holds sign-in tokens and pinned keys, so it is written readable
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
    /// The remember-me token, if the member ticked "remember me".
    #[serde(default)]
    pub token: Option<String>,
    /// The board's key, learned on the first visit (D-08).
    #[serde(default)]
    pub pin: Option<String>,
    /// Its certificate checked out for its name on the last visit: trusted
    /// the usual way, so no key is pinned (#20).
    #[serde(default)]
    pub by_name: bool,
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

// ----- sharing the list (terminal.md §2) -----------------------------------

/// A shared board: its name and address only. Sign-in tokens and pinned
/// keys never leave the computer.
#[derive(Debug, Serialize, Deserialize)]
struct Shared {
    name: String,
    address: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct SharedFile {
    boards: Vec<Shared>,
}

/// What a shared list may hold: more is refused, not cut.
const MAX_SHARED: usize = 500;
/// The longest name kept from a shared list.
const MAX_NAME: usize = 80;
/// The largest shared list read.
pub const MAX_SHARED_BYTES: u64 = 256 * 1024;

/// The list as a file to share: names and addresses only.
pub fn export(list: &[Entry]) -> String {
    let file = SharedFile {
        boards: list
            .iter()
            .map(|e| Shared {
                name: e.name.clone(),
                address: e.address.clone(),
            })
            .collect(),
    };
    ron::ser::to_string_pretty(&file, ron::ser::PrettyConfig::default()).unwrap_or_default()
}

/// Boards read from a shared list, each address checked. The names are
/// cut to a sensible length; a board with a bad address is left out.
pub fn import(text: &str) -> Result<Vec<Entry>, String> {
    let file = ron::from_str::<SharedFile>(text)
        .map_err(|_| "That isn't a list of boards saved by the TheaBBS terminal.".to_string())?;
    if file.boards.len() > MAX_SHARED {
        return Err(format!("That list has more than {MAX_SHARED} boards."));
    }
    Ok(file
        .boards
        .into_iter()
        .filter(|b| parse_address(&b.address).is_ok())
        .map(|b| {
            let name: String = b
                .name
                .trim()
                .chars()
                .filter(|c| !c.is_control())
                .take(MAX_NAME)
                .collect();
            let address = b.address.trim().to_string();
            Entry {
                name: if name.is_empty() { address.clone() } else { name },
                address,
                ..Entry::default()
            }
        })
        .collect())
}

impl Boards {
    /// Adds the boards not on the list yet (by address); (added, already there).
    pub fn add_new(&mut self, found: Vec<Entry>) -> (usize, usize) {
        let (mut added, mut there) = (0, 0);
        for e in found {
            let same = |o: &Entry| o.address.eq_ignore_ascii_case(&e.address);
            if self.list.iter().any(same) {
                there += 1;
            } else {
                self.list.push(e);
                added += 1;
            }
        }
        (added, there)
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
    // A web address pasted whole (T15): say what to type instead.
    if let Some((scheme, _)) = a.split_once("://") {
        return Err(format!(
            "type the board's address without \"{scheme}://\", such as bbs.example.org or bbs.example.org:28800"
        ));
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
        None => thea_net::PORT,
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
        let url = parse_address("https://bbs.example.org:2900/").unwrap_err();
        assert!(url.contains("without \"https://\""), "{url}");
    }

    #[test]
    fn a_shared_list_carries_names_and_addresses_only() {
        let mine = vec![Entry {
            name: "Harbor Light".into(),
            address: "bbs.example.org:2900".into(),
            notes: "my notes".into(),
            last_visit: Some(5),
            token: Some("secret-token".into()),
            pin: Some("secret-pin".into()),
            by_name: false,
        }];
        let text = export(&mine);
        assert!(!text.contains("secret") && !text.contains("notes"));
        let back = import(&text).unwrap();
        assert_eq!(back.len(), 1);
        assert_eq!(
            (back[0].name.as_str(), back[0].address.as_str()),
            ("Harbor Light", "bbs.example.org:2900")
        );
        assert!(back[0].token.is_none() && back[0].pin.is_none());
    }

    #[test]
    fn importing_skips_bad_addresses_and_boards_already_listed() {
        let text = r#"(boards: [
            (name: "Good", address: "good.example:28800"),
            (name: "Bad", address: "not an address"),
            (name: "", address: "noname.example"),
            (name: "Again", address: "HERE.example"),
        ])"#;
        let found = import(text).unwrap();
        assert_eq!(found.len(), 3);
        assert_eq!(found[1].name, "noname.example");
        let mut b = Boards {
            list: vec![Entry {
                name: "Here".into(),
                address: "here.example".into(),
                ..Entry::default()
            }],
            path: PathBuf::new(),
        };
        assert_eq!(b.add_new(found), (2, 1));
        assert!(import("hello").is_err());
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
