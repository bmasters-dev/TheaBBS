//! The starter bookmarks (D-118): the set each new member begins with a
//! copy of. The admin makes it from a member's own bookmarks (their own,
//! usually, arranged in the terminal), then tidies it here.

use crate::board::Board;
use thea_server::activity::Kind;

fn words(e: thea_store::StoreError) -> String {
    match e {
        thea_store::StoreError::Refused(why) => why,
        other => other.to_string(),
    }
}

/// A category of the starter set, or Unsorted (`id` `None`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub id: Option<i64>,
    pub name: String,
    pub marks: Vec<Mark>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    pub id: i64,
    pub label: String,
    /// What it opens, in words: "Screen main".
    pub opens: String,
}

/// What a bookmark opens, in words.
pub fn opens(kind: &str, target: &str) -> String {
    let what = match kind {
        "screen" => "Screen",
        "forum" => "Forum",
        "topic" => "Topic",
        "message" => "Forum message",
        "library" => "File library",
        "file" => "File",
        "document" => "Document",
        "chat" => "Chat room",
        other => other,
    };
    match kind {
        "screen" | "document" | "chat" => format!("{what} {target}"),
        _ => format!("{what} number {target}"),
    }
}

/// The starter set: Unsorted first when it holds anything, then the
/// categories in order.
pub fn list(board: &Board) -> Result<Vec<Group>, String> {
    let m = board.run(board.store.bookmarks(None)).map_err(words)?;
    let of = |c: Option<i64>| -> Vec<Mark> {
        m.marks
            .iter()
            .filter(|b| b.category == c)
            .map(|b| Mark {
                id: b.id,
                label: b.label.clone(),
                opens: opens(&b.kind, &b.target),
            })
            .collect()
    };
    let mut out = Vec::new();
    let unsorted = of(None);
    if !unsorted.is_empty() {
        out.push(Group {
            id: None,
            name: "Unsorted".into(),
            marks: unsorted,
        });
    }
    out.extend(m.categories.iter().map(|c| Group {
        id: Some(c.id),
        name: c.name.clone(),
        marks: of(Some(c.id)),
    }));
    Ok(out)
}

/// Logs the change, and says it for the status line.
fn noted(board: &Board, text: String) -> Result<String, String> {
    board.note(Kind::Setting, None, text.clone());
    let mut said = text;
    if let Some(first) = said.get(0..1) {
        said.replace_range(0..1, &first.to_uppercase());
    }
    Ok(format!(
        "{said}. New members begin with the starter set as it is now."
    ))
}

/// Puts a copy of `username`'s bookmarks in place of the starter set.
pub fn copy_from(board: &Board, username: &str) -> Result<String, String> {
    let username = username.trim();
    let u = board
        .run(board.store.user_by_username(username))
        .map_err(words)?
        .ok_or_else(|| format!("there is no member called {username}"))?;
    board
        .run(board.store.copy_bookmarks(Some(u.id), None))
        .map_err(words)?;
    noted(board, format!("made the starter bookmarks from {}'s", u.username))
}

/// Empties the starter set: new members begin with no bookmarks.
pub fn clear(board: &Board) -> Result<String, String> {
    let m = board.run(board.store.bookmarks(None)).map_err(words)?;
    for c in &m.categories {
        board
            .run(board.store.remove_category(None, c.id))
            .map_err(words)?;
    }
    for b in &m.marks {
        board
            .run(board.store.remove_bookmark(None, b.id))
            .map_err(words)?;
    }
    board.note(Kind::Setting, None, "emptied the starter bookmarks");
    Ok("The starter bookmarks are empty: new members begin with none.".into())
}

pub fn rename(board: &Board, id: i64, label: &str) -> Result<String, String> {
    board
        .run(board.store.rename_bookmark(None, id, label))
        .map_err(words)?;
    noted(board, format!("renamed a starter bookmark {:?}", label.trim()))
}

pub fn remove(board: &Board, id: i64) -> Result<String, String> {
    board.run(board.store.remove_bookmark(None, id)).map_err(words)?;
    noted(board, "removed a starter bookmark".into())
}

/// Moves a bookmark one place up or down in its category.
pub fn shift(board: &Board, id: i64, up: bool) -> Result<String, String> {
    let m = board.run(board.store.bookmarks(None)).map_err(words)?;
    let Some(b) = m.marks.iter().find(|b| b.id == id) else {
        return Err("that bookmark is not there any more".into());
    };
    let here: Vec<i64> = m
        .marks
        .iter()
        .filter(|x| x.category == b.category)
        .map(|x| x.id)
        .collect();
    let at = here.iter().position(|x| *x == id).unwrap_or(0);
    let to = if up { at.saturating_sub(1) } else { at + 1 };
    board
        .run(board.store.move_bookmark(None, id, b.category, to))
        .map_err(words)?;
    Ok("Moved.".into())
}

/// Moves a bookmark into another category (`None`: Unsorted), last.
pub fn move_to(board: &Board, id: i64, category: Option<i64>) -> Result<String, String> {
    board
        .run(board.store.move_bookmark(None, id, category, usize::MAX))
        .map_err(words)?;
    Ok("Moved.".into())
}

pub fn add_category(board: &Board, name: &str) -> Result<String, String> {
    board.run(board.store.add_category(None, name)).map_err(words)?;
    noted(
        board,
        format!("added the starter bookmark category {:?}", name.trim()),
    )
}

pub fn rename_category(board: &Board, id: i64, name: &str) -> Result<String, String> {
    board
        .run(board.store.rename_category(None, id, name))
        .map_err(words)?;
    noted(
        board,
        format!("renamed a starter bookmark category {:?}", name.trim()),
    )
}

/// Removes a category; its bookmarks go to Unsorted.
pub fn remove_category(board: &Board, id: i64) -> Result<String, String> {
    board.run(board.store.remove_category(None, id)).map_err(words)?;
    noted(board, "removed a starter bookmark category".into())
}

pub fn shift_category(board: &Board, id: i64, up: bool) -> Result<String, String> {
    let m = board.run(board.store.bookmarks(None)).map_err(words)?;
    let at = m
        .categories
        .iter()
        .position(|c| c.id == id)
        .ok_or("that category is not there any more")?;
    let to = if up { at.saturating_sub(1) } else { at + 1 };
    board
        .run(board.store.move_category(None, id, to))
        .map_err(words)?;
    Ok("Moved.".into())
}
