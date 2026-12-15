//! Private chat for one session (M4 step 4.9, e2e.md §5, D-38): a page
//! accepted opens a window on both sides, and the board relays what the
//! two terminals seal for each other. It never opens, keeps or logs it.

use super::Session;
use crate::board::Live;
use thea_proto::chat::{MAX_RELAY, PrivateAsk, PrivateNews};
use thea_proto::keys::PublicKeys;
use thea_proto::live::NoticeKind;
use thea_proto::msg::{SlotKind, ToTerminal};
use tracing::info;

/// The other end of a private chat window.
#[derive(Debug, Clone)]
pub(super) struct PrivateLink {
    /// The board's number for this chat (from the page counter).
    pub chat: u64,
    pub peer_connection: u32,
    pub peer: String,
    /// This member paged (and waits for the offer).
    pub requester: bool,
    /// The other side left; the window stays until this member closes it.
    pub left: bool,
}

impl Session {
    /// Opens this member's window on a private chat with `peer`; `Start`
    /// follows from `after_deliver`, which can ask the store for keys.
    pub(super) fn open_private(&mut self, link: PrivateLink) {
        let title = format!("Private chat with {}", link.peer);
        if let Some(channel) = self.open_slot(SlotKind::Private, &title) {
            if let Some(slot) = self.slots.get_mut(&channel) {
                slot.private = Some(link);
            }
            self.starts.push(channel);
        } else {
            // Too many windows: the other side is told it ended.
            self.board.post(
                link.peer_connection,
                Live::Private {
                    chat: link.chat,
                    news: PrivateNews::Left,
                },
            );
        }
    }

    /// The page this member sent was accepted by `by` on `connection`.
    pub(super) fn private_accepted(&mut self, connection: u32, by: &str) {
        let Some((me, username)) = self.me() else { return };
        let chat = self.board.next_page();
        info!(between = %username, and = %by, "private chat");
        self.open_private(PrivateLink {
            chat,
            peer_connection: connection,
            peer: by.to_string(),
            requester: true,
            left: false,
        });
        self.board.post(
            connection,
            Live::PrivateOpen {
                chat,
                from_connection: me,
                from: username,
            },
        );
    }

    /// Sends `Start` to windows opened since the last delivery.
    pub(super) async fn send_starts(&mut self) {
        for channel in std::mem::take(&mut self.starts) {
            let Some(link) = self.slots.get(&channel).and_then(|s| s.private.clone()) else {
                continue;
            };
            let peer_keys = match self.board.store.user_by_username(&link.peer).await {
                Ok(Some(u)) => self
                    .board
                    .store
                    .current_keys(u.id)
                    .await
                    .ok()
                    .flatten()
                    .map(|(enc, sign)| PublicKeys { enc, sign }),
                _ => None,
            };
            self.out.push((
                channel,
                ToTerminal::Private(PrivateNews::Start {
                    peer: link.peer,
                    requester: link.requester,
                    peer_keys,
                }),
            ));
        }
    }

    /// News for one of this member's private chats (from `deliver`).
    pub(super) fn private_news(&mut self, chat: u64, news: PrivateNews) {
        let channel = self
            .slots
            .iter()
            .find(|(_, s)| s.private.as_ref().is_some_and(|p| p.chat == chat))
            .map(|(c, _)| *c);
        // A window already closed has told the other side itself.
        if let Some(c) = channel {
            if news == PrivateNews::Left
                && let Some(link) = self.slots.get_mut(&c).and_then(|s| s.private.as_mut())
            {
                link.left = true;
            }
            self.out.push((c, ToTerminal::Private(news)));
        }
    }

    pub(super) fn private_ask(&mut self, channel: u32, ask: PrivateAsk) {
        let Some(link) = self.slots.get(&channel).and_then(|s| s.private.clone()) else {
            return self.hostile(&format!(
                "a private chat request on channel {channel}, not a private chat"
            ));
        };
        let PrivateAsk::Relay(bytes) = ask;
        if bytes.len() > MAX_RELAY {
            return self.hostile("a private chat message too big to relay");
        }
        if !self.flood_ok() {
            return self.notify(NoticeKind::Board, "Slow down a little: that line was not sent.");
        }
        let delivered = self.board.post(
            link.peer_connection,
            Live::Private {
                chat: link.chat,
                news: PrivateNews::Relay(bytes),
            },
        );
        if !delivered {
            self.out.push((channel, ToTerminal::Private(PrivateNews::Left)));
        }
    }

    /// This member's window closed, or the call ended: tell the other side.
    pub(super) fn leave_private(&self, link: &PrivateLink) {
        self.board.post(
            link.peer_connection,
            Live::Private {
                chat: link.chat,
                news: PrivateNews::Left,
            },
        );
    }
}
