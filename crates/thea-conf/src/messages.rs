//! The Messages page's work: broadcasts to members who are on, and the
//! messages members leave for the admin when nobody answers a page.

use crate::board::Board;
use thea_server::facts;
use thea_server::live::{MAX_BROADCAST, when};

fn words(e: thea_store::StoreError) -> String {
    e.to_string()
}

/// A message left for the admin, ready to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Left {
    pub id: i64,
    pub from: String,
    /// When, in the board's time zone.
    pub at: String,
    pub body: String,
}

/// Shows `text` to everyone who's online, or to one member (by handle).
pub fn broadcast(board: &Board, text: &str, to: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > MAX_BROADCAST {
        return Err(format!("a broadcast has 1 to {MAX_BROADCAST} characters"));
    }
    let to = to.trim();
    let (who, user) = if to.is_empty() {
        ("everyone who's online".to_string(), None)
    } else {
        let u = board
            .run(board.store.user_by_username(to))
            .map_err(words)?
            .ok_or_else(|| format!("there is no member called {to}"))?;
        (u.username, Some(u.id))
    };
    board.run(board.store.broadcast(text, user)).map_err(words)?;
    board.note(
        thea_server::activity::Kind::ChatRequest,
        user,
        format!("sent a broadcast to {who}: {text}"),
    );
    Ok(format!(
        "Sent to {who}. A running board shows it within a second; nobody who comes later sees it."
    ))
}

/// The messages members left, oldest first.
pub fn left(board: &Board) -> Result<Vec<Left>, String> {
    let board_tz = facts::json_string(
        board
            .run(board.store.setting(facts::TIME_ZONE))
            .ok()
            .flatten()
            .as_deref(),
    );
    let tz = facts::time_zone(None, board_tz.as_deref());
    Ok(board
        .run(board.store.admin_messages())
        .map_err(words)?
        .into_iter()
        .map(|m| Left {
            id: m.id,
            from: m.from_username,
            at: when(m.created_at, &tz),
            body: m.body,
        })
        .collect())
}

pub fn delete(board: &Board, id: i64) -> Result<String, String> {
    if board.run(board.store.delete_admin_message(id)).map_err(words)? {
        board.note(
            thea_server::activity::Kind::Setting,
            None,
            "deleted a message left for the admin",
        );
        Ok("Message deleted.".into())
    } else {
        Err("that message was already deleted".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broadcasts_and_messages_left() {
        let d = tempfile::tempdir().expect("dir");
        std::fs::write(
            d.path().join("thea-server.toml"),
            thea_server::config::template("Castle BBS"),
        )
        .expect("write");
        let b = Board::open(d.path()).expect("open");
        b.run(b.store.create_user("Ann", "a good password", false))
            .expect("ann");

        assert!(broadcast(&b, "  ", "").is_err());
        assert!(broadcast(&b, &"x".repeat(MAX_BROADCAST + 1), "").is_err());
        assert!(broadcast(&b, "Hello", "Nobody").is_err());
        assert!(
            broadcast(&b, "Hello all", "")
                .expect("all")
                .starts_with("Sent to everyone who's online.")
        );
        assert!(
            broadcast(&b, "Hi Ann", "ann")
                .expect("ann")
                .starts_with("Sent to Ann.")
        );
        assert_eq!(b.run(b.store.broadcasts_after(0)).expect("sent").len(), 2);

        assert!(left(&b).expect("none").is_empty());
        let id = b
            .run(b.store.leave_admin_message(None, "Ann", "Are you there?"))
            .expect("leave");
        let l = left(&b).expect("one");
        assert_eq!(
            (l[0].from.as_str(), l[0].body.as_str()),
            ("Ann", "Are you there?")
        );
        delete(&b, id).expect("delete");
        assert!(delete(&b, id).is_err());
    }
}
