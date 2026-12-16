//! Chat rooms for one session (M4 step 4.6): opening a room's window,
//! saying lines, the flood limit, mentions, and leaving.

use super::Session;
use crate::facts;
use std::time::Duration;
use thea_proto::chat::{ChatAsk, ChatLine, ChatNews, LineKind, MAX_LINE};
use thea_proto::live::{Notice, NoticeKind};
use thea_proto::msg::{CONTROL, SlotKind, ToTerminal};
use tokio::time::Instant;
use tracing::{info, warn};

/// Lines a latecomer sees from a room that keeps a log.
const BACKLOG: i64 = 30;

/// A line from a member: control characters become spaces, the ends are
/// trimmed, direction marks and invisible characters go (S4), and it is
/// cut to [`MAX_LINE`] characters.
fn clean(s: &str) -> String {
    let s: String = thea_store::text::plain(s)
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_LINE)
        .collect();
    s.trim().to_string()
}

/// `/me waves` → an action "waves"; anything else is said as is.
fn parse(line: &str) -> (LineKind, String) {
    match line.strip_prefix("/me ") {
        Some(rest) if !rest.trim().is_empty() => (LineKind::Action, rest.trim().to_string()),
        _ => (LineKind::Said, line.to_string()),
    }
}

/// The start of a line, for a mention's notice.
fn excerpt(s: &str) -> String {
    let mut out: String = s.chars().take(80).collect();
    if s.chars().count() > 80 {
        out.push('…');
    }
    out
}

impl Session {
    /// `Chat(name)`: opens the room's window, if the member may come in.
    pub(super) async fn open_chat(&mut self, name: &str) {
        let Some((connection, username)) = self.me() else {
            return;
        };
        if self.guest {
            return self.message("Guests can't chat. Join the board to talk with the members.");
        }
        if self.waiting_for_approval().await {
            return self.message("Mail and Chat open when the admin approves your account.");
        }
        let room = match self.board.store.room_by_name(name).await {
            Ok(Some(r)) => r,
            Ok(None) => {
                warn!(room = %name, "Chat names a room that does not exist: \
                    thea-admin room create {name} \"Title\"");
                return self.message("That chat room is not on this board.");
            }
            Err(e) => {
                warn!("room {name}: {e}");
                return self.message("That chat room is not on this board.");
            }
        };
        if let Some(expr) = &room.access {
            let table = self.table().await;
            if !facts::condition(&table, expr) {
                return self.message("That chat room is not open to you.");
            }
        }
        if let Some((&channel, _)) = self
            .slots
            .iter()
            .find(|(_, s)| s.kind == SlotKind::Chat && s.room == room.id)
        {
            return self.out.push((CONTROL, ToTerminal::FocusSlot { channel }));
        }
        let Some(channel) = self.open_slot(SlotKind::Chat, &room.title) else {
            return;
        };
        if let Some(slot) = self.slots.get_mut(&channel) {
            slot.room = room.id;
        }
        info!(user = %username, room = %room.name, "joined a chat room");
        if self.board.enter_room(room.id, connection, &username) {
            self.board.tell_room(
                room.id,
                &ChatNews::Line(ChatLine {
                    at: thea_store::now(),
                    from: username.clone(),
                    kind: LineKind::Joined,
                    text: format!("{username} came in."),
                }),
            );
            self.board
                .tell_room(room.id, &ChatNews::People(self.board.room_people(room.id)));
        }
        self.fill_chat(channel).await;
    }

    /// Puts the member out of each room they are in that is no longer open
    /// to them, or is gone (the guide test's A5): after a change to the
    /// board, which the activity log announces.
    pub(super) async fn recheck_rooms(&mut self) {
        let rooms: Vec<(u32, i64)> = self
            .slots
            .iter()
            .filter(|(_, s)| s.kind == SlotKind::Chat)
            .map(|(c, s)| (*c, s.room))
            .collect();
        if rooms.is_empty() {
            return;
        }
        let table = self.table().await;
        for (channel, id) in rooms {
            let shut = match self.board.store.room(id).await {
                Ok(Some(r)) => r
                    .access
                    .as_deref()
                    .is_some_and(|e| !facts::condition(&table, e))
                    .then(|| format!("{} is not open to you any more.", r.title)),
                Ok(None) => Some("That chat room is gone.".to_string()),
                Err(_) => None,
            };
            if let Some(why) = shut {
                self.close_slot(channel);
                self.message(&why);
            }
        }
    }

    /// Sends a Chat window the room as it is now (on opening and resuming).
    pub(super) async fn fill_chat(&mut self, channel: u32) {
        let Some(id) = self.slots.get(&channel).map(|s| s.room) else {
            return;
        };
        let room = match self.board.store.room(id).await {
            Ok(Some(r)) => r,
            _ => return,
        };
        let backlog = if room.keep_log {
            self.board
                .store
                .last_lines(room.id, BACKLOG)
                .await
                .unwrap_or_default()
                .into_iter()
                .map(|l| ChatLine {
                    at: l.at,
                    from: l.username,
                    kind: if l.action {
                        LineKind::Action
                    } else {
                        LineKind::Said
                    },
                    text: l.text,
                })
                .collect()
        } else {
            Vec::new()
        };
        if let Some(slot) = self.slots.get_mut(&channel) {
            slot.logged = room.keep_log;
        }
        let news = ChatNews::Room {
            title: room.title,
            topic: room.topic,
            people: self.board.room_people(room.id),
            backlog,
            logged: room.keep_log,
        };
        self.out.push((channel, ToTerminal::Chat(news)));
    }

    /// A Chat window's request.
    pub(super) async fn chat_ask(&mut self, channel: u32, ask: ChatAsk) {
        let Some(room) = self
            .slots
            .get(&channel)
            .filter(|s| s.kind == SlotKind::Chat)
            .map(|s| s.room)
        else {
            return self.hostile(&format!("a chat line on channel {channel}, not a Chat window"));
        };
        let Some((connection, username)) = self.me() else {
            return;
        };
        match ask {
            ChatAsk::Say(text) => {
                let line = clean(&text);
                if line.is_empty() {
                    return;
                }
                if !self.flood_ok() {
                    let c = &self.board.config.chat;
                    let why = format!(
                        "Slow down: at most {} lines in {} seconds. {}",
                        c.flood_lines,
                        c.flood_seconds,
                        thea_proto::chat::NOT_SENT
                    );
                    let news = ChatNews::Line(ChatLine {
                        at: thea_store::now(),
                        from: String::new(),
                        kind: LineKind::Board,
                        text: why,
                    });
                    return self.out.push((channel, ToTerminal::Chat(news)));
                }
                let (kind, text) = parse(&line);
                let store = &self.board.store;
                let r = match store.room(room).await {
                    Ok(Some(r)) => r,
                    _ => return,
                };
                // The admin turned the room's log on or off since this
                // window opened: say so first (T18). A line that would now
                // be kept is not sent until it is said again, knowing.
                let told = self.slots.get(&channel).is_some_and(|s| s.logged);
                if told != r.keep_log {
                    if let Some(slot) = self.slots.get_mut(&channel) {
                        slot.logged = r.keep_log;
                    }
                    let note = if r.keep_log {
                        format!(
                            "This room keeps a log now: what is said here is saved. {}",
                            thea_proto::chat::NOT_SENT
                        )
                    } else {
                        "This room no longer keeps a log.".to_string()
                    };
                    self.out.push((
                        channel,
                        ToTerminal::Chat(ChatNews::Line(ChatLine {
                            at: thea_store::now(),
                            from: String::new(),
                            kind: LineKind::Board,
                            text: note,
                        })),
                    ));
                    if r.keep_log {
                        return;
                    }
                }
                if let Some(m) = self.me_member() {
                    self.happened(thea_addon::Event::Chat(m, r.title.clone()));
                }
                if r.keep_log {
                    let user = self.user().map(|u| u.id);
                    if let Err(e) = store
                        .log_line(room, user, &username, kind == LineKind::Action, &text)
                        .await
                    {
                        warn!("logging a chat line: {e}");
                    }
                }
                self.board.tell_room(
                    room,
                    &ChatNews::Line(ChatLine {
                        at: thea_store::now(),
                        from: username.clone(),
                        kind,
                        text: text.clone(),
                    }),
                );
                for n in self.board.mentioned(&text, connection) {
                    let words = format!(
                        "{username} mentioned you in {}: \u{201c}{}\u{201d}",
                        r.title,
                        excerpt(&text)
                    );
                    self.board.post(
                        n,
                        crate::board::Live::Notice(Notice::new(NoticeKind::Chat, words)),
                    );
                }
            }
        }
    }

    /// Counts a line against the flood limit; whether it may go.
    pub(super) fn flood_ok(&mut self) -> bool {
        let c = &self.board.config.chat;
        let window = Duration::from_secs(u64::from(c.flood_seconds.max(1)));
        let now = Instant::now();
        self.said.retain(|t| now.duration_since(*t) < window);
        if self.said.len() >= c.flood_lines.max(1) as usize {
            return false;
        }
        self.said.push_back(now);
        true
    }

    /// The member left a room: its window closed, or the session ended.
    pub(super) fn leave_chat(&self, room: i64) {
        let Some((connection, username)) = self.me() else {
            return;
        };
        // Another window of the same call may still be in the room.
        if self.board.leave_room(room, connection) {
            self.board.tell_room(
                room,
                &ChatNews::Line(ChatLine {
                    at: thea_store::now(),
                    from: username.clone(),
                    kind: LineKind::Left,
                    text: format!("{username} left."),
                }),
            );
            self.board
                .tell_room(room, &ChatNews::People(self.board.room_people(room)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_actions_and_excerpts() {
        assert_eq!(clean(" hi\tthere\u{7} "), "hi there");
        assert_eq!(parse("/me waves"), (LineKind::Action, "waves".into()));
        assert_eq!(parse("/me "), (LineKind::Said, "/me ".into()));
        assert_eq!(parse("hello"), (LineKind::Said, "hello".into()));
        assert_eq!(excerpt(&"x".repeat(90)).chars().count(), 81);
    }
}
