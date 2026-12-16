//! The Add-ons page's work (M7 step 7.1, D-80): installing an add-on,
//! reading what it asks to do, granting it, switching it on or off, its
//! settings, and removing it. A running board follows within a second.

use crate::board::Board;
use std::path::Path;
use thea_server::activity::Kind;
use thea_server::addons;

/// One add-on, ready to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    pub title: String,
    pub version: String,
    /// "by TheaBBS · Says hello in a window."
    pub about: String,
    /// What it asks to do, in words; empty when it asks for nothing more.
    pub asks: Vec<String>,
    /// Everything it asks for is granted.
    pub granted: bool,
    pub enabled: bool,
    /// "Off.", "Waits for you to grant it.", the reason it is not running,
    /// or "On."
    pub status: String,
    /// Its settings: key, what it is for, and the value now.
    pub settings: Vec<(String, String, String)>,
}

/// Every add-on the board has.
pub fn list(board: &Board) -> Result<Vec<Listed>, String> {
    let config = board.config()?;
    let rows = board.run(board.store.addons()).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        let (m, problem) = match addons::manifest(&config, &r.name) {
            Ok(m) => (Some(m), r.problem.clone()),
            Err(e) => (None, format!("Its files cannot be read: {e}")),
        };
        let values = board.run(board.store.addon_settings(&r.name)).unwrap_or_default();
        let granted = m.as_ref().is_none_or(|m| {
            m.capabilities
                .iter()
                .all(|c| r.granted.iter().any(|g| g == c.name()))
        });
        let status = if !r.enabled {
            "Off.".to_string()
        } else if !granted && problem.contains("keeps running") {
            // As the command line says it (S23).
            "Waits for you to grant it. The version that ran before keeps running.".to_string()
        } else if !granted {
            "Waits for you to grant it.".to_string()
        } else if !problem.is_empty() {
            problem
        } else {
            "On.".to_string()
        };
        let about = m
            .as_ref()
            .map(|m| {
                [
                    (!m.author.is_empty()).then(|| format!("by {}", m.author)),
                    (!m.about.is_empty()).then(|| m.about.clone()),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ")
            })
            .unwrap_or_default();
        out.push(Listed {
            title: m.as_ref().map_or_else(|| r.name.clone(), |m| m.title.clone()),
            version: r.version.clone(),
            about,
            asks: m.as_ref().map(addons::asks).unwrap_or_default(),
            settings: m
                .as_ref()
                .map(|m| {
                    m.settings
                        .iter()
                        .zip(m.settings_with(&values))
                        .map(|(s, (k, v))| (k, s.about.clone(), v))
                        .collect()
                })
                .unwrap_or_default(),
            granted,
            enabled: r.enabled,
            status,
            name: r.name,
        });
    }
    Ok(out)
}

/// Installs the add-on in `typed` (a folder or a `.theaaddon` file);
/// with `replace`, also in place of one it would not replace by itself
/// (another author's, or not a newer version).
pub fn install(board: &Board, typed: &str, replace: bool) -> Result<String, addons::Refused> {
    let typed = typed.trim();
    if typed.is_empty() {
        return Err("Type or choose the add-on's folder or file first."
            .to_string()
            .into());
    }
    let config = board.config()?;
    let i = board.run(addons::install(&board.store, &config, Path::new(typed), replace))?;
    let m = &i.manifest;
    board.note(
        Kind::Addon,
        None,
        format!("installed the add-on {} {}", m.name, m.version),
    );
    let mut said = match &i.replaced {
        None => format!("Installed {} {}.", m.title, m.version),
        Some((v, a)) if *a == m.author && *v == m.version => {
            format!("Installed {} {} again.", m.title, m.version)
        }
        Some((v, a)) if *a == m.author => format!("Updated {} from {v} to {}.", m.title, m.version),
        Some((v, _)) => format!("Replaced {} {v} with {} {}.", m.name, m.title, m.version),
    };
    if !i.ungranted.is_empty() {
        said.push_str(" Read what it asks to do, then Grant it.");
    } else if i.new {
        said.push_str(" Switch it on when you want it.");
    }
    Ok(said)
}

/// Grants it what it asks for.
pub fn grant(board: &Board, name: &str) -> Result<String, String> {
    let config = board.config()?;
    let caps = board.run(addons::grant(&board.store, &config, name))?;
    let list: Vec<&str> = caps.iter().map(|c| c.name()).collect();
    if list.is_empty() {
        return Ok(format!("{name} needs nothing granted."));
    }
    board.note(
        Kind::Addon,
        None,
        format!("granted the add-on {name}: {}", list.join(", ")),
    );
    Ok(format!("Granted {name} what it asks for."))
}

pub fn set_enabled(board: &Board, name: &str, on: bool) -> Result<String, String> {
    if !board
        .run(board.store.set_addon_enabled(name, on))
        .map_err(|e| e.to_string())?
    {
        return Err(format!("The board has no add-on called {name}."));
    }
    let state = if on { "on" } else { "off" };
    board.note(Kind::Addon, None, format!("the add-on {name} is {state}"));
    Ok(format!(
        "{name} is {state}. A running board follows within a second."
    ))
}

pub fn set_setting(board: &Board, name: &str, key: &str, value: &str) -> Result<String, String> {
    let config = board.config()?;
    let on = board
        .run(board.store.addon(name))
        .map_err(|e| e.to_string())?
        .is_some_and(|r| r.enabled);
    let v = board.run(addons::set_setting(&board.store, &config, name, key, value))?;
    board.note(
        Kind::Addon,
        None,
        format!("the add-on {name}'s setting {key} is {v:?}"),
    );
    Ok(format!("{name}: {key} is {v:?}. {}", addons::when_set(on)))
}

pub fn remove(board: &Board, name: &str) -> Result<String, String> {
    let config = board.config()?;
    board.run(addons::remove(&board.store, &config, name))?;
    board.note(Kind::Addon, None, format!("removed the add-on {name}"));
    Ok(format!("Removed {name}, with its settings and notes."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_grant_switch_set_and_remove() {
        let d = tempfile::tempdir().expect("dir");
        std::fs::write(
            d.path().join("thea-server.toml"),
            thea_server::config::template("Castle BBS"),
        )
        .expect("write");
        let b = Board::open(d.path()).expect("open");
        assert!(install(&b, " ", false).is_err());
        assert!(install(&b, "/nowhere/at/all", false).is_err());
        assert!(list(&b).expect("list").is_empty());
        // Installing needs a built add-on; the server's tests do that. Here
        // a board that knows an add-on whose files are gone still lists it.
        b.run(b.store.note_addon("ghost", "1.0", 1)).expect("note");
        let l = list(&b).expect("list");
        assert_eq!(l.len(), 1);
        assert!(l[0].status.is_empty() || l[0].status == "Off.", "{}", l[0].status);
        set_enabled(&b, "ghost", true).expect("on");
        let l = list(&b).expect("list");
        assert!(
            l[0].status.starts_with("Its files cannot be read"),
            "{}",
            l[0].status
        );
        assert!(grant(&b, "ghost").is_err(), "no manifest to grant from");
        assert!(set_enabled(&b, "nobody", true).is_err());
        remove(&b, "ghost").expect("remove");
        assert!(list(&b).expect("list").is_empty());
    }
}
