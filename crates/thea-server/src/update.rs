//! Noticing an update (M9 step 9.2, D-90). TheaBBS never looks for updates
//! itself: they come with the system's own. While the board is open, it
//! checks once a minute whether its program file has been replaced (by a
//! package update, or a new build from the source). Linux then names the
//! running program's file "… (deleted)". The board asks the new file its
//! version and says, once, to close the board and open it again.

use std::path::Path;

/// The board setting `thea-conf` reads: the version waiting, while the
/// board runs an older one. Cleared when the board starts.
pub const WAITING: &str = "board.update_waiting";

/// What the board says about it, everywhere.
pub fn message(version: &str) -> String {
    format!("TheaBBS {version} is installed: close the board and open it again to use it.")
}

/// The version of the program that has replaced this one's file, if it has
/// been replaced by another version. Blocking: it runs the new file.
pub fn waiting() -> Option<String> {
    let link = std::fs::read_link("/proc/self/exe").ok()?;
    let path = link.to_str()?.strip_suffix(" (deleted)")?;
    version_of(Path::new(path)).filter(|v| v != env!("CARGO_PKG_VERSION"))
}

/// What `thea-server --version` says its version is.
pub fn version_of(program: &Path) -> Option<String> {
    let out = std::process::Command::new(program)
        .arg("--version")
        .output()
        .ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let version = text.trim().strip_prefix("thea-server ")?;
    (!version.is_empty() && !version.contains(char::is_whitespace)).then(|| version.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_running_program_that_was_not_replaced_has_nothing_waiting() {
        assert_eq!(waiting(), None);
    }

    #[test]
    fn the_version_comes_from_the_program_itself() {
        let dir = tempfile::tempdir().expect("dir");
        let fake = dir.path().join("thea-server");
        std::fs::write(&fake, "#!/bin/sh\necho thea-server 9.9.9\n").expect("write");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        }
        assert_eq!(version_of(&fake).as_deref(), Some("9.9.9"));
        assert_eq!(version_of(&dir.path().join("missing")), None);
        assert_eq!(
            message("9.9.9"),
            "TheaBBS 9.9.9 is installed: close the board and open it again to use it."
        );
    }
}
