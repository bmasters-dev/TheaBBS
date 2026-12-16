//! The Mail window for one session (M4 step 4.8, e2e.md §4): folders,
//! recipients' keys, sending sealed letters, and the unread count. The
//! server checks only what it can see: who, how many, how big, how often.

use super::Session;
use crate::activity::Kind;
use crate::board::Live;
use thea_proto::keys::PublicKeys;
use thea_proto::live::{Notice, NoticeKind};
use thea_proto::mail::{AttachmentInfo, MailAsk, MailFolder, MailItem, MailNews, Recipient};
use thea_proto::msg::{CONTROL, SlotKind, ToTerminal};
use thea_store::mail::Folder;
use tracing::{info, warn};

/// Letters sent in one folder listing.
const LIST: u32 = 200;
/// Handles one `Recipients` question may ask about.
const MAX_ASKED: usize = 50;

fn folder(f: MailFolder) -> Folder {
    match f {
        MailFolder::Inbox => Folder::Inbox,
        MailFolder::Sent => Folder::Sent,
        MailFolder::Archive => Folder::Archive,
    }
}

fn wire_folder(f: Folder) -> MailFolder {
    match f {
        Folder::Inbox => MailFolder::Inbox,
        Folder::Sent => MailFolder::Sent,
        Folder::Archive => MailFolder::Archive,
    }
}

impl Session {
    /// `Mail`: opens the Mail window on the inbox.
    pub(super) async fn open_mail(&mut self) {
        if self.member().is_none() {
            return self.message("Guests have no mail. Join the board to write to the members.");
        }
        if self.waiting_for_approval().await {
            return self.message("Mail and Chat open when the admin approves your account.");
        }
        if let Some(channel) = self.open_slot(SlotKind::Mail, "Mail") {
            self.fill_mail(channel).await;
        }
    }

    /// Opens mail (or brings it to the front) with a new letter to `to`.
    /// A name that is not a member's handle but is the board's admin name
    /// (`{bbs.admin}`) stands for everyone holding the `admin` flag.
    pub(super) async fn write_mail(&mut self, to: String) {
        let store = &self.board.store;
        let mut names: Vec<String> = Vec::new();
        for name in to.split(',').map(str::trim).filter(|n| !n.is_empty()) {
            let member = matches!(store.user_by_username(name).await, Ok(Some(_)));
            if !member && name.eq_ignore_ascii_case(self.board.config.board.admin.trim()) {
                for (_, h) in store.admins().await.unwrap_or_default() {
                    if !names.iter().any(|n| n.eq_ignore_ascii_case(&h)) {
                        names.push(h);
                    }
                }
            } else if !names.iter().any(|n| n.eq_ignore_ascii_case(name)) {
                names.push(name.to_string());
            }
        }
        let to = names.join(", ");
        self.open_mail().await;
        let open = self
            .slots
            .iter()
            .find(|(_, s)| s.kind == SlotKind::Mail)
            .map(|(c, _)| *c);
        if let Some(c) = open {
            self.out.push((c, ToTerminal::Mail(MailNews::Write { to })));
        }
    }

    /// The inbox, when the window opens or the call resumes.
    pub(super) async fn fill_mail(&mut self, channel: u32) {
        let m = &self.board.config.mail;
        let limits = MailNews::Limits {
            files: m.attachments,
            bytes: m.attachment_bytes(),
        };
        self.out.push((channel, ToTerminal::Mail(limits)));
        self.send_folder(channel, MailFolder::Inbox).await;
    }

    /// Where the board keeps a sealed attachment.
    pub(super) fn attachment_path(&self, hash: &[u8]) -> std::path::PathBuf {
        crate::removal::attachment_path(&self.board.config, hash)
    }

    /// Removes the files of attachments nothing needs any more.
    pub(super) async fn drop_attachments(&self, hashes: Vec<Vec<u8>>) {
        for h in hashes {
            let p = self.attachment_path(&h);
            if let Err(e) = tokio::fs::remove_file(&p).await
                && e.kind() != std::io::ErrorKind::NotFound
            {
                warn!("removing attachment {}: {e}", p.display());
            }
        }
    }

    async fn send_folder(&mut self, channel: u32, f: MailFolder) {
        let Some((id, _)) = self.member() else { return };
        let news = match self.board.store.mail_folder(id, folder(f), LIST + 1).await {
            Ok(mut copies) => {
                let more = copies.len() > LIST as usize;
                copies.truncate(LIST as usize);
                MailNews::Folder {
                    folder: f,
                    items: copies
                        .into_iter()
                        .map(|c| MailItem {
                            copy: c.id,
                            folder: wire_folder(c.folder),
                            from: c.from,
                            from_system: c.from_system,
                            to: c.to,
                            sent_at: c.sent_at,
                            size: c.size.max(0) as u64,
                            read: c.read,
                            envelope: c.envelope,
                            attachments: c
                                .attachments
                                .into_iter()
                                .map(|a| AttachmentInfo {
                                    id: a.id,
                                    size: a.size.max(0) as u64,
                                    hash: a.hash,
                                })
                                .collect(),
                        })
                        .collect(),
                    more,
                }
            }
            Err(e) => {
                warn!("mail folder: {e}");
                MailNews::Refused("Your mail could not be read just now.".into())
            }
        };
        self.out.push((channel, ToTerminal::Mail(news)));
    }

    /// The unread count for the status bar, `user.new.mail` and
    /// `session.new_mail`.
    pub(super) async fn send_unread(&mut self) {
        let Some((id, _)) = self.member() else { return };
        let n = self.board.store.unread_mail(id).await.unwrap_or(0);
        self.out.push((CONTROL, ToTerminal::UnreadMail(n)));
    }

    /// The unread count changed while a screen is up: send it, and show
    /// the screen again if it says "N new letters" (#73).
    pub(super) async fn unread_changed(&mut self) {
        self.send_unread().await;
        self.reshow_if_changed().await;
    }

    /// Live events that need the store: a letter arrived.
    pub async fn after_deliver(&mut self) {
        if std::mem::take(&mut self.mail_news) {
            self.unread_changed().await;
        }
        self.send_starts().await;
        self.addon_news().await;
        self.kicked().await;
    }

    /// A letter arrived (from `deliver`).
    pub(super) fn mail_arrived(&mut self, from: &str) {
        self.mail_news = true;
        self.out.push((
            CONTROL,
            ToTerminal::Notify(Notice::new(NoticeKind::Mail, format!("New mail from {from}."))),
        ));
        let open: Vec<u32> = self
            .slots
            .iter()
            .filter(|(_, s)| s.kind == SlotKind::Mail)
            .map(|(c, _)| *c)
            .collect();
        for c in open {
            self.out.push((c, ToTerminal::Mail(MailNews::Arrived)));
        }
    }

    fn refuse_mail(&mut self, channel: u32, why: &str) {
        self.out
            .push((channel, ToTerminal::Mail(MailNews::Refused(why.into()))));
    }

    pub(super) async fn mail_ask(&mut self, channel: u32, ask: MailAsk) {
        if self.slots.get(&channel).map(|s| s.kind) != Some(SlotKind::Mail) {
            return self.hostile(&format!("a mail request on channel {channel}, not a Mail window"));
        }
        let Some((me, username)) = self.member() else {
            return self.hostile("a mail request from a guest");
        };
        let store = self.board.store.clone();
        match ask {
            MailAsk::Folder(f) => self.send_folder(channel, f).await,
            MailAsk::Recipients { usernames } => {
                if usernames.len() > MAX_ASKED {
                    return self.hostile("too many recipients asked about");
                }
                let mut out = Vec::with_capacity(usernames.len());
                for h in usernames {
                    let found = match store.user_by_username(h.trim()).await {
                        Ok(Some(u)) if u.id != super::GUEST_ID && u.approved => Some(u),
                        _ => None,
                    };
                    let (name, what) = match found {
                        None => (None, Recipient::Unknown),
                        Some(u) => match store.current_keys(u.id).await {
                            Ok(Some((enc, sign))) => {
                                (Some(u.username), Recipient::Keys(PublicKeys { enc, sign }))
                            }
                            _ => (Some(u.username), Recipient::NoKeys),
                        },
                    };
                    out.push((h, name, what));
                }
                self.out
                    .push((channel, ToTerminal::Mail(MailNews::Recipients(out))));
            }
            MailAsk::Send {
                to,
                envelope,
                attachments,
            } => {
                let limits = self.board.config.mail.clone();
                if to.is_empty() {
                    return self.refuse_mail(channel, "A letter needs someone to go to.");
                }
                if attachments.iter().any(|a| a.hash.len() != 32) {
                    return self.hostile("an attachment hash out of bounds");
                }
                let together: u64 = attachments.iter().map(|a| a.size).sum();
                if attachments.len() > limits.attachments as usize || together > limits.attachment_bytes() {
                    return self.refuse_mail(
                        channel,
                        &format!(
                            "A letter can bring at most {} files, {} MiB together.",
                            limits.attachments, limits.attachment_mib
                        ),
                    );
                }
                if to.len() > limits.max_recipients as usize {
                    return self.refuse_mail(
                        channel,
                        &format!("A letter can go to at most {} people.", limits.max_recipients),
                    );
                }
                if envelope.len() > limits.max_kib as usize * 1024 {
                    return self.refuse_mail(channel, "That letter is too long to send.");
                }
                if limits.per_day > 0 {
                    let since = thea_store::now() - 86_400;
                    if store.mail_sent_since(me, since).await.unwrap_or(0) >= limits.per_day {
                        return self.refuse_mail(
                            channel,
                            &format!("You have sent {} letters today, the most a day.", limits.per_day),
                        );
                    }
                }
                let mut recipients: Vec<(i64, String)> = Vec::new();
                for h in &to {
                    let u = match store.user_by_username(h.trim()).await {
                        Ok(Some(u)) if u.id != super::GUEST_ID && u.approved => u,
                        _ => return self.refuse_mail(channel, &format!("There is no member called {h}.")),
                    };
                    if !matches!(store.current_keys(u.id).await, Ok(Some(_))) {
                        return self.refuse_mail(
                            channel,
                            &format!(
                                "{} has not set up private mail yet. They will at their next visit.",
                                u.username
                            ),
                        );
                    }
                    if !recipients.iter().any(|(id, _)| *id == u.id) {
                        recipients.push((u.id, u.username));
                    }
                }
                let files: Vec<(i64, Vec<u8>)> = attachments
                    .into_iter()
                    .map(|a| (i64::try_from(a.size).unwrap_or(i64::MAX), a.hash))
                    .collect();
                match store
                    .send_mail_with(Some(me), &username, &recipients, &envelope, &files)
                    .await
                {
                    Ok(_) => {
                        info!(from = %username, to = recipients.len(), size = envelope.len(), "mail sent");
                        let to: Vec<&str> = recipients.iter().map(|(_, h)| h.as_str()).collect();
                        self.log(Kind::MailSent, format!("to {}", to.join(", ")), None)
                            .await;
                        self.out.push((channel, ToTerminal::Mail(MailNews::Sent)));
                        for (id, h) in &recipients {
                            self.happened(thea_addon::Event::Mail(thea_addon::Member {
                                id: *id,
                                username: h.clone(),
                                admin: false,
                            }));
                            self.board.post_user(
                                Some(*id),
                                &Live::Mail {
                                    from: username.clone(),
                                },
                            );
                        }
                    }
                    Err(thea_store::StoreError::Refused(why)) => {
                        self.refuse_mail(channel, &format!("The letter was not sent: {why}."));
                    }
                    Err(e) => {
                        warn!("storing mail: {e}");
                        self.refuse_mail(channel, "The letter could not be sent just now.");
                    }
                }
            }
            MailAsk::Read { copy } => {
                if let Ok(true) = store.mark_mail_read(me, copy).await {
                    self.unread_changed().await;
                }
            }
            MailAsk::Move { copy, to } => {
                if let Err(e) = store.move_mail(me, copy, folder(to)).await {
                    self.refuse_mail(channel, &format!("That could not be moved: {e}."));
                }
                self.unread_changed().await;
            }
            MailAsk::Delete { copy } => {
                match store.delete_mail(me, copy).await {
                    Ok(unused) => self.drop_attachments(unused).await,
                    Err(e) => self.refuse_mail(channel, &format!("That could not be deleted: {e}.")),
                }
                self.unread_changed().await;
            }
        }
    }
}
