//! The Documents and screens page's work: the board's documents (checked,
//! and imported from Markdown) and its screens (checked as thea-view
//! checks them).

use crate::board::Board;
use std::path::{Path, PathBuf};
use thea_screen::Folder;
use thea_server::documents::{self, Checked};

/// The board's documents folder.
pub fn documents_dir(board: &Board) -> Result<PathBuf, String> {
    let c = board.config()?;
    Ok(c.path(&c.paths.documents))
}

/// The board's screens folder.
pub fn screens_dir(board: &Board) -> Result<PathBuf, String> {
    let c = board.config()?;
    Ok(c.path(&c.paths.screens))
}

/// Every document, with what is wrong with it, if anything.
pub fn documents(board: &Board) -> Result<Vec<Checked>, String> {
    let dir = documents_dir(board)?;
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    documents::check_all(&dir)
}

/// Makes the document `name` from a Markdown file.
pub fn import(board: &Board, file: &Path, name: &str, replace: bool) -> Result<String, String> {
    let said = documents::import(&documents_dir(board)?, file, name.trim(), replace)?;
    board.note(
        thea_server::activity::Kind::Setting,
        None,
        format!("imported the document {}", name.trim()),
    );
    Ok(said)
}

/// One screen and its problems.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    pub name: String,
    /// Empty when it checks clean; a load error is its one problem.
    pub problems: Vec<String>,
}

/// Every screen in the screens folder, checked.
pub fn screens(board: &Board) -> Result<Vec<Screen>, String> {
    let folder = Folder::new(&screens_dir(board)?);
    Ok(folder
        .screens()
        .into_iter()
        .map(|name| {
            let problems = match folder.load(&name) {
                Ok(pkg) => thea_screen::check::check(&name, &pkg, &folder)
                    .into_iter()
                    .map(|p| p.to_string())
                    .collect(),
                Err(e) => vec![e],
            };
            Screen { name, problems }
        })
        .collect())
}

/// Where thea-view is: beside this program, else on the PATH.
pub fn viewer() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|me| Some(me.parent()?.join("thea-view")))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("thea-view"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn documents_and_screens_of_a_new_board() {
        let d = tempfile::tempdir().expect("dir");
        std::fs::write(
            d.path().join("thea-server.toml"),
            thea_server::config::template("Castle BBS"),
        )
        .expect("write");
        let b = Board::open(d.path()).expect("open");
        assert!(documents(&b).expect("none yet").is_empty());

        let md = d.path().join("rules.md");
        std::fs::write(&md, "# Rules\n\nBe kind.\n\n![map](map.png)\n").expect("md");
        let said = import(&b, &md, "rules", false).expect("import");
        assert!(said.contains("Document(name: \"rules\""), "{said}");
        assert!(import(&b, &md, "rules", false).is_err(), "there already");
        import(&b, &md, "rules", true).expect("replace");
        assert!(import(&b, &md, "bad name!", false).is_err());

        let docs = documents(&b).expect("docs");
        assert_eq!(docs.len(), 1);
        assert_eq!(docs[0].name, "rules");
        let p = docs[0].problem.as_deref().unwrap_or("");
        assert!(p.starts_with("no map.png in"), "the picture is missing: {p}");

        let dir = screens_dir(&b).expect("screens");
        std::fs::create_dir_all(dir.join("broken.screen")).expect("folder");
        let s = screens(&b).expect("screens");
        let broken = s.iter().find(|s| s.name == "broken").expect("listed");
        assert!(
            !broken.problems.is_empty(),
            "a screen with no files has a problem"
        );
    }
}
