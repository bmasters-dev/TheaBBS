//! Documents (content.md §2): `.rtext` files in the board's documents
//! folder, opened by the `Document(name, title)` action. A name that is a
//! folder shows one of its files: at random, or in turn (the next one on
//! each call) if the folder holds a file called `in-turn`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use thea_rtext::{Block, Doc, MAX_BYTES};

/// The marker file that makes a folder show its documents in turn.
pub const IN_TURN: &str = "in-turn";

/// A document name: words of letters, digits, `_` and `-`, joined by `/`.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name.split('/').all(|part| {
            !part.is_empty()
                && !part.starts_with('-')
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        })
}

/// Why a document could not be shown: the member sees only "not on this
/// board"; the reason goes to the log.
#[derive(Debug)]
pub struct Missing(pub String);

/// Reads and checks the document `name`. `visits` (the member's number of
/// calls) picks the file for a folder shown in turn.
pub async fn load(dir: &Path, name: &str, visits: u64) -> Result<Doc, Missing> {
    if !valid_name(name) {
        return Err(Missing(format!("{name:?} is not a document name")));
    }
    let root = tokio::fs::canonicalize(dir)
        .await
        .map_err(|e| Missing(format!("{}: {e}", dir.display())))?;
    let base = root.join(name);
    let file = match tokio::fs::metadata(&base).await {
        Ok(m) if m.is_dir() => pick(&base, visits).await?,
        _ => base.with_file_name(format!("{}.rtext", last(name))),
    };
    // The real path must stay inside the folder: no links out of it.
    let real = tokio::fs::canonicalize(&file)
        .await
        .map_err(|e| Missing(format!("{}: {e}", file.display())))?;
    if !real.starts_with(&root) {
        return Err(Missing(format!(
            "{} is outside {}",
            real.display(),
            root.display()
        )));
    }
    let meta = tokio::fs::metadata(&real)
        .await
        .map_err(|e| Missing(format!("{}: {e}", real.display())))?;
    if meta.len() > MAX_BYTES as u64 {
        return Err(Missing(format!(
            "{}: {} bytes; at most {MAX_BYTES}",
            real.display(),
            meta.len()
        )));
    }
    let text = tokio::fs::read_to_string(&real)
        .await
        .map_err(|e| Missing(format!("{}: {e}", real.display())))?;
    Doc::from_ron(&text).map_err(|e| Missing(format!("{}: {e}", real.display())))
}

fn last(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

/// One `.rtext` file from a folder.
async fn pick(folder: &Path, visits: u64) -> Result<PathBuf, Missing> {
    let mut files = Vec::new();
    let mut in_turn = false;
    let mut rd = tokio::fs::read_dir(folder)
        .await
        .map_err(|e| Missing(format!("{}: {e}", folder.display())))?;
    while let Ok(Some(entry)) = rd.next_entry().await {
        let path = entry.path();
        if path.file_name().and_then(|n| n.to_str()) == Some(IN_TURN) {
            in_turn = true;
        } else if path.extension().and_then(|e| e.to_str()) == Some("rtext") {
            files.push(path);
        }
    }
    if files.is_empty() {
        return Err(Missing(format!("{} holds no .rtext files", folder.display())));
    }
    files.sort();
    let n = files.len() as u64;
    let i = if in_turn {
        visits % n
    } else {
        let mut b = [0u8; 8];
        getrandom::fill(&mut b).map_err(|e| Missing(format!("random: {e}")))?;
        u64::from_le_bytes(b) % n
    };
    Ok(files.swap_remove(i as usize))
}

/// The most documents [`all`] lists.
pub const MAX_LISTED: usize = 500;

/// Every document's name, as `Document(...)` takes them, sorted: `.rtext`
/// files in the folder and its folders (not the pictures folder), no
/// links followed, at most [`MAX_LISTED`].
pub async fn all(dir: &Path) -> Vec<String> {
    let mut names = Vec::new();
    let mut folders = vec![(dir.to_path_buf(), String::new(), 0)];
    while let Some((folder, prefix, depth)) = folders.pop() {
        let Ok(mut rd) = tokio::fs::read_dir(&folder).await else {
            continue;
        };
        while let Ok(Some(entry)) = rd.next_entry().await {
            let Some(file) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            let Ok(kind) = entry.file_type().await else {
                continue;
            };
            if kind.is_dir() && depth < 4 && !(depth == 0 && file == PICTURES) {
                folders.push((entry.path(), format!("{prefix}{file}/"), depth + 1));
            } else if kind.is_file()
                && let Some(stem) = file.strip_suffix(".rtext")
            {
                let name = format!("{prefix}{stem}");
                if valid_name(&name) {
                    names.push(name);
                }
            }
            if names.len() >= MAX_LISTED {
                break;
            }
        }
    }
    names.sort();
    names.truncate(MAX_LISTED);
    names
}

/// The window title: the one the screen gave, else the first heading,
/// else the name.
pub fn title(doc: &Doc, given: &str, name: &str) -> String {
    if !given.trim().is_empty() {
        return given.to_string();
    }
    doc.blocks
        .iter()
        .find_map(|b| match b {
            Block::Heading { runs, .. } => {
                let t: String = runs.iter().map(|r| r.text.as_str()).collect();
                (!t.trim().is_empty()).then_some(t)
            }
            _ => None,
        })
        .unwrap_or_else(|| last(name).replace(['_', '-'], " "))
}

/// The folder of board pictures, inside the documents folder.
pub const PICTURES: &str = "pictures";

/// Largest picture file sent.
pub const MAX_PICTURE: u64 = 8 * 1024 * 1024;

/// Most pictures listed for the picker, and most bytes they may hold
/// together (the list is read whole, to know each picture's hash).
pub const MAX_PICTURES: usize = 200;
pub const MAX_PICTURE_BYTES: usize = 64 * 1024 * 1024;

/// The kinds of picture file shown.
fn picture_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    thea_rtext::picture_name(name)
        && [".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp"]
            .iter()
            .any(|e| lower.ends_with(e))
}

/// Reads one board picture; `None` (and a warning in the log) if it is
/// missing, too big or outside the folder.
pub async fn picture(dir: &Path, name: &str) -> Option<Arc<Vec<u8>>> {
    let why = match read_picture(dir, name).await {
        Ok(data) => return Some(data),
        Err(Missing(why)) => why,
    };
    tracing::warn!(picture = %name, "cannot send a picture: {why}");
    None
}

async fn read_picture(dir: &Path, name: &str) -> Result<Arc<Vec<u8>>, Missing> {
    if !picture_file(name) {
        return Err(Missing(format!("{name:?} is not a picture name")));
    }
    let root = tokio::fs::canonicalize(dir.join(PICTURES))
        .await
        .map_err(|e| Missing(format!("{}: {e}", dir.join(PICTURES).display())))?;
    let file = root.join(name);
    let real = tokio::fs::canonicalize(&file)
        .await
        .map_err(|e| Missing(format!("{}: {e}", file.display())))?;
    if !real.starts_with(&root) {
        return Err(Missing(format!(
            "{} is outside {}",
            real.display(),
            root.display()
        )));
    }
    let meta = tokio::fs::metadata(&real)
        .await
        .map_err(|e| Missing(format!("{}: {e}", real.display())))?;
    if !meta.is_file() || meta.len() > MAX_PICTURE {
        return Err(Missing(format!(
            "{}: not a file of at most {MAX_PICTURE} bytes",
            real.display()
        )));
    }
    let data = tokio::fs::read(&real)
        .await
        .map_err(|e| Missing(format!("{}: {e}", real.display())))?;
    Ok(Arc::new(data))
}

/// The board's pictures by name, sorted, within [`MAX_PICTURES`] and
/// [`MAX_PICTURE_BYTES`].
pub async fn pictures(dir: &Path) -> Vec<(String, Arc<Vec<u8>>)> {
    let mut names = Vec::new();
    if let Ok(mut rd) = tokio::fs::read_dir(dir.join(PICTURES)).await {
        while let Ok(Some(entry)) = rd.next_entry().await {
            if let Some(name) = entry.file_name().to_str()
                && picture_file(name)
            {
                names.push(name.to_string());
            }
        }
    }
    names.sort();
    names.truncate(MAX_PICTURES);
    let mut out = Vec::new();
    let mut total = 0;
    for name in names {
        if let Some(data) = picture(dir, &name).await {
            total += data.len();
            if total > MAX_PICTURE_BYTES {
                tracing::warn!(
                    "the pictures folder holds more than {MAX_PICTURE_BYTES} bytes; the rest are not listed"
                );
                break;
            }
            out.push((name, data));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    const DOC: &str = r#"(version: 1, blocks: [Heading(level: 1, runs: [(text: "Rules")])])"#;

    #[tokio::test]
    async fn all_lists_documents_in_folders_but_not_pictures() {
        let d = tempfile::tempdir().unwrap();
        for f in [
            "rules.rtext",
            "news/one.rtext",
            "news/in-turn",
            "pictures/x.rtext",
            "notes.txt",
        ] {
            let p = d.path().join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, DOC).unwrap();
        }
        assert_eq!(all(d.path()).await, ["news/one", "rules"]);
        // And each opens by that name.
        assert!(load(d.path(), "news/one", 0).await.is_ok());
    }

    #[tokio::test]
    async fn the_starter_documents_read() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../starter/documents");
        for name in ["rules", "announcements", "admin"] {
            let doc = load(&dir, name, 0)
                .await
                .unwrap_or_else(|e| panic!("{name}: {}", e.0));
            assert!(!doc.blocks.is_empty(), "{name}");
        }
    }

    #[test]
    fn names() {
        for good in ["rules", "news/2026", "sysop_notes", "a-b"] {
            assert!(valid_name(good), "{good}");
        }
        for bad in [
            "", "../x", "a/../b", "/etc", "a//b", "a.rtext", "-x", "a b", "a\\b",
        ] {
            assert!(!valid_name(bad), "{bad}");
        }
    }

    #[tokio::test]
    async fn files_folders_and_links_out() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        std::fs::write(d.join("rules.rtext"), DOC).unwrap();
        let doc = load(d, "rules", 0).await.unwrap();
        assert_eq!(title(&doc, "", "rules"), "Rules");
        assert_eq!(title(&doc, "House rules", "rules"), "House rules");
        assert!(load(d, "nope", 0).await.is_err());
        assert!(load(d, "../rules", 0).await.is_err());

        // A folder in turn: the next file on each call.
        std::fs::create_dir(d.join("news")).unwrap();
        for (f, t) in [("a", "One"), ("b", "Two")] {
            let src = DOC.replace("Rules", t);
            std::fs::write(d.join("news").join(format!("{f}.rtext")), src).unwrap();
        }
        std::fs::write(d.join("news").join(IN_TURN), "").unwrap();
        let t = |doc: Doc| title(&doc, "", "news");
        assert_eq!(t(load(d, "news", 0).await.unwrap()), "One");
        assert_eq!(t(load(d, "news", 1).await.unwrap()), "Two");
        assert_eq!(t(load(d, "news", 2).await.unwrap()), "One");

        // A link that leads out of the folder is refused.
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("secret.rtext"), DOC).unwrap();
        std::os::unix::fs::symlink(outside.path().join("secret.rtext"), d.join("secret.rtext")).unwrap();
        let e = load(d, "secret", 0).await.unwrap_err();
        assert!(e.0.contains("outside"), "{}", e.0);

        // A broken document is refused with the reason.
        std::fs::write(d.join("bad.rtext"), "(version: 9)").unwrap();
        assert!(load(d, "bad", 0).await.unwrap_err().0.contains("version 9"));
    }
}

/// Turns the Markdown file `file` into the document `name` in `dir`
/// (`<name>.rtext`); `replace` writes over one already there. Says what
/// it wrote.
pub fn import(dir: &Path, file: &Path, name: &str, replace: bool) -> Result<String, String> {
    if !valid_name(name) {
        return Err(format!(
            "{name:?}: a document name is letters, digits, _ and -, with / between folder names"
        ));
    }
    let meta = std::fs::metadata(file).map_err(|e| format!("{}: {e}", file.display()))?;
    if meta.len() > MAX_BYTES as u64 {
        return Err(format!("{}: too big for a document", file.display()));
    }
    let md = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let doc = thea_rtext::from_markdown(&md);
    thea_rtext::check(&doc).map_err(|p| format!("{}: {}", file.display(), p.join("; ")))?;
    let ron = doc.to_ron();
    if ron.len() > MAX_BYTES {
        return Err(format!("{}: too big for a document", file.display()));
    }
    let target = dir.join(format!("{name}.rtext"));
    if target.exists() && !replace {
        return Err(format!("{} exists already", target.display()));
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(&target, ron).map_err(|e| format!("{}: {e}", target.display()))?;
    Ok(format!(
        "Wrote {} ({} blocks). Screens open it with Document(name: {name:?}, title: \"...\").",
        target.display(),
        doc.blocks.len()
    ))
}

/// One document as `check_all` found it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    /// Its name, as screens give it (`news/today`).
    pub name: String,
    /// What is wrong with it, if anything.
    pub problem: Option<String>,
}

/// Reads every document in `dir`: each must load, and the board pictures
/// it shows must be in `<dir>/pictures` (a missing one shows as its words
/// only, #54). Sorted by name.
pub fn check_all(dir: &Path) -> Result<Vec<Checked>, String> {
    let mut files = Vec::new();
    find_rtext(dir, &mut files).map_err(|e| format!("{}: {e}", dir.display()))?;
    files.sort();
    Ok(files
        .iter()
        .map(|f| {
            let name = f
                .strip_prefix(dir)
                .unwrap_or(f)
                .with_extension("")
                .to_string_lossy()
                .replace('\\', "/");
            let read = std::fs::read_to_string(f).map_err(|e| e.to_string());
            let problem = match read.and_then(|t| Doc::from_ron(&t).map_err(|e| e.to_string())) {
                Ok(doc) => {
                    let mut names = Vec::new();
                    picture_names(&doc.blocks, &mut names);
                    let missing: Vec<String> = names
                        .into_iter()
                        .filter(|n| !dir.join("pictures").join(n).is_file())
                        .collect();
                    (!missing.is_empty())
                        .then(|| format!("no {} in {}", missing.join(", "), dir.join("pictures").display()))
                }
                Err(e) => Some(e),
            };
            Checked { name, problem }
        })
        .collect())
}

/// The board pictures a document shows, by file name.
fn picture_names(blocks: &[Block], out: &mut Vec<String>) {
    for b in blocks {
        match b {
            Block::Image {
                source: thea_rtext::Source::Asset(n),
                ..
            } => out.push(n.clone()),
            Block::Quote(inner) => picture_names(inner, out),
            _ => {}
        }
    }
}

fn find_rtext(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        let kind = e.file_type()?;
        if kind.is_dir() {
            find_rtext(&e.path(), out)?;
        } else if kind.is_file() && e.path().extension().is_some_and(|x| x == "rtext") {
            out.push(e.path());
        }
    }
    Ok(())
}
