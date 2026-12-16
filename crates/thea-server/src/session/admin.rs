//! The Admin menu's windows on the board (plan-m6.md 6.4, D-64): who is
//! on (disconnect, send a message), the activity log following new rows,
//! what waits for approval, and broadcasts. Each window needs its power
//! (accounts.md §4.2), checked again for every request.

use super::Session;
use super::moderate::Verdict;
use crate::activity::{self, Entry, Kind};
use crate::board::Live;
use crate::facts;
use thea_proto::admin::{
    AdminAsk, AdminNews, AdminPage, LOG_ROWS, LogRow, MAX_DAYS, MAX_REASON, MAX_TEXT, WaitingFile,
    WaitingMember,
};
use thea_proto::live::{Notice, NoticeKind};
use thea_proto::moderation::{Reportable, ReportedLine};
use thea_proto::msg::{CONTROL, SlotKind, ToTerminal};
use thea_store::activity::Filter;
use thea_store::moderation::What;
use tracing::info;

/// What an Activity log window shows, to follow new rows that match.
#[derive(Debug, Clone)]
pub(super) struct LogWatch {
    kind: Option<Kind>,
    user: Option<i64>,
    since: i64,
    /// The newest row sent.
    last: i64,
}

/// The powers behind each window, as fact names.
const MONITOR: &str = "user.may.admin.monitor";
const USERS: &str = "user.may.admin.users";
const FILES: &str = "user.may.admin.files";
const CHAT: &str = "user.may.admin.chat";

impl Session {
    /// The Admin windows this member may open now.
    pub(super) async fn admin_pages(&self) -> Vec<AdminPage> {
        if self.guest || self.user().is_none() {
            return Vec::new();
        }
        let t = self.table().await;
        let may = |p: &str| facts::condition(&t, p);
        let mut pages = Vec::new();
        if may(MONITOR) {
            pages.extend([AdminPage::Who, AdminPage::Log]);
        }
        if may(USERS) || may(FILES) {
            pages.push(AdminPage::Waiting);
        }
        if may(CHAT) {
            pages.push(AdminPage::Broadcast);
        }
        pages
    }

    /// Tells the terminal which Admin windows it may offer, when that
    /// changed; closes those the member may no longer use.
    pub(super) async fn send_powers(&mut self) {
        let pages = self.admin_pages().await;
        if self.powers_sent.as_ref() == Some(&pages) {
            return;
        }
        let gone: Vec<u32> = self
            .slots
            .iter()
            .filter(|(_, s)| s.admin.is_some_and(|p| !pages.contains(&p)))
            .map(|(c, _)| *c)
            .collect();
        for c in gone {
            self.close_slot(c);
        }
        self.out.push((CONTROL, ToTerminal::Powers(pages.clone())));
        self.powers_sent = Some(pages);
    }

    fn admin_channels(&self, page: AdminPage) -> Vec<u32> {
        self.slots
            .iter()
            .filter(|(_, s)| s.admin == Some(page))
            .map(|(c, _)| *c)
            .collect()
    }

    fn tell(&mut self, channel: u32, news: AdminNews) {
        self.out.push((channel, ToTerminal::Admin(news)));
    }

    pub(super) async fn open_admin(&mut self, page: AdminPage) {
        if !self.admin_pages().await.contains(&page) {
            return self.message("That window is for the admin.");
        }
        if let Some(&channel) = self.admin_channels(page).first() {
            self.out.push((CONTROL, ToTerminal::FocusSlot { channel }));
            // Raised, and brought up to date.
            if page == AdminPage::Waiting {
                self.send_waiting(channel).await;
            }
            return;
        }
        let Some(channel) = self.open_slot(SlotKind::Admin, page.title()) else {
            return;
        };
        if let Some(s) = self.slots.get_mut(&channel) {
            s.admin = Some(page);
        }
        self.tell(channel, AdminNews::Opened(page));
        match page {
            AdminPage::Who => self.send_admin_who(channel),
            AdminPage::Log => self.admin_log(channel, None, "", 1).await,
            AdminPage::Waiting => self.send_waiting(channel).await,
            AdminPage::Broadcast => {}
        }
    }

    fn send_admin_who(&mut self, channel: u32) {
        let list = self.board.admin_who(self.connection());
        self.tell(channel, AdminNews::Who(list));
    }

    /// Someone came, went or moved: open Who windows follow.
    pub(super) fn admin_who_changed(&mut self) {
        for c in self.admin_channels(AdminPage::Who) {
            self.send_admin_who(c);
        }
    }

    pub(super) async fn admin_ask(&mut self, channel: u32, ask: AdminAsk) {
        let Some(page) = self.slots.get(&channel).and_then(|s| s.admin) else {
            return self.hostile(&format!(
                "an admin request on channel {channel}, not an Admin window"
            ));
        };
        if !self.admin_pages().await.contains(&page) {
            return self.tell(
                channel,
                AdminNews::Refused("You no longer hold that power.".into()),
            );
        }
        let t = self.table().await;
        let may = |p: &str| facts::condition(&t, p);
        let (users, files) = (may(USERS), may(FILES));
        let done = match (page, ask) {
            (AdminPage::Who, AdminAsk::Disconnect { connection, reason }) => {
                self.disconnect(connection, &reason).await
            }
            (AdminPage::Who, AdminAsk::Message { connection, text }) => {
                self.admin_message(connection, &text).await
            }
            (AdminPage::Log, AdminAsk::Log { kind, username, days }) => {
                let kind = match kind {
                    None => None,
                    Some(k) => match Kind::from_name(&k) {
                        Some(k) => Some(k),
                        None => {
                            return self.tell(
                                channel,
                                AdminNews::Refused(format!("{k} is not a kind of entry.")),
                            );
                        }
                    },
                };
                return self.admin_log(channel, kind, &username, days).await;
            }
            (AdminPage::Waiting, AdminAsk::OpenFile { file }) if files => {
                if let Err(why) = self.open_found_file(file).await {
                    self.tell(channel, AdminNews::Refused(why.into()));
                }
                return;
            }
            (AdminPage::Waiting, AdminAsk::Approve { username }) if users => {
                self.approve_member(&username).await
            }
            (AdminPage::Waiting, AdminAsk::TurnAway { username }) if users => self.turn_away(&username).await,
            (
                AdminPage::Waiting,
                AdminAsk::File {
                    file,
                    approve,
                    reason,
                },
            ) if files => {
                if reason.chars().count() > MAX_REASON {
                    return self.hostile("a reason past the limit");
                }
                let verdict = if approve {
                    Verdict::Approve { bonus_mib: 0 }
                } else {
                    Verdict::Reject { reason }
                };
                self.judge(file, verdict).await
            }
            (AdminPage::Waiting, AdminAsk::LooksFine(what)) if users => self.looks_fine(what).await,
            (AdminPage::Waiting, AdminAsk::Hide(what)) if users => self.hide(what).await,
            (AdminPage::Waiting, AdminAsk::RemovePicture { username }) if users => {
                self.remove_picture_of(&username).await
            }
            (AdminPage::Waiting, AdminAsk::ClearWords { username }) if users => {
                self.clear_words_of(&username).await
            }
            (AdminPage::Waiting, _) => Err("You do not hold the power for that.".into()),
            (AdminPage::Broadcast, AdminAsk::Broadcast { text }) => self.admin_broadcast(&text).await,
            _ => return self.hostile("an admin request for another window"),
        };
        let news = match done {
            Ok(text) => AdminNews::Done(text),
            Err(why) => AdminNews::Refused(why),
        };
        self.tell(channel, news);
        if page == AdminPage::Waiting {
            for c in self.admin_channels(AdminPage::Waiting) {
                self.send_waiting(c).await;
            }
        }
    }

    // ----- Who's online -------------------------------------------------------

    async fn disconnect(&mut self, connection: u32, reason: &str) -> Result<String, String> {
        let reason = reason.trim();
        if reason.chars().count() > MAX_REASON {
            return Err(format!("A reason is at most {MAX_REASON} characters."));
        }
        if Some(connection) == self.connection() {
            return Err("That is your own visit: use Disconnect in the Terminal menu.".into());
        }
        let Some(callee) = self.board.callee(connection) else {
            return Err(format!("Nobody is on connection {connection} now."));
        };
        // A helper watching the board cannot hang up on an admin (C5).
        let admin = |flags: &[String]| flags.iter().any(|f| f == thea_store::templates::ADMIN_FLAG);
        let i_am = self.user().is_some_and(|u| admin(&u.flags));
        if !i_am && !callee.guest {
            let theirs = self.board.store.user_by_username(&callee.username).await;
            if theirs.ok().flatten().is_some_and(|u| admin(&u.flags)) {
                return Err(format!(
                    "{} is an admin: only another admin can disconnect them.",
                    callee.username
                ));
            }
        }
        let by = self.user().map(|u| u.username.clone()).unwrap_or_default();
        let reason = if reason.is_empty() {
            "no reason given".to_string()
        } else {
            reason.to_string()
        };
        if !self.board.post(
            connection,
            Live::Kicked {
                by: by.clone(),
                reason: reason.clone(),
            },
        ) {
            return Err(format!("Nobody is on connection {connection} now."));
        }
        info!(%by, connection, username = %callee.username, %reason, "disconnected a member");
        self.log(
            Kind::Kicked,
            format!(
                "disconnected {} on connection {connection}: {reason}",
                callee.username
            ),
            None,
        )
        .await;
        Ok(format!(
            "{} on connection {connection} is disconnected.",
            callee.username
        ))
    }

    async fn admin_message(&mut self, connection: u32, text: &str) -> Result<String, String> {
        let text = text.trim();
        if text.is_empty() || text.chars().count() > MAX_TEXT {
            return Err(format!("A message is 1 to {MAX_TEXT} characters."));
        }
        let Some(callee) = self.board.callee(connection) else {
            return Err(format!("Nobody is on connection {connection} now."));
        };
        // Shown as "From the admin: …", as a broadcast is.
        let notice = Notice::new(NoticeKind::Broadcast, text);
        if !self.board.post(connection, Live::Notice(notice)) {
            return Err(format!("Nobody is on connection {connection} now."));
        }
        self.log(
            Kind::ChatRequest,
            format!(
                "sent {} on connection {connection} a message: {text}",
                callee.username
            ),
            None,
        )
        .await;
        Ok(format!("Sent to {}.", callee.username))
    }

    /// Another session's admin ended this call (from `deliver`).
    pub(super) async fn kicked(&mut self) {
        let Some((by, reason)) = self.kicked.take() else {
            return;
        };
        info!(address = %self.visitor.address, %by, "disconnected by an admin");
        self.log(Kind::Kicked, format!("disconnected by {by}: {reason}"), None)
            .await;
        self.end(&format!("The admin disconnected you: {reason}"));
    }

    // ----- the activity log ------------------------------------------------

    async fn admin_log(&mut self, channel: u32, kind: Option<Kind>, username: &str, days: u32) {
        let store = self.board.store.clone();
        let username = username.trim();
        let user = if username.is_empty() {
            None
        } else {
            match store.user_by_username(username).await {
                Ok(Some(u)) => Some(u.id),
                _ => {
                    return self.tell(
                        channel,
                        AdminNews::Refused(format!("No member is called {username}.")),
                    );
                }
            }
        };
        let days = i64::from(days.clamp(1, MAX_DAYS));
        let since = thea_store::now() - days * 86_400;
        let filter = Filter {
            since,
            user,
            kind,
            limit: LOG_ROWS as i64 + 1,
            ..Filter::default()
        };
        let mut rows = match store.activity(&filter).await {
            Ok(r) => r,
            Err(e) => {
                return self.tell(
                    channel,
                    AdminNews::Refused(format!("The log could not be read: {e}")),
                );
            }
        };
        let more = rows.len() > LOG_ROWS;
        if more {
            rows.remove(0);
        }
        let last = rows
            .last()
            .map(|r| r.id)
            .unwrap_or(store.last_activity_id().await.unwrap_or(0));
        if let Some(s) = self.slots.get_mut(&channel) {
            s.log = Some(LogWatch {
                kind,
                user,
                since,
                last,
            });
        }
        let rows = rows.into_iter().map(log_row).collect();
        self.tell(
            channel,
            AdminNews::Log {
                rows,
                fresh: true,
                more,
            },
        );
    }

    /// The log grew: open Activity log windows get the new rows that match.
    pub async fn activity_grew(&mut self) {
        let admin = self.user().is_some_and(|u| u.admin) && !self.guest;
        self.tell_update(admin);
        // What was changed may close a chat room to this member.
        self.recheck_rooms().await;
        self.moderated().await;
        // An upload decided in thea-conf: a letter may wait for this member.
        self.deliver_mail().await;
        // "Forget the others" on another computer may have meant this one.
        self.check_token().await;
        let watching: Vec<(u32, LogWatch)> = self
            .slots
            .iter()
            .filter_map(|(c, s)| s.log.clone().map(|w| (*c, w)))
            .collect();
        for (channel, w) in watching {
            let filter = Filter {
                since: w.since,
                user: w.user,
                kind: w.kind,
                limit: LOG_ROWS as i64,
                after: w.last,
            };
            let Ok(rows) = self.board.store.activity(&filter).await else {
                continue;
            };
            let Some(newest) = rows.last().map(|r| r.id) else {
                continue;
            };
            if let Some(l) = self.slots.get_mut(&channel).and_then(|s| s.log.as_mut()) {
                l.last = newest;
            }
            let rows = rows.into_iter().map(log_row).collect();
            self.tell(
                channel,
                AdminNews::Log {
                    rows,
                    fresh: false,
                    more: false,
                },
            );
        }
    }

    /// Tells the member when the admin, here or in thea-conf, removed their
    /// picture or cleared what they wrote (the guide test's C7).
    async fn moderated(&mut self) {
        let Some(me) = self.user().filter(|_| !self.guest).map(|u| u.id) else {
            return;
        };
        let filter = Filter {
            after: self.seen_activity,
            ..Filter::default()
        };
        let Ok(rows) = self.board.store.activity(&filter).await else {
            return;
        };
        if let Some(newest) = rows.iter().map(|r| r.id).max() {
            self.seen_activity = newest;
        }
        self.tell_of_reports(&rows, me).await;
        // Credits given or taken by the admin: a balance on screen follows.
        let credit = Kind::Credit.name();
        if rows.iter().any(|r| r.kind == credit && r.user == Some(me)) {
            self.reshow_if_changed().await;
        }
        // Open Search windows follow profiles hidden, shown or cleared.
        if rows.iter().any(|r| r.kind == Kind::Report.name()) {
            self.search_again().await;
        }
        // Open Waiting for approval windows follow what they list (A21).
        let listed = [
            Kind::NewMember,
            Kind::Approved,
            Kind::Upload,
            Kind::FileApproved,
            Kind::FileRejected,
            Kind::Report,
            Kind::Setting,
        ]
        .map(Kind::name);
        if rows.iter().any(|r| listed.contains(&r.kind.as_str())) {
            for c in self.admin_channels(AdminPage::Waiting) {
                self.send_waiting(c).await;
            }
        }
        for r in rows {
            if r.related != Some(me) || r.user == Some(me) {
                continue;
            }
            let said = if r.text.starts_with("removed ") && r.text.contains("picture") {
                "The admin removed your profile picture."
            } else if r.text.starts_with("cleared what ") {
                "The admin cleared what you wrote about yourself: where you are, your line and your profile fields."
            } else {
                continue;
            };
            self.message(said);
        }
    }

    /// Tells a member who may look after members of reports made since
    /// the last look, by anyone, anywhere (the guide test's A16).
    async fn tell_of_reports(&mut self, rows: &[thea_store::activity::Row], me: i64) {
        let (report, expired) = (Kind::Report.name(), Kind::Expired.name());
        let news: Vec<String> = rows
            .iter()
            .filter(|r| r.kind == report || r.kind == expired)
            .filter_map(|r| {
                let who = r.username.as_deref().unwrap_or("a former member");
                // A member turned away at sign-in has no other way to ask (C19).
                if r.kind == expired {
                    return r.text.contains("refused at sign-in").then(|| {
                        format!(
                            "{who} tried to sign in, but their account has expired. thea-conf, Members, Last day renews it."
                        )
                    });
                }
                // A "profile hidden" entry is under the member hidden.
                if let Some(rest) = r.text.strip_prefix("reported ")
                    && r.user != Some(me)
                {
                    Some(format!(
                        "{who} reported {rest}. Admin, then Waiting for approval, shows the reports."
                    ))
                } else if r.text.starts_with("profile hidden after ") {
                    Some(format!(
                        "{who}'s profile is hidden after its reports, until you look at it."
                    ))
                } else {
                    None
                }
            })
            .collect();
        if news.is_empty() {
            return;
        }
        let t = self.table().await;
        if !facts::condition(&t, USERS) {
            return;
        }
        for n in news {
            self.notify(NoticeKind::Board, n);
        }
    }

    // ----- waiting ---------------------------------------------------------

    async fn send_waiting(&mut self, channel: u32) {
        let store = self.board.store.clone();
        let t = self.table().await;
        let may = [facts::condition(&t, USERS), facts::condition(&t, FILES)];
        let members = if may[0] {
            store
                .waiters()
                .await
                .unwrap_or_default()
                .into_iter()
                .map(|w| WaitingMember {
                    username: w.username,
                    real_name: w.real_name.unwrap_or_default(),
                    joined: w.joined,
                    address: w.address,
                })
                .collect()
        } else {
            Vec::new()
        };
        let mut files = Vec::new();
        if may[1]
            && let Some(id) = self.user().map(|u| u.id)
        {
            let who = crate::files::Who {
                user: id,
                guest: false,
                table: &t,
            };
            for f in store.pending_files().await.unwrap_or_default() {
                let Ok(Some(lib)) = store.library(f.library_id).await else {
                    continue;
                };
                if !crate::files::may(&store, &who, &lib).await.manage {
                    continue;
                }
                files.push(WaitingFile {
                    id: f.id,
                    name: f.name.clone(),
                    title: f.title.clone(),
                    library: lib.name.clone(),
                    uploader: f.uploader.clone(),
                    size: u64::try_from(f.size).unwrap_or(0),
                    uploaded: f.uploaded_at,
                });
            }
        }
        let reports = if may[0] {
            reported(&store).await
        } else {
            Vec::new()
        };
        self.tell(
            channel,
            AdminNews::Waiting {
                members,
                files,
                reports,
                may,
            },
        );
    }

    // ----- reports ---------------------------------------------------------

    async fn member_named(&self, username: &str) -> Result<thea_store::User, String> {
        self.board
            .store
            .user_by_username(username)
            .await
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("No member is called {username}."))
    }

    async fn looks_fine(&mut self, what: Reportable) -> Result<String, String> {
        let Reportable::Profile(username) = what;
        let u = self.member_named(&username).await?;
        let n = self
            .board
            .store
            .clear_reports(What::Profile, u.id)
            .await
            .map_err(|e| e.to_string())?;
        self.log(
            Kind::Report,
            format!(
                "looked at {}'s profile: fine ({} cleared)",
                u.username,
                thea_store::moderation::reports_words(n)
            ),
            Some(u.id),
        )
        .await;
        Ok(format!(
            "{}'s profile is shown again; its reports are cleared.",
            u.username
        ))
    }

    async fn hide(&mut self, what: Reportable) -> Result<String, String> {
        let Reportable::Profile(username) = what;
        let u = self.member_named(&username).await?;
        self.board
            .store
            .hide(What::Profile, u.id)
            .await
            .map_err(|e| e.to_string())?;
        self.log(Kind::Report, format!("hid {}'s profile", u.username), Some(u.id))
            .await;
        Ok(format!("{}'s profile is hidden from members.", u.username))
    }

    async fn remove_picture_of(&mut self, username: &str) -> Result<String, String> {
        let u = self.member_named(username).await?;
        if !self
            .board
            .store
            .remove_picture(u.id)
            .await
            .map_err(|e| e.to_string())?
        {
            return Err(format!("{} has no picture.", u.username));
        }
        self.log(
            Kind::Picture,
            format!("removed {}'s picture", u.username),
            Some(u.id),
        )
        .await;
        Ok(format!("{}'s picture is gone.", u.username))
    }

    async fn clear_words_of(&mut self, username: &str) -> Result<String, String> {
        let u = self.member_named(username).await?;
        self.board
            .store
            .clear_profile(u.id)
            .await
            .map_err(|e| e.to_string())?;
        self.log(
            Kind::Report,
            format!("cleared what {} wrote about themselves", u.username),
            Some(u.id),
        )
        .await;
        Ok(format!("What {} wrote about themselves is cleared.", u.username))
    }

    async fn approve_member(&mut self, username: &str) -> Result<String, String> {
        let store = self.board.store.clone();
        let u = store
            .user_by_username(username)
            .await
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("No member is called {username}."))?;
        let Some(a) = crate::join::approve(&store, &u).await? else {
            return Ok(format!("{} was already approved.", u.username));
        };
        let by = self.user().map(|u| u.username.clone()).unwrap_or_default();
        activity::log(
            &store,
            Entry::new(
                Kind::Approved,
                Some(u.id),
                format!("{} approved by {by}, now on {}", u.username, a.template),
            ),
            // No connection: the admin's connection is not the member's.
        )
        .await;
        Ok(format!(
            "Approved {}: they are now on {}.",
            u.username, a.template
        ))
    }

    async fn turn_away(&mut self, username: &str) -> Result<String, String> {
        let store = self.board.store.clone();
        let u = store
            .user_by_username(username)
            .await
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("No member is called {username}."))?;
        if u.approved {
            return Err(format!(
                "{} is approved already: removing a member is done in thea-conf.",
                u.username
            ));
        }
        let r = crate::removal::remove(&store, &self.board.config, u.id, crate::removal::How::Remove).await?;
        let by = self.user().map(|u| u.username.clone()).unwrap_or_default();
        self.log(
            Kind::NewMember,
            format!("turned away {}, who was waiting ({by})", r.username),
            None,
        )
        .await;
        Ok(format!(
            "Turned {} away: the account is gone, and the username held for a while.",
            r.username
        ))
    }

    // ----- broadcasts ------------------------------------------------------

    async fn admin_broadcast(&mut self, text: &str) -> Result<String, String> {
        let text = text.trim();
        if text.is_empty() || text.chars().count() > MAX_TEXT {
            return Err(format!("A broadcast is 1 to {MAX_TEXT} characters."));
        }
        self.board
            .store
            .broadcast(text, None)
            .await
            .map_err(|e| e.to_string())?;
        self.log(Kind::ChatRequest, format!("broadcast: {text}"), None)
            .await;
        Ok(format!(
            "Sent to everyone on ({} now); it shows within a second.",
            self.board.online_count()
        ))
    }
}

fn log_row(r: thea_store::activity::Row) -> LogRow {
    let who = match (&r.username, r.connection) {
        (Some(h), Some(n)) => format!("{h} (connection {n})"),
        (Some(h), None) => h.clone(),
        (None, Some(n)) => format!("connection {n}"),
        (None, None) => String::new(),
    };
    LogRow {
        id: r.id,
        at: r.at,
        kind: r.kind,
        who,
        text: r.text,
    }
}

/// Everything reported, for the Waiting window.
async fn reported(store: &thea_store::Store) -> Vec<ReportedLine> {
    let all = store.reported().await.unwrap_or_default();
    let ids: Vec<i64> = all.iter().map(|r| r.target).collect();
    let pictures = store.small_pictures(&ids).await.unwrap_or_default();
    let mut out = Vec::new();
    for r in all {
        let What::Profile = r.what;
        let words = store.profile_words(r.target).await.unwrap_or_default();
        out.push(ReportedLine {
            what: Reportable::Profile(r.name),
            hidden: r.hidden.is_some(),
            reports: r
                .reports
                .into_iter()
                .map(|p| (p.reporter, p.reason, p.at))
                .collect(),
            picture: pictures
                .iter()
                .find(|(u, _)| *u == r.target)
                .map(|(_, p)| p.clone()),
            words,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_terminal_knows_every_kind() {
        let board: Vec<&str> = crate::activity::Kind::ALL.iter().map(|k| k.name()).collect();
        assert_eq!(board, thea_proto::admin::LOG_KINDS);
    }
}
