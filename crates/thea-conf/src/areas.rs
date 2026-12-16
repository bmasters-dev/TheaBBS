//! The Areas page's work: forums, file libraries and their files
//! (scans, uploads waiting for approval, look-alikes), chat rooms, and the
//! permissions a forum or library sets for itself (accounts.md §4.1).

use crate::board::Board;
use std::path::PathBuf;
use thea_server::activity::Kind;
use thea_server::config::Config;
use thea_server::files::size_words;
use thea_server::remove_areas;
use thea_store::chat::Room;
use thea_store::files::{FileRow, FileStatus, Library, View};
use thea_store::forums::Forum;
use thea_store::permissions::{AREA_PERMISSIONS, LIBRARY_PERMISSIONS, Scope, default_expression};
use thea_store::{Store, StoreError};

fn words(e: StoreError) -> String {
    e.to_string()
}

fn size(bytes: i64) -> String {
    size_words(u64::try_from(bytes).unwrap_or(0))
}

// ----- forums --------------------------------------------------------

pub fn forums(board: &Board) -> Result<Vec<Forum>, String> {
    board.run(board.store.forums()).map_err(words)
}

pub fn forum(board: &Board, id: i64) -> Result<Forum, String> {
    board
        .run(board.store.forum(id))
        .map_err(words)?
        .ok_or_else(|| "that forum is no longer on the board".into())
}

pub fn create_forum(board: &Board, name: &str, title: &str) -> Result<(i64, String), String> {
    let c = board
        .run(board.store.create_forum(name.trim(), title))
        .map_err(words)?;
    board.note(Kind::Setting, None, format!("made the forum {}", c.name));
    Ok((
        c.id,
        format!(
            "Made the forum {}. Screens open it with OpenForums(forum: \"{}\").",
            c.title, c.name
        ),
    ))
}

/// Changes a forum's title and description.
pub fn set_forum(board: &Board, id: i64, title: &str, description: &str) -> Result<String, String> {
    let c = forum(board, id)?;
    board
        .run(board.store.rename_forum(&c.name, title, Some(description)))
        .map_err(words)?;
    let mut did = Vec::new();
    if title.trim() != c.title {
        did.push(format!("retitled the forum {} \"{}\"", c.name, title.trim()));
    }
    if description.trim() != c.description.trim() {
        did.push(format!("changed the forum {}'s description", c.name));
    }
    if !did.is_empty() {
        board.note(Kind::Setting, None, did.join("; "));
    }
    Ok(format!("Saved the forum {}.", c.name))
}

/// Moves a forum one place up (or down) in the order members see.
pub fn move_forum(board: &Board, id: i64, up: bool) -> Result<String, String> {
    let all = forums(board)?;
    let at = all
        .iter()
        .position(|c| c.id == id)
        .ok_or("that forum is no longer on the board")?;
    let to = if up { at.checked_sub(1) } else { Some(at + 1) }
        .filter(|t| *t < all.len())
        .ok_or_else(|| {
            format!(
                "{} is {} already",
                all[at].title,
                if up { "first" } else { "last" }
            )
        })?;
    let mut names: Vec<&str> = all.iter().map(|c| c.name.as_str()).collect();
    names.swap(at, to);
    board.run(board.store.order_forums(&names)).map_err(words)?;
    board.note(
        Kind::Setting,
        None,
        format!("forums in order: {}", names.join(", ")),
    );
    Ok(format!("In order: {}.", names.join(", ")))
}

// ----- libraries ----------------------------------------------------------

/// A library with what the page lists about it.
#[derive(Debug, Clone)]
pub struct LibraryInfo {
    pub library: Library,
    pub forum: String,
    pub files: usize,
    pub waiting: usize,
    pub missing: usize,
    pub bytes: String,
    pub folder: PathBuf,
}

pub fn libraries(board: &Board) -> Result<Vec<LibraryInfo>, String> {
    let config = board.config()?;
    let forums = forums(board)?;
    let mut out = Vec::new();
    for l in board.run(board.store.libraries(None)).map_err(words)? {
        out.push(info(board, &config, &forums, l)?);
    }
    Ok(out)
}

fn info(board: &Board, config: &Config, forums: &[Forum], l: Library) -> Result<LibraryInfo, String> {
    let files = board.run(board.store.files(l.id, true, None)).map_err(words)?;
    Ok(LibraryInfo {
        forum: forums
            .iter()
            .find(|c| c.id == l.forum_id)
            .map_or_else(|| "?".into(), |c| c.title.clone()),
        files: files.len(),
        waiting: files.iter().filter(|f| f.status == FileStatus::Pending).count(),
        missing: files.iter().filter(|f| f.missing).count(),
        bytes: size(files.iter().map(|f| f.size).sum()),
        folder: thea_server::files::folder(config, &l),
        library: l,
    })
}

pub fn library(board: &Board, id: i64) -> Result<LibraryInfo, String> {
    let l = board
        .run(board.store.library(id))
        .map_err(words)?
        .ok_or("that library is no longer on the board")?;
    info(board, &board.config()?, &forums(board)?, l)
}

/// Makes a library in a forum, with its folder under the board's.
pub fn create_library(
    board: &Board,
    forum: i64,
    name: &str,
    title: &str,
    uploads: bool,
) -> Result<(i64, String), String> {
    let config = board.config()?;
    let name = name.trim();
    let path = thea_server::files::default_path(name);
    let l = board
        .run(board.store.create_library(forum, name, title, &path, uploads))
        .map_err(words)?;
    let dir = thea_server::files::folder(&config, &l);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    board.note(Kind::Setting, None, format!("made the library {}", l.name));
    Ok((
        l.id,
        format!(
            "Made the library {}. Put files in {} and press Scan.",
            l.title,
            dir.display()
        ),
    ))
}

/// What can be changed about a library, one thing at a time.
#[derive(Debug, Clone)]
pub enum LibraryChange {
    Title(String),
    Description(String),
    Folder(String),
    Uploads(bool),
    Moderated(bool),
    View(View),
    Price(i64),
    /// Moves it to another forum (the guide test's A1).
    Forum(i64),
}

pub fn set_library(board: &Board, id: i64, change: LibraryChange) -> Result<String, String> {
    let l = library(board, id)?.library;
    let s = &board.store;
    let said = match &change {
        LibraryChange::Title(t) => {
            board
                .run(s.set_library(id, Some(t), None, None, None))
                .map_err(words)?;
            format!("{} is now called {}.", l.name, t.trim())
        }
        LibraryChange::Description(d) => {
            board
                .run(s.set_library(id, None, Some(d.trim()), None, None))
                .map_err(words)?;
            format!("Saved {}'s description.", l.name)
        }
        LibraryChange::Folder(f) => {
            let config = board.config()?;
            let all = board.run(s.libraries(None)).map_err(words)?;
            let dir = thea_server::files::new_folder(&config, &all, id, f)?;
            board
                .run(s.set_library(id, None, None, Some(f.trim()), None))
                .map_err(words)?;
            match thea_server::files::outside_question(&config, f) {
                Some(q) => format!("{}'s folder is {}. {q}", l.name, dir.display()),
                None => format!("{}'s folder is {}.", l.name, dir.display()),
            }
        }
        LibraryChange::Uploads(on) => {
            board
                .run(s.set_library(id, None, None, None, Some(*on)))
                .map_err(words)?;
            format!(
                "Members {} upload to {}.",
                if *on { "may" } else { "may not" },
                l.name
            )
        }
        LibraryChange::Moderated(on) => {
            board.run(s.set_library_moderated(id, *on)).map_err(words)?;
            if *on {
                format!("Uploads to {} wait for your approval.", l.name)
            } else {
                format!("Uploads to {} are approved at once.", l.name)
            }
        }
        LibraryChange::View(v) => {
            board.run(s.set_library_view(id, *v)).map_err(words)?;
            format!("{} shows as {} at first.", l.name, v.word())
        }
        LibraryChange::Forum(f) => {
            board.run(s.set_library_forum(id, *f)).map_err(words)?;
            let to = forum(board, *f)?;
            format!(
                "{} is in the forum {} now, with its files, counts, ratings and permissions.",
                l.name, to.title
            )
        }
        LibraryChange::Price(p) => {
            board.run(s.set_library_price(id, *p)).map_err(words)?;
            format!(
                "A download from {} costs {}.",
                l.name,
                thea_server::words::count(*p, "credit", "credits")
            )
        }
    };
    board.note(
        Kind::Setting,
        None,
        format!("library {}: {}", l.name, said.trim_end_matches('.')),
    );
    Ok(match change {
        LibraryChange::Folder(_) => format!("{said} Press Scan to read it."),
        _ => said,
    })
}

/// What removing a forum would take; an error when it can't go yet (#62).
pub fn forum_question(board: &Board, id: i64) -> Result<Option<String>, String> {
    board.run(remove_areas::forum_question(&board.store, id))
}

/// Removes a forum with its topics and messages.
pub fn remove_forum(board: &Board, id: i64) -> Result<String, String> {
    let done = board.run(remove_areas::forum(&board.store, id))?;
    board.note(Kind::Setting, None, done.log);
    Ok(done.text)
}

/// Removes a chat room and the lines it kept.
pub fn remove_room(board: &Board, id: i64) -> Result<String, String> {
    let done = board.run(remove_areas::room(&board.store, id))?;
    board.note(Kind::Setting, None, done.log);
    Ok(done.text)
}

/// What removing a chat room takes, to ask first.
pub fn room_question(board: &Board, id: i64) -> Result<Option<String>, String> {
    board.run(remove_areas::room_question(&board.store, id))
}

/// What removing a library takes, to ask first.
pub fn library_question(board: &Board, id: i64) -> Result<Option<String>, String> {
    board.run(remove_areas::library_question(&board.store, id))
}

/// Forgets a library and its file records; the folder stays.
pub fn remove_library(board: &Board, id: i64) -> Result<String, String> {
    let config = board.config()?;
    let done = board.run(remove_areas::library(&board.store, &config, id))?;
    board.note(Kind::Setting, None, done.log);
    Ok(done.text)
}

/// Reads a library's folder: new, changed, missing and returning files.
/// Async and on its own store handle, so the window can run it in the
/// background.
pub async fn scan(store: &Store, config: &Config, library: &Library) -> Result<String, String> {
    let done = thea_server::files::scan(store, config, library)
        .await
        .map_err(|e| format!("{}: {e}", library.name))?;
    let mut said = format!(
        "{}: {} added, {} changed, {} missing, {} back, {} skipped.",
        library.name,
        done.added.len(),
        done.changed.len(),
        done.missing.len(),
        done.back.len(),
        done.skipped.len()
    );
    if let Some((n, why)) = done.skipped.first() {
        said += &format!(" Skipped {n}: {why}");
        if done.skipped.len() > 1 {
            said += &format!(" (and {} more)", done.skipped.len() - 1);
        }
    }
    Ok(said)
}

// ----- files --------------------------------------------------------------

pub fn files(board: &Board, library: i64) -> Result<Vec<FileRow>, String> {
    board.run(board.store.files(library, true, None)).map_err(words)
}

pub fn file(board: &Board, id: i64) -> Result<FileRow, String> {
    board
        .run(board.store.file(id))
        .map_err(words)?
        .ok_or_else(|| "that file is no longer on the board".into())
}

/// One line about a file, for lists.
pub fn file_line(f: &FileRow) -> String {
    let mut s = size(f.size);
    if f.status == FileStatus::Pending {
        s += " · waiting for approval";
    }
    if f.missing {
        s += " · missing from the folder";
    }
    if f.price > 0 {
        s += &format!(" · {}", thea_server::words::count(f.price, "credit", "credits"));
    }
    s
}

/// A file's description as plain text (formatting is not kept).
pub fn description_text(f: &FileRow) -> String {
    if f.description.is_empty() {
        return String::new();
    }
    thea_rtext::Doc::from_cbor(&f.description)
        .map(|d| thea_rtext::plain(&d))
        .unwrap_or_default()
}

/// Sets a file's title and description (Markdown; empty for none).
pub fn set_file_text(board: &Board, id: i64, title: &str, markdown: &str) -> Result<String, String> {
    let f = file(board, id)?;
    let (body, text) = if markdown.trim().is_empty() {
        (Vec::new(), String::new())
    } else {
        let doc = thea_rtext::from_markdown(markdown);
        thea_rtext::check(&doc).map_err(|p| p.join("; "))?;
        (doc.to_cbor(), thea_rtext::plain(&doc))
    };
    board
        .run(board.store.set_file_text(id, title.trim(), &body, &text))
        .map_err(words)?;
    let mut did = Vec::new();
    if title.trim() != f.title {
        did.push(format!("retitled {} \"{}\"", f.name, title.trim()));
    }
    if body != f.description {
        did.push(format!("changed {}'s description", f.name));
    }
    if !did.is_empty() {
        board.note_about(Kind::Setting, None, Some(id), did.join("; "));
    }
    Ok(format!("Saved {}.", f.name))
}

/// Changes only a file's title; its description stays as it is.
pub fn set_file_title(board: &Board, id: i64, title: &str) -> Result<String, String> {
    let f = file(board, id)?;
    let text = description_text(&f);
    board
        .run(board.store.set_file_text(id, title.trim(), &f.description, &text))
        .map_err(words)?;
    if title.trim() != f.title {
        let did = format!("retitled {} \"{}\"", f.name, title.trim());
        board.note_about(Kind::Setting, None, Some(id), did);
    }
    Ok(format!("Saved {}'s title.", f.name))
}

/// A file's own price; 0 takes its library's.
pub fn set_file_price(board: &Board, id: i64, price: i64) -> Result<String, String> {
    let f = file(board, id)?;
    if price < 0 {
        return Err("a price is 0 or more credits".into());
    }
    board.run(board.store.set_file_price(id, price)).map_err(words)?;
    board.note_about(
        Kind::Setting,
        None,
        Some(id),
        format!("file {} price {price}", f.name),
    );
    Ok(if price == 0 {
        format!("{} costs what its library does.", f.name)
    } else {
        format!(
            "{} costs {}.",
            f.name,
            thea_server::words::count(price, "credit", "credits")
        )
    })
}

/// Who a file counts as uploaded by (empty: nobody).
pub fn set_uploader(board: &Board, id: i64, username: &str) -> Result<String, String> {
    let f = file(board, id)?;
    let username = username.trim();
    let user = if username.is_empty() {
        None
    } else {
        Some(
            board
                .run(board.store.user_by_username(username))
                .map_err(words)?
                .ok_or_else(|| format!("there is no member called {username}"))?,
        )
    };
    board
        .run(board.store.set_uploader(id, user.as_ref().map(|u| u.id)))
        .map_err(words)?;
    let who = user.map_or("nobody".to_string(), |u| u.username);
    board.note_about(
        Kind::Setting,
        None,
        Some(id),
        format!("{} uploader {who}", f.name),
    );
    Ok(format!("{} counts as uploaded by {who}.", f.name))
}

/// An upload waiting for approval, with the files it looks like.
#[derive(Debug, Clone)]
pub struct Waiting {
    pub file: FileRow,
    pub library: String,
    pub looks_like: Vec<String>,
}

pub fn waiting(board: &Board) -> Result<Vec<Waiting>, String> {
    let config = board.config()?;
    let mut out = Vec::new();
    for f in board.run(board.store.pending_files()).map_err(words)? {
        let library = board
            .run(board.store.library(f.library_id))
            .map_err(words)?
            .map_or_else(|| "?".into(), |l| l.title);
        let looks_like = board.run(thea_server::files::looks_like(&board.store, &config, &f));
        out.push(Waiting {
            file: f,
            library,
            looks_like,
        });
    }
    Ok(out)
}

/// Approves an upload, with a bonus of MB for the uploader if given.
pub fn approve(board: &Board, id: i64, bonus_mib: u32) -> Result<String, String> {
    let f = file(board, id)?;
    if f.status != FileStatus::Pending {
        return Ok(format!("{} was already approved.", f.name));
    }
    let config = board.config()?;
    let said = board.run(thea_server::files::approve(&board.store, &config, &f, bonus_mib))?;
    board.note_about(Kind::FileApproved, None, Some(id), format!("{} approved", f.name));
    if bonus_mib > 0 {
        let to = f.uploader.as_deref().unwrap_or("a closed account");
        let what = format!("a bonus of {bonus_mib} MB to {to}, for {}", f.name);
        board.note_about(Kind::Credit, None, Some(id), what);
    }
    Ok(format!(
        "{said} The uploader gets a letter from the board: at once if they are on, else at their next visit."
    ))
}

/// Turns an upload down: it is deleted and the uploader told why.
pub fn reject(board: &Board, id: i64, reason: &str) -> Result<String, String> {
    let f = file(board, id)?;
    if f.status != FileStatus::Pending {
        return Err(format!("{} is approved already: remove it instead", f.name));
    }
    let l = library(board, f.library_id)?.library;
    let config = board.config()?;
    let said = board.run(thea_server::files::reject(&board.store, &config, &l, &f, reason))?;
    let why = if reason.trim().is_empty() {
        String::new()
    } else {
        format!(": {}", reason.trim())
    };
    board.note_about(
        Kind::FileRejected,
        None,
        Some(id),
        format!("{} rejected{why}", f.name),
    );
    Ok(format!(
        "{said} The uploader gets a letter from the board: at once if they are on, else at their next visit."
    ))
}

/// Removes a file from its library and deletes it from the folder.
pub fn remove_file(board: &Board, id: i64) -> Result<String, String> {
    let f = file(board, id)?;
    let i = library(board, f.library_id)?;
    let path = i.folder.join(&f.name);
    match std::fs::remove_file(&path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("{}: {e}", path.display())),
    }
    board.run(board.store.remove_file(id)).map_err(words)?;
    board.note_about(
        Kind::Setting,
        None,
        Some(id),
        format!("removed {} from {}", f.name, i.library.name),
    );
    Ok(format!("Removed {} and deleted {}.", f.name, path.display()))
}

// ----- an area's own permissions -------------------------------------------

/// A permission as one forum or library sets it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AreaPermission {
    pub name: &'static str,
    /// What this area sets, if it does.
    pub here: Option<String>,
    /// What decides it when this area sets nothing.
    pub otherwise: String,
}

/// The permissions a scope can set, with what each is now. A forum
/// sets all eleven (its libraries follow it); a library sets the six file
/// ones.
pub fn area_permissions(board: &Board, scope: Scope) -> Result<Vec<AreaPermission>, String> {
    let (list, wider): (&[&'static str], Scope) = match scope {
        Scope::Forum(_) => (&AREA_PERMISSIONS, Scope::System),
        Scope::Library { forum, .. } => (&LIBRARY_PERMISSIONS, Scope::Forum(forum)),
        Scope::System => return Err("the whole board's are on the Templates and flags page".into()),
    };
    let (kind, id) = match scope {
        Scope::Forum(id) => ("forum", id),
        Scope::Library { id, .. } => ("library", id),
        Scope::System => unreachable!("refused above"),
    };
    let rows = board.run(board.store.permissions()).map_err(words)?;
    let mut out = Vec::new();
    for p in list {
        let here = rows
            .iter()
            .find(|r| r.scope == kind && r.scope_id == Some(id) && r.permission == *p)
            .map(|r| r.expression.clone());
        let otherwise = match board.run(board.store.permission_set(wider, p)).map_err(words)? {
            Some(e) => e,
            None => format!("{} (default)", default_expression(p)),
        };
        out.push(AreaPermission {
            name: p,
            here,
            otherwise,
        });
    }
    Ok(out)
}

/// "the forum main", "the library art", for the activity log.
fn area_name(board: &Board, scope: Scope) -> String {
    match scope {
        Scope::System => "the whole board".into(),
        Scope::Forum(id) => {
            forum(board, id).map_or_else(|_| "a forum".into(), |c| format!("the forum {}", c.name))
        }
        Scope::Library { id, .. } => library(board, id).map_or_else(
            |_| "a library".into(),
            |i| format!("the library {}", i.library.name),
        ),
    }
}

/// Sets a permission for one area; empty lets the wider one decide.
pub fn set_area_permission(board: &Board, scope: Scope, p: &str, text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        board.run(board.store.clear_permission(scope, p)).map_err(words)?;
        board.note(
            Kind::Setting,
            None,
            format!("{p} cleared for {}", area_name(board, scope)),
        );
        return Ok(format!("{p} follows the wider setting again."));
    }
    crate::templates::check_condition(text).map_err(|e| format!("{text:?}: {e}"))?;
    board
        .run(board.store.set_permission(scope, p, text))
        .map_err(words)?;
    board.note(
        Kind::Setting,
        None,
        format!("{p} set to {text} for {}", area_name(board, scope)),
    );
    Ok(format!("{p}: {text}"))
}

// ----- chat rooms ---------------------------------------------------------

pub fn rooms(board: &Board) -> Result<Vec<Room>, String> {
    board.run(board.store.rooms()).map_err(words)
}

pub fn room(board: &Board, id: i64) -> Result<Room, String> {
    board
        .run(board.store.room(id))
        .map_err(words)?
        .ok_or_else(|| "that room is no longer on the board".into())
}

pub fn create_room(board: &Board, name: &str, title: &str) -> Result<(i64, String), String> {
    let r = board
        .run(board.store.create_room(name.trim(), title))
        .map_err(words)?;
    board.note(Kind::Setting, None, format!("made the chat room {}", r.name));
    Ok((
        r.id,
        format!(
            "Made the room {}. Screens open it with Chat(\"{}\").",
            r.title, r.name
        ),
    ))
}

pub fn set_room_topic(board: &Board, id: i64, topic: &str) -> Result<String, String> {
    let r = room(board, id)?;
    board
        .run(board.store.set_room_topic(&r.name, topic.trim()))
        .map_err(words)?;
    let did = match topic.trim() {
        "" => format!("cleared the room {}'s topic", r.name),
        t => format!("set the room {}'s topic: {t}", r.name),
    };
    board.note(Kind::Setting, None, did);
    Ok(format!(
        "{}'s topic is set: members who come in from now on see it.",
        r.title
    ))
}

/// Who may come in: a condition, or empty for every member.
pub fn set_room_access(board: &Board, id: i64, text: &str) -> Result<String, String> {
    let r = room(board, id)?;
    let text = text.trim();
    let access = if text.is_empty() || text.eq_ignore_ascii_case("everyone") {
        None
    } else {
        crate::templates::check_condition(text).map_err(|e| format!("{text:?}: {e}"))?;
        Some(text)
    };
    board
        .run(board.store.set_room_access(&r.name, access))
        .map_err(words)?;
    let who = access.map_or("every member".to_string(), |a| format!("members for whom {a}"));
    board.note(Kind::Setting, None, format!("room {} open to {who}", r.name));
    Ok(format!("{} is open to {who}.", r.title))
}

pub fn set_room_log(board: &Board, id: i64, on: bool) -> Result<String, String> {
    let r = room(board, id)?;
    board.run(board.store.set_room_log(&r.name, on)).map_err(words)?;
    board.note(
        Kind::Setting,
        None,
        format!("room {} log {}", r.name, if on { "on" } else { "off" }),
    );
    Ok(if on {
        format!("{} keeps a log of what is said.", r.title)
    } else {
        format!("{} keeps no log; lines kept so far were deleted.", r.title)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh() -> (tempfile::TempDir, Board) {
        let d = tempfile::tempdir().expect("dir");
        std::fs::write(
            d.path().join("thea-server.toml"),
            thea_server::config::template("Castle BBS"),
        )
        .expect("write");
        let b = Board::open(d.path()).expect("open");
        b.run(thea_server::starter::seed(&b.store)).expect("seed");
        (d, b)
    }

    #[test]
    fn forums_in_order() {
        let (_d, b) = fresh();
        let (games, _) = create_forum(&b, "games", "Games").expect("games");
        assert!(create_forum(&b, "games", "Again").is_err());
        assert!(create_forum(&b, "two words", "Bad").is_err());
        let before: Vec<String> = forums(&b).expect("list").into_iter().map(|c| c.name).collect();
        assert_eq!(before.last().map(String::as_str), Some("games"));
        assert!(move_forum(&b, games, false).is_err(), "last already");
        move_forum(&b, games, true).expect("up");
        let after: Vec<String> = forums(&b).expect("list").into_iter().map(|c| c.name).collect();
        assert_eq!(after[after.len() - 2], "games");
        set_forum(&b, games, "Games and Play", "dice and cards").expect("set");
        let c = forum(&b, games).expect("c");
        assert_eq!(
            (c.title.as_str(), c.description.as_str()),
            ("Games and Play", "dice and cards")
        );
    }

    /// The activity log's texts that mention `what`, oldest first.
    fn notes(b: &Board, what: &str) -> Vec<String> {
        b.run(b.store.activity(&thea_store::activity::Filter::default()))
            .expect("log")
            .into_iter()
            .filter(|r| r.text.contains(what))
            .map(|r| {
                r.text
                    .trim_end_matches(" (by the admin, with thea-conf)")
                    .to_string()
            })
            .collect()
    }

    #[test]
    fn a_library_from_folder_to_approval() {
        let (_d, b) = fresh();
        let main = forums(&b).expect("list")[0].id;
        let (id, said) = create_library(&b, main, "art", "Pictures", true).expect("make");
        assert!(said.contains("press Scan"), "{said}");
        let i = library(&b, id).expect("info");
        assert!(i.folder.is_dir(), "the folder is made");
        std::fs::write(i.folder.join("hello.txt"), "hello").expect("file");

        let config = b.config().expect("config");
        let said = b.run(scan(&b.store, &config, &i.library)).expect("scan");
        assert!(said.starts_with("art: 1 added"), "{said}");
        let f = files(&b, id).expect("files").remove(0);
        assert_eq!(f.name, "hello.txt");

        set_file_text(&b, f.id, "Hello", "A **friendly** file.").expect("text");
        assert_eq!(description_text(&file(&b, f.id).expect("f")), "A friendly file.");
        let rich = file(&b, f.id).expect("f").description;
        set_file_title(&b, f.id, "Hi there").expect("title");
        let g = file(&b, f.id).expect("f");
        assert_eq!(
            (g.title.as_str(), &g.description),
            ("Hi there", &rich),
            "formatting kept"
        );
        // Saving the description unchanged writes nothing; each note says
        // what changed.
        set_file_text(&b, f.id, "Hi there", "A **friendly** file.").expect("same");
        set_file_text(&b, f.id, "Hi there", "Plain now.").expect("text");
        let notes = notes(&b, "hello.txt");
        assert_eq!(
            notes,
            [
                "retitled hello.txt \"Hello\"; changed hello.txt's description",
                "retitled hello.txt \"Hi there\"",
                "changed hello.txt's description",
            ],
        );
        set_file_price(&b, f.id, 3).expect("price");
        assert!(file_line(&file(&b, f.id).expect("f")).contains("3 credits"));
        assert!(set_uploader(&b, f.id, "nobody-here").is_err());

        set_library(&b, id, LibraryChange::Moderated(true)).expect("moderated");
        set_library(&b, id, LibraryChange::View(View::Thumbnails)).expect("view");
        set_library(&b, id, LibraryChange::Price(2)).expect("price");
        assert!(set_library(&b, id, LibraryChange::Title(" ".into())).is_err());
        let l = library(&b, id).expect("info").library;
        assert_eq!((l.moderated, l.view, l.price), (true, View::Thumbnails, 2));
        // Moved to another forum, with everything it has (the guide test's A1).
        let (puzzles, _) = create_forum(&b, "puzzles", "Puzzles").expect("forum");
        let said = set_library(&b, id, LibraryChange::Forum(puzzles)).expect("move");
        assert!(said.contains("in the forum Puzzles now"), "{said}");
        let moved = library(&b, id).expect("info");
        assert_eq!(
            (moved.library.forum_id, moved.forum.as_str()),
            (puzzles, "Puzzles")
        );
        assert_eq!(moved.library.price, 2);
        assert!(set_library(&b, id, LibraryChange::Forum(9999)).is_err());
        assert!(
            library_question(&b, id)
                .expect("asks")
                .is_some_and(|q| q.contains("1 file")),
            "says what goes"
        );

        assert!(
            waiting(&b).expect("waiting").is_empty(),
            "scanned files are approved"
        );
        assert!(reject(&b, f.id, "").is_err(), "approved already");

        let said = remove_file(&b, f.id).expect("remove");
        assert!(said.starts_with("Removed hello.txt"), "{said}");
        assert!(!i.folder.join("hello.txt").exists());
        let said = remove_library(&b, id).expect("remove library");
        assert!(said.contains("still there"), "{said}");
        assert!(i.folder.is_dir());
    }

    #[test]
    fn two_libraries_never_share_a_folder() {
        let (_d, b) = fresh();
        let main = forums(&b).expect("list")[0].id;
        let (art, _) = create_library(&b, main, "art", "Pictures", true).expect("art");
        let (games, _) = create_library(&b, main, "games", "Games", true).expect("games");
        let art_dir = library(&b, art).expect("info").folder;
        for clash in ["files/art", "files/art/sub", "files", "files/./art"] {
            let r = set_library(&b, games, LibraryChange::Folder(clash.into()));
            assert!(
                r.as_ref().is_err_and(|e| e.contains("already keeps its files")),
                "{clash}: {r:?}"
            );
        }
        assert!(art_dir.is_dir());
        let said = set_library(&b, games, LibraryChange::Folder("files/games2/new".into())).expect("new");
        assert!(said.contains("games2"), "{said}");
        assert!(library(&b, games).expect("info").folder.is_dir(), "made");
        // Its own folder again is fine.
        set_library(&b, games, LibraryChange::Folder("files/games2/new".into())).expect("same");
    }

    #[test]
    fn uploads_waiting_for_approval() {
        let (_d, b) = fresh();
        let main = forums(&b).expect("list")[0].id;
        let (lib, _) = create_library(&b, main, "art", "Pictures", true).expect("make");
        let ann = b
            .run(b.store.create_user("Ann", "a good password", false))
            .expect("ann");
        let folder = library(&b, lib).expect("info").folder;
        let mut ids = Vec::new();
        for (n, name) in [(1u8, "keep.txt"), (2, "drop.txt")] {
            std::fs::write(folder.join(name), name).expect("write");
            let f = b
                .run(b.store.add_file(&thea_store::files::NewFile {
                    library: lib,
                    name,
                    title: "",
                    description: &[],
                    description_text: "",
                    size: 8,
                    hash: [n; 32],
                    file_date: 0,
                    uploaded_by: Some(ann.id),
                    status: FileStatus::Pending,
                }))
                .expect("add");
            ids.push(f.id);
        }
        let w = waiting(&b).expect("waiting");
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].library, "Pictures");
        assert_eq!(library(&b, lib).expect("info").waiting, 2);

        let said = approve(&b, ids[0], 5).expect("approve");
        assert!(
            said.starts_with("Approved keep.txt, with a bonus of 5.0 MB."),
            "{said}"
        );
        assert!(
            approve(&b, ids[0], 0)
                .expect("again")
                .contains("already approved")
        );
        let said = reject(&b, ids[1], "blurry").expect("reject");
        assert!(said.starts_with("Turned down drop.txt"), "{said}");
        assert!(!folder.join("drop.txt").exists(), "deleted");
        assert!(waiting(&b).expect("waiting").is_empty());

        let log = b
            .run(b.store.activity(&thea_store::activity::Filter::default()))
            .expect("log");
        let texts: Vec<&str> = log.iter().map(|r| r.text.as_str()).collect();
        assert!(
            texts.iter().any(|t| t.starts_with("drop.txt rejected: blurry")),
            "{texts:?}"
        );
        assert!(
            texts.iter().any(|t| t.starts_with("a bonus of 5 MB to Ann")),
            "{texts:?}"
        );
    }

    #[test]
    fn an_area_sets_its_own_permissions() {
        let (_d, b) = fresh();
        let main = forums(&b).expect("list")[0].id;
        let (id, _) = create_library(&b, main, "staff", "Staff files", false).expect("make");
        let lib = Scope::Library { id, forum: main };
        let conf = Scope::Forum(main);
        assert_eq!(area_permissions(&b, conf).expect("conf").len(), 11);
        let p = area_permissions(&b, lib).expect("lib");
        assert_eq!(p.len(), 6);
        assert_eq!(p[0].here, None);

        set_area_permission(&b, conf, "download", "user.visits > 3").expect("conf");
        let p = area_permissions(&b, lib).expect("lib");
        let dl = p.iter().find(|p| p.name == "download").expect("dl");
        assert_eq!(dl.otherwise, "user.visits > 3", "the forum decides");

        assert!(set_area_permission(&b, lib, "download", "admin or").is_err());
        set_area_permission(&b, lib, "download", "sysop").expect("lib");
        let p = area_permissions(&b, lib).expect("lib");
        assert_eq!(
            p.iter()
                .find(|p| p.name == "download")
                .and_then(|p| p.here.clone())
                .as_deref(),
            Some("sysop")
        );
        set_area_permission(&b, lib, "download", "").expect("clear");
        let p = area_permissions(&b, lib).expect("lib");
        assert_eq!(
            p.iter()
                .find(|p| p.name == "download")
                .and_then(|p| p.here.clone()),
            None
        );
        assert!(area_permissions(&b, Scope::System).is_err());
    }

    #[test]
    fn chat_rooms() {
        let (_d, b) = fresh();
        let (id, said) = create_room(&b, "lounge", "The Lounge").expect("room");
        assert!(said.contains("Chat(\"lounge\")"), "{said}");
        set_room_topic(&b, id, "Welcome!").expect("topic");
        assert!(set_room_access(&b, id, "admin or").is_err());
        set_room_access(&b, id, "\"vip\" in user.flags").expect("access");
        set_room_log(&b, id, true).expect("log");
        let r = room(&b, id).expect("room");
        assert_eq!(r.topic, "Welcome!");
        assert_eq!(
            notes(&b, "lounge"),
            [
                "made the chat room lounge",
                "set the room lounge's topic: Welcome!",
                "room lounge open to members for whom \"vip\" in user.flags",
                "room lounge log on",
            ]
        );
        assert_eq!(r.access.as_deref(), Some("\"vip\" in user.flags"));
        assert!(r.keep_log);
        set_room_access(&b, id, "").expect("everyone");
        assert_eq!(room(&b, id).expect("room").access, None);
    }
}
