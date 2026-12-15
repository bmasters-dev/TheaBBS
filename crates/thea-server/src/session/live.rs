//! Live events for one session (M4 step 4.5): notices, paging another
//! caller, paging the sysop, and "do not disturb".

use super::{Pending, Session};
use crate::activity::Kind;
use crate::board::{Live, Mailbox};
use crate::facts;
use crate::live::{PAGE_RINGS, PAGING_HOURS, PagingHours};
use std::collections::BTreeSet;
use std::sync::Arc;
use thea_proto::live::{MAX_PAGE_NOTE, MAX_SYSOP_MESSAGE, Notice, NoticeKind, PageAnswer};
use thea_proto::msg::{CONTROL, DialogKind, SlotKind, ToTerminal};
use tokio::time::Instant;
use tracing::{info, warn};

/// A page this caller sent, waiting for an answer.
#[derive(Debug)]
pub(super) struct Paging {
    page: u64,
    /// Who was paged, as the pager is told about them.
    to: String,
    /// The nodes still ringing.
    waiting: BTreeSet<u32>,
    sysop: bool,
    pub(super) until: Instant,
}

/// A line of text from a caller: control characters become spaces, the
/// ends are trimmed, and it is cut to `max` characters.
fn line(s: &str, max: usize) -> String {
    let s: String = s
        .chars()
        .map(|c| if c.is_control() && c != '\n' { ' ' } else { c })
        .take(max)
        .collect();
    s.trim().to_string()
}

/// Said when a caller without keys tries to page someone.
const NO_KEYS_TO_PAGE: &str = "Private chats need your keys for private messages. Set them up in Window, Keys and safety numbers, then page again.";

impl Session {
    /// Where other sessions leave this one's live events, once logged in.
    pub fn mailbox(&self) -> Option<Arc<Mailbox>> {
        self.online.as_ref().map(|o| o.mailbox.clone())
    }

    pub(super) fn notify(&mut self, kind: NoticeKind, text: impl Into<String>) {
        self.out
            .push((CONTROL, ToTerminal::Notify(Notice::new(kind, text))));
    }

    pub(super) fn me(&self) -> Option<(u32, String)> {
        Some((self.node()?, self.user()?.handle.clone()))
    }

    /// Handles everything other sessions left in the mailbox.
    pub fn deliver(&mut self) {
        let Some(m) = self.mailbox() else { return };
        for l in m.take() {
            match l {
                Live::Notice(n) => self.out.push((CONTROL, ToTerminal::Notify(n))),
                Live::Mail { from } => self.mail_arrived(&from),
                Live::PrivateOpen {
                    chat,
                    from_node,
                    from,
                } => {
                    self.open_private(super::private::PrivateLink {
                        chat,
                        peer_node: from_node,
                        peer: from,
                        pager: false,
                        left: false,
                    });
                }
                Live::Private { chat, news } => self.private_news(chat, news),
                Live::Paged {
                    page,
                    from_node,
                    from,
                    note,
                    sysop,
                } => {
                    let busy = self.online.as_ref().is_some_and(|o| o.is_busy());
                    if busy {
                        self.reply_to(page, from_node, PageAnswer::DoNotDisturb);
                    } else {
                        self.asked.insert(page, from_node);
                        self.out.push((
                            CONTROL,
                            ToTerminal::Paged {
                                page,
                                from,
                                note,
                                sysop,
                            },
                        ));
                    }
                }
                Live::Answered {
                    page,
                    node,
                    by,
                    answer,
                } => self.answered(page, node, &by, answer),
                Live::Over { page } => {
                    if self.asked.remove(&page).is_some() {
                        self.out.push((CONTROL, ToTerminal::PageOver { page }));
                    }
                }
                Live::Kicked { by, reason } => self.kicked = Some((by, reason)),
                Live::AddOn { addon, out } => self.addon_news.push((addon, out)),
                Live::Chat { room, news } => {
                    let channels: Vec<u32> = self
                        .slots
                        .iter()
                        .filter(|(_, s)| s.kind == SlotKind::Chat && s.room == room)
                        .map(|(c, _)| *c)
                        .collect();
                    for c in channels {
                        self.out.push((c, ToTerminal::Chat(news.clone())));
                    }
                }
            }
        }
    }

    fn reply_to(&self, page: u64, from_node: u32, answer: PageAnswer) {
        if let Some((node, by)) = self.me() {
            self.board.post(
                from_node,
                Live::Answered {
                    page,
                    node,
                    by,
                    answer,
                },
            );
        }
    }

    /// An answer to this caller's page.
    fn answered(&mut self, page: u64, node: u32, by: &str, answer: PageAnswer) {
        let Some(p) = self.paging.as_mut().filter(|p| p.page == page) else {
            return;
        };
        if !p.waiting.remove(&node) {
            return;
        }
        if answer != PageAnswer::Accept && !p.waiting.is_empty() {
            return;
        }
        let Some(p) = self.paging.take() else { return };
        let text = match answer {
            PageAnswer::Accept => {
                for n in &p.waiting {
                    self.board.post(*n, Live::Over { page });
                }
                self.private_accepted(node, by);
                if p.sysop {
                    format!("The admin ({by}) accepted your chat request.")
                } else {
                    format!("{by} accepted your chat request.")
                }
            }
            _ if p.sysop => "The admin can't chat right now.".to_string(),
            PageAnswer::DoNotDisturb => format!("{} does not want to be disturbed right now.", p.to),
            PageAnswer::Refuse => format!("{} can't chat right now.", p.to),
        };
        self.notify(NoticeKind::Page, text);
    }

    /// Whether `handle` has keys on the board (a private chat needs them).
    async fn has_keys(&self, handle: &str) -> bool {
        let store = &self.board.store;
        match store.user_by_handle(handle).await {
            Ok(Some(u)) => matches!(store.current_keys(u.id).await, Ok(Some(_))),
            _ => false,
        }
    }

    /// Pages the caller on `node` (from the who-is-on list).
    pub(super) async fn page_user(&mut self, node: u32, note: &str) {
        let Some((me, handle)) = self.me() else {
            return self.hostile("a chat request before signing in");
        };
        let refusal = if self.guest {
            Some("Guests can't send chat requests.".to_string())
        } else if self.waiting_for_approval().await {
            Some("Mail and Chat open when the admin approves your account.".to_string())
        } else if node == me {
            Some("You can't ask yourself to chat.".to_string())
        } else if self.paging.is_some() {
            Some("You already sent a chat request. Wait for an answer first.".to_string())
        } else if !self.has_keys(&handle).await {
            Some(NO_KEYS_TO_PAGE.to_string())
        } else {
            let callee = self.board.callee(node);
            let callee_keys = match &callee {
                Some(c) if !c.guest => self.has_keys(&c.handle).await,
                _ => false,
            };
            match callee {
                None => Some("That member has left.".to_string()),
                Some(c) if c.busy => Some(format!("{} does not want to be disturbed right now.", c.handle)),
                Some(c) if c.guest => Some("Guests can't take part in private chats.".to_string()),
                // A private chat is end-to-end encrypted: without keys on
                // both sides it could never connect (#45).
                Some(c) if !callee_keys => Some(format!(
                    "{} has not set up keys for private messages yet, so you can't chat privately.",
                    c.handle
                )),
                Some(c) => {
                    let page = self.board.next_page();
                    let note = line(note, MAX_PAGE_NOTE);
                    self.board.post(
                        node,
                        Live::Paged {
                            page,
                            from_node: me,
                            from: handle.clone(),
                            note,
                            sysop: false,
                        },
                    );
                    info!(from = %handle, to = %c.handle, "page");
                    self.log(Kind::ChatRequest, format!("paged {}", c.handle), None)
                        .await;
                    self.notify(NoticeKind::Page, format!("Asking {} to chat…", c.handle));
                    self.paging = Some(Paging {
                        page,
                        to: c.handle,
                        waiting: BTreeSet::from([node]),
                        sysop: false,
                        until: Instant::now() + PAGE_RINGS,
                    });
                    None
                }
            }
        };
        if let Some(r) = refusal {
            self.notify(NoticeKind::Page, r);
        }
    }

    /// The caller answers a page.
    pub(super) fn answer_page(&mut self, page: u64, answer: PageAnswer) {
        // A page that is over (or never was) is let go quietly: the
        // answer may have crossed with `PageOver`.
        let Some(from) = self.asked.remove(&page) else {
            return;
        };
        self.reply_to(page, from, answer);
        match answer {
            // The window opens when the pager's session hears the answer.
            PageAnswer::Accept => {}
            PageAnswer::DoNotDisturb => self.set_busy(true),
            PageAnswer::Refuse => {}
        }
    }

    /// Turns "do not disturb" on or off; on refuses every page waiting.
    pub(super) fn set_busy(&mut self, on: bool) {
        if self.guest {
            return;
        }
        if let Some(o) = &self.online {
            o.busy(on);
        }
        self.out.push((CONTROL, ToTerminal::DoNotDisturb(on)));
        if on {
            for (page, from) in std::mem::take(&mut self.asked) {
                self.reply_to(page, from, PageAnswer::DoNotDisturb);
                self.out.push((CONTROL, ToTerminal::PageOver { page }));
            }
        }
    }

    /// Whether the sysop's paging hours are open now, in the board's zone.
    pub(super) async fn paging_open(&self) -> bool {
        let store = &self.board.store;
        let hours = PagingHours::from_setting(store.setting(PAGING_HOURS).await.ok().flatten().as_deref());
        let board_tz = facts::json_string(store.setting(facts::TIME_ZONE).await.ok().flatten().as_deref());
        hours.open(thea_store::now(), &facts::time_zone(None, board_tz.as_deref()))
    }

    /// Whether "Page the sysop" would ring someone now (`bbs.admin_available`).
    pub(super) async fn sysop_available(&self) -> bool {
        self.paging_open().await && !self.board.chat_admins(self.node()).is_empty()
    }

    /// `Page`: rings every caller holding `admin.chat` inside paging hours;
    /// otherwise offers to leave a message.
    pub(super) async fn page_sysop(&mut self) {
        let Some((me, handle)) = self.me() else { return };
        // A private chat needs keys, which guests do not have and members
        // waiting for approval may not use yet: they can still reach the
        // sysop, by a message (D-45: how a visitor asks for access).
        let closed = if self.guest {
            Some("Guests can't chat with the admin, but you can leave them a message.")
        } else if self.waiting_for_approval().await {
            Some("Chat opens when the admin approves your account. You can leave them a message meanwhile.")
        } else if !self.has_keys(&handle).await {
            Some(
                "A chat with the admin needs your keys for private messages, which are not set up yet (Window, Keys and safety numbers). You can leave the admin a message instead.",
            )
        } else {
            None
        };
        if let Some(text) = closed {
            let id = self.dialog(DialogKind::Ask {
                text: text.into(),
                max: MAX_SYSOP_MESSAGE as u32,
            });
            self.dialogs.insert(id, Pending::SysopMessage);
            return;
        }
        if self.paging.is_some() {
            return self.notify(
                NoticeKind::Page,
                "You already sent a chat request. Wait for an answer first.",
            );
        }
        let open = self.paging_open().await;
        let mut admins = Vec::new();
        if open {
            for n in self.board.chat_admins(Some(me)) {
                // A sysop without keys could not open the private chat.
                if let Some(c) = self.board.callee(n)
                    && self.has_keys(&c.handle).await
                {
                    admins.push(n);
                }
            }
        }
        if admins.is_empty() {
            let text = if open {
                "The admin is not on right now. Leave a message?"
            } else {
                "The admin is not taking chat requests at this hour. Leave a message?"
            };
            let id = self.dialog(DialogKind::Ask {
                text: text.into(),
                max: MAX_SYSOP_MESSAGE as u32,
            });
            self.dialogs.insert(id, Pending::SysopMessage);
            return;
        }
        let page = self.board.next_page();
        for n in &admins {
            self.board.post(
                *n,
                Live::Paged {
                    page,
                    from_node: me,
                    from: handle.clone(),
                    note: String::new(),
                    sysop: true,
                },
            );
        }
        info!(from = %handle, sysops = admins.len(), "admin asked to chat");
        self.log(Kind::AdminChatRequest, "asked the admin to chat", None)
            .await;
        self.notify(NoticeKind::Page, "Asking the admin to chat…");
        self.paging = Some(Paging {
            page,
            to: "the admin".into(),
            waiting: admins.into_iter().collect(),
            sysop: true,
            until: Instant::now() + PAGE_RINGS,
        });
    }

    /// Keeps a message left for the sysop.
    pub(super) async fn leave_sysop_message(&mut self, text: &str) {
        let body = line(text, MAX_SYSOP_MESSAGE);
        if body.is_empty() {
            return self.message("Nothing was left: the message was empty.");
        }
        let (id, handle) = match self.user() {
            Some(u) if !self.guest => (Some(u.id), u.handle.clone()),
            Some(u) => (None, u.handle.clone()),
            None => return,
        };
        match self.board.store.leave_sysop_message(id, &handle, &body).await {
            Ok(_) => {
                info!(from = %handle, "message left for the admin");
                self.log(Kind::AdminChatRequest, "left a message for the admin", None)
                    .await;
                // Also as mail to each sysop, sealed to them (or waiting
                // for their keys).
                let subject = format!("A message from {handle}");
                let body = crate::mail::body(&body);
                for (id, h) in self.board.store.sysops().await.unwrap_or_default() {
                    crate::mail::system_mail(&self.board, id, &h, &subject, &body).await;
                }
                self.message("Thanks. The admin will see your message.");
            }
            Err(e) => {
                warn!("leaving a message for the admin: {e}");
                self.message("Your message could not be kept just now. Please try later.");
            }
        }
    }

    /// The page rang out: nobody answered.
    pub(super) fn page_timed_out(&mut self) {
        let Some(p) = self.paging.take() else { return };
        for n in &p.waiting {
            self.board.post(*n, Live::Over { page: p.page });
        }
        let text = if p.sysop {
            "The admin did not answer.".to_string()
        } else {
            format!("No answer from {}.", p.to)
        };
        self.notify(NoticeKind::Page, text);
    }
}

/// A caller who leaves ends their pages: a page they sent stops ringing,
/// and pages to them are refused.
impl Drop for Session {
    fn drop(&mut self) {
        if let Some(p) = self.paging.take() {
            for n in &p.waiting {
                self.board.post(*n, Live::Over { page: p.page });
            }
        }
        for (page, from) in std::mem::take(&mut self.asked) {
            self.reply_to(page, from, PageAnswer::Refuse);
        }
        let rooms: Vec<i64> = self
            .slots
            .values()
            .filter(|s| s.kind == SlotKind::Chat)
            .map(|s| s.room)
            .collect();
        for r in rooms {
            self.leave_chat(r);
        }
        // The caller has left the board.
        if let Some(m) = self.me_member().filter(|_| self.node().is_some()) {
            self.happened(thea_addon::Event::SignOut(m));
        }
        let addons: Vec<String> = self.slots.values().filter_map(|s| s.addon.clone()).collect();
        for a in &addons {
            self.leave_addon(a);
        }
        let links: Vec<super::private::PrivateLink> =
            self.slots.values().filter_map(|s| s.private.clone()).collect();
        for l in &links {
            self.leave_private(l);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::line;

    #[test]
    fn lines_are_cleaned_and_cut() {
        assert_eq!(line("  hi\tthere\u{7} ", 100), "hi there");
        assert_eq!(line("abcdef", 3), "abc");
    }
}
