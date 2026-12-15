//! Where the programs find the files they share: the bundled fonts, the
//! icons and the starter board (D-77).
//!
//! In a release (`bin/` beside `share/theabbs/`) or an install under a
//! prefix such as `/usr/local`, they are in `../share/theabbs/` from the
//! program. Run from the source tree, they are where the repository keeps
//! them. `THEABBS_SHARE` names another folder that holds them.

use std::path::{Path, PathBuf};

/// The shared files a program may need.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shared {
    /// The bundled fonts (`assets/fonts` in the source tree).
    Fonts,
    /// The window icons (`assets/icons`).
    Icons,
    /// The starter board a new board begins with (`starter`).
    Starter,
}

impl Shared {
    /// The folder's name under `share/theabbs/`.
    pub fn name(self) -> &'static str {
        match self {
            Shared::Fonts => "fonts",
            Shared::Icons => "icons",
            Shared::Starter => "starter",
        }
    }

    /// Where the source tree keeps it, from the repository's top.
    fn in_source(self) -> &'static str {
        match self {
            Shared::Fonts => "assets/fonts",
            Shared::Icons => "assets/icons",
            Shared::Starter => "starter",
        }
    }
}

/// The folder holding `what`: the first that exists of `$THEABBS_SHARE`,
/// `share/theabbs` beside the program's own folder, and the source tree.
/// If none exists, the source tree's path, so an error names it.
pub fn folder(what: Shared) -> PathBuf {
    let from_env = std::env::var_os("THEABBS_SHARE").map(PathBuf::from);
    let exe = std::env::current_exe().ok();
    pick(what, from_env.as_deref(), exe.as_deref())
}

fn pick(what: Shared, from_env: Option<&Path>, exe: Option<&Path>) -> PathBuf {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(what.in_source());
    let installed = exe
        .and_then(Path::parent)
        .and_then(Path::parent)
        .map(|prefix| prefix.join("share/theabbs").join(what.name()));
    from_env
        .map(|d| d.join(what.name()))
        .into_iter()
        .chain(installed)
        .find(|d| d.is_dir())
        .unwrap_or(source)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_finds_its_files_beside_bin_and_the_source_tree_is_the_fallback() {
        let dir = std::env::temp_dir().join(format!("thea-shared-{}", std::process::id()));
        let fonts = dir.join("share/theabbs/fonts");
        std::fs::create_dir_all(&fonts).expect("folder");
        std::fs::create_dir_all(dir.join("bin")).expect("folder");
        let exe = dir.join("bin/thea-term");
        assert_eq!(pick(Shared::Fonts, None, Some(&exe)), fonts);
        // Not in the release: the source tree.
        let icons = pick(Shared::Icons, None, Some(&exe));
        assert!(icons.ends_with("assets/icons") && icons.is_dir());
        // THEABBS_SHARE comes first.
        let other = dir.join("other");
        std::fs::create_dir_all(other.join("fonts")).expect("folder");
        assert_eq!(pick(Shared::Fonts, Some(&other), Some(&exe)), other.join("fonts"));
        assert!(
            pick(Shared::Starter, None, None)
                .join("screens/sign_in.screen")
                .exists()
        );
        std::fs::remove_dir_all(&dir).expect("clean up");
    }
}
