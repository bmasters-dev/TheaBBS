//! The Sysop menu's windows on the board (plan-m6.md 6.4, D-64): who is
//! on (disconnect, send a message), the activity log following new rows,
//! what waits for approval, and broadcasts. Each window needs its power
//! (accounts.md §4.2), checked again for every request.

use super::Session;
use super::moderate::Verdict;
use crate::activity::{self, Entry, Kind};
use crate::board::Live;
use crate::facts;
use thea_proto::live::{Notice, NoticeKind};
use thea_proto::moderation::{Reportable, ReportedLine};
use thea_proto::msg::{CONTROL, SlotKind, ToTerminal};
use thea_proto::sysop::{
    LOG_ROWS, LogRow, MAX_DAYS, MAX_REASON, MAX_TEXT, SysopAsk, SysopNews, SysopPage, WaitingFile,
    WaitingMember,
};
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
    /// The Sysop windows this caller may open now.
    pub(super) async fn sysop_pages(&self) -> Vec<SysopPage> {
        if self.guest || self.user().is_none() {
            return Vec::new();
        }
        let t = self.table().await;
        let may = |p: &str| facts::condition(&t, p);
        let mut pages = Vec::new();
        if may(MONITOR) {
            pages.extend([SysopPage::Who, SysopPage::Log]);
        }
        if may(USERS) || may(FILES) {
            pages.push(SysopPage::Waiting);
        }
        if may(CHAT) {
            pages.push(SysopPage::Broadcast);
        }
        pages
    }

    /// Tells the terminal which Sysop windows it may offer, when that
    /// changed; closes those the caller may no longer use.
    pub(super) async fn send_powers(&mut self) {
        let pages = self.sysop_pages().await;
        if self.powers_sent.as_ref() == Some(&pages) {
            return;
        }
        let gone: Vec<u32> = self
            .slots
            .iter()
            .filter(|(_, s)| s.sysop.is_some_and(|p| !pages.contains(&p)))
            .map(|(c, _)| *c)
            .collect();
        for c in gone {
            self.close_slot(c);
        }
        self.out.push((CONTROL, ToTerminal::Powers(pages.clone())));
        self.powers_sent = Some(pages);
    }

    fn sysop_channels(&self, page: SysopPage) -> Vec<u32> {
        self.slots
            .iter()
            .filter(|(_, s)| s.sysop == Some(page))
            .map(|(c, _)| *c)
            .collect()
    }

    fn tell(&mut self, channel: u32, news: SysopNews) {
        self.out.push((channel, ToTerminal::Sysop(news)));
    }

    pub(super) async fn open_sysop(&mut self, page: SysopPage) {
        if !self.sysop_pages().await.contains(&page) {
            return self.message("That window is for the sysop.");
        }
        if let Some(&channel) = self.sysop_channels(page).first() {
            self.out.push((CONTROL, ToTerminal::FocusSlot { channel }));
            // Raised, and brought up to date.
            if page == SysopPage::Waiting {
                self.send_waiting(channel).await;
            }
            return;
        }
        let Some(channel) = self.open_slot(SlotKind::Sysop, page.title()) else {
            return;
        };
        if let Some(s) = self.slots.get_mut(&channel) {
            s.sysop = Some(page);
        }
        self.tell(channel, SysopNews::Opened(page));
        match page {
            SysopPage::Who => self.send_sysop_who(channel),
            SysopPage::Log => self.sysop_log(channel, None, "", 1).await,
            SysopPage::Waiting => self.send_waiting(channel).await,
            SysopPage::Broadcast => {}
        }
    }

    fn send_sysop_who(&mut self, channel: u32) {
        let list = self.board.sysop_who(self.node());
        self.tell(channel, SysopNews::Who(list));
    }

    /// Someone came, went or moved: open Who windows follow.
    pub(super) fn sysop_who_changed(&mut self) {
        for c in self.sysop_channels(SysopPage::Who) {
            self.send_sysop_who(c);
        }
    }

    pub(super) async fn sysop_ask(&mut self, channel: u32, ask: SysopAsk) {
        let Some(page) = self.slots.get(&channel).and_then(|s| s.sysop) else {
            return self.hostile(&format!(
                "a sysop request on channel {channel}, not a Sysop window"
            ));
        };
        if !self.sysop_pages().await.contains(&page) {
            return self.tell(
                channel,
                SysopNews::Refused("You no longer hold that power.".into()),
            );
        }
        let t = self.table().await;
        let may = |p: &str| facts::condition(&t, p);
        let (users, files) = (may(USERS), may(FILES));
        let done = match (page, ask) {
            (SysopPage::Who, SysopAsk::Disconnect { node, reason }) => self.disconnect(node, &reason).await,
            (SysopPage::Who, SysopAsk::Message { node, text }) => self.sysop_message(node, &text).await,
            (SysopPage::Log, SysopAsk::Log { kind, handle, days }) => {
                let kind = match kind {
                    None => None,
                    Some(k) => match Kind::from_name(&k) {
                        Some(k) => Some(k),
                        None => {
                            return self.tell(
                                channel,
                                SysopNews::Refused(format!("{k} is not a kind of entry.")),
                            );
                        }
                    },
                };
                return self.sysop_log(channel, kind, &handle, days).await;
            }
            (SysopPage::Waiting, SysopAsk::Approve { handle }) if users => self.approve_member(&handle).await,
            (SysopPage::Waiting, SysopAsk::TurnAway { handle }) if users => self.turn_away(&handle).await,
            (
                SysopPage::Waiting,
                SysopAsk::File {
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
            (SysopPage::Waiting, SysopAsk::LooksFine(what)) if users => self.looks_fine(what).await,
            (SysopPage::Waiting, SysopAsk::Hide(what)) if users => self.hide(what).await,
            (SysopPage::Waiting, SysopAsk::RemovePicture { handle }) if users => {
                self.remove_picture_of(&handle).await
            }
            (SysopPage::Waiting, SysopAsk::ClearWords { handle }) if users => {
                self.clear_words_of(&handle).await
            }
            (SysopPage::Waiting, _) => Err("You do not hold the power for that.".into()),
            (SysopPage::Broadcast, SysopAsk::Broadcast { text }) => self.sysop_broadcast(&text).await,
            _ => return self.hostile("a sysop request for another window"),
        };
        let news = match done {
            Ok(text) => SysopNews::Done(text),
            Err(why) => SysopNews::Refused(why),
        };
        self.tell(channel, news);
        if page == SysopPage::Waiting {
            for c in self.sysop_channels(SysopPage::Waiting) {
                self.send_waiting(c).await;
            }
        }
    }

    // ----- Who is on -------------------------------------------------------

    async fn disconnect(&mut self, node: u32, reason: &str) -> Result<String, String> {
        let reason = reason.trim();
        if reason.chars().count() > MAX_REASON {
            return Err(format!("A reason is at most {MAX_REASON} characters."));
        }
        if Some(node) == self.node() {
            return Err("That is your own call: use Disconnect in the Terminal menu.".into());
        }
        let Some(callee) = self.board.callee(node) else {
            return Err(format!("Nobody is on node {node} now."));
        };
        // A helper watching the board cannot hang up on a sysop (C5).
        let sysop = |flags: &[String]| flags.iter().any(|f| f == thea_store::templates::SYSOP_FLAG);
        let i_am = self.user().is_some_and(|u| sysop(&u.flags));
        if !i_am && !callee.guest {
            let theirs = self.board.store.user_by_handle(&callee.handle).await;
            if theirs.ok().flatten().is_some_and(|u| sysop(&u.flags)) {
                return Err(format!(
                    "{} is a sysop: only another sysop can disconnect them.",
                    callee.handle
                ));
            }
        }
        let by = self.user().map(|u| u.handle.clone()).unwrap_or_default();
        let reason = if reason.is_empty() {
            "no reason given".to_string()
        } else {
            reason.to_string()
        };
        if !self.board.post(
            node,
            Live::Kicked {
                by: by.clone(),
                reason: reason.clone(),
            },
        ) {
            return Err(format!("Nobody is on node {node} now."));
        }
        info!(%by, node, handle = %callee.handle, %reason, "disconnected a caller");
        self.log(
            Kind::Kicked,
            format!("disconnected {} on node {node}: {reason}", callee.handle),
            None,
        )
        .await;
        Ok(format!("{} on node {node} is disconnected.", callee.handle))
    }

    async fn sysop_message(&mut self, node: u32, text: &str) -> Result<String, String> {
        let text = text.trim();
        if text.is_empty() || text.chars().count() > MAX_TEXT {
            return Err(format!("A message is 1 to {MAX_TEXT} characters."));
        }
        let Some(callee) = self.board.callee(node) else {
            return Err(format!("Nobody is on node {node} now."));
        };
        // Shown as "From the sysop: …", as a broadcast is.
        let notice = Notice::new(NoticeKind::Broadcast, text);
        if !self.board.post(node, Live::Notice(notice)) {
            return Err(format!("Nobody is on node {node} now."));
        }
        self.log(
            Kind::PageUser,
            format!("sent {} on node {node} a message: {text}", callee.handle),
            None,
        )
        .await;
        Ok(format!("Sent to {}.", callee.handle))
    }

    /// Another session's sysop ended this call (from `deliver`).
    pub(super) async fn kicked(&mut self) {
        let Some((by, reason)) = self.kicked.take() else {
            return;
        };
        info!(address = %self.caller.address, %by, "disconnected by a sysop");
        self.log(Kind::Kicked, format!("disconnected by {by}: {reason}"), None)
            .await;
        self.end(&format!("The sysop disconnected you: {reason}"));
    }

    // ----- the activity log ------------------------------------------------

    async fn sysop_log(&mut self, channel: u32, kind: Option<Kind>, handle: &str, days: u32) {
        let store = self.board.store.clone();
        let handle = handle.trim();
        let user = if handle.is_empty() {
            None
        } else {
            match store.user_by_handle(handle).await {
                Ok(Some(u)) => Some(u.id),
                _ => {
                    return self.tell(
                        channel,
                        SysopNews::Refused(format!("No member is called {handle}.")),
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
                    SysopNews::Refused(format!("The log could not be read: {e}")),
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
            SysopNews::Log {
                rows,
                fresh: true,
                more,
            },
        );
    }

    /// The log grew: open Activity log windows get the new rows that match.
    pub async fn activity_grew(&mut self) {
        // What was changed may close a chat room to this caller.
        self.recheck_rooms().await;
        self.moderated().await;
        // An upload decided in thea-conf: a letter may wait for this caller.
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
                SysopNews::Log {
                    rows,
                    fresh: false,
                    more: false,
                },
            );
        }
    }

    /// Tells the caller when the sysop, here or in thea-conf, removed their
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
        // Credits given or taken by the sysop: a balance on screen follows.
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
            Kind::NewUser,
            Kind::Approved,
            Kind::Upload,
            Kind::FileApproved,
            Kind::FileRejected,
            Kind::Report,
            Kind::Setting,
        ]
        .map(Kind::name);
        if rows.iter().any(|r| listed.contains(&r.kind.as_str())) {
            for c in self.sysop_channels(SysopPage::Waiting) {
                self.send_waiting(c).await;
            }
        }
        for r in rows {
            if r.related != Some(me) || r.user == Some(me) {
                continue;
            }
            let said = if r.text.starts_with("removed ") && r.text.contains("picture") {
                "The sysop removed your profile picture."
            } else if r.text.starts_with("cleared what ") {
                "The sysop cleared what you wrote about yourself: where you are, your line and your profile fields."
            } else {
                continue;
            };
            self.message(said);
        }
    }

    /// Tells a caller who may look after members of reports made since
    /// the last look, by anyone, anywhere (the guide test's A16).
    async fn tell_of_reports(&mut self, rows: &[thea_store::activity::Row], me: i64) {
        let (report, expired) = (Kind::Report.name(), Kind::Expired.name());
        let news: Vec<String> = rows
            .iter()
            .filter(|r| r.kind == report || r.kind == expired)
            .filter_map(|r| {
                let who = r.handle.as_deref().unwrap_or("a former member");
                // A member turned away at login has no other way to ask (C19).
                if r.kind == expired {
                    return r.text.contains("refused at login").then(|| {
                        format!(
                            "{who} tried to call, but their account has expired. thea-conf, Members, Last day renews it."
                        )
                    });
                }
                // A "profile hidden" entry is under the member hidden.
                if let Some(rest) = r.text.strip_prefix("reported ")
                    && r.user != Some(me)
                {
                    Some(format!(
                        "{who} reported {rest}. Sysop, then Waiting for approval, shows the reports."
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
                .awaiting_approval()
                .await
                .unwrap_or_default()
                .into_iter()
                .map(|handle| WaitingMember { handle })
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
            SysopNews::Waiting {
                members,
                files,
                reports,
                may,
            },
        );
    }

    // ----- reports ---------------------------------------------------------

    async fn member_named(&self, handle: &str) -> Result<thea_store::User, String> {
        self.board
            .store
            .user_by_handle(handle)
            .await
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("No member is called {handle}."))
    }

    async fn looks_fine(&mut self, what: Reportable) -> Result<String, String> {
        let Reportable::Profile(handle) = what;
        let u = self.member_named(&handle).await?;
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
                u.handle,
                thea_store::moderation::reports_words(n)
            ),
            Some(u.id),
        )
        .await;
        Ok(format!(
            "{}'s profile is shown again; its reports are cleared.",
            u.handle
        ))
    }

    async fn hide(&mut self, what: Reportable) -> Result<String, String> {
        let Reportable::Profile(handle) = what;
        let u = self.member_named(&handle).await?;
        self.board
            .store
            .hide(What::Profile, u.id)
            .await
            .map_err(|e| e.to_string())?;
        self.log(Kind::Report, format!("hid {}'s profile", u.handle), Some(u.id))
            .await;
        Ok(format!("{}'s profile is hidden from members.", u.handle))
    }

    async fn remove_picture_of(&mut self, handle: &str) -> Result<String, String> {
        let u = self.member_named(handle).await?;
        if !self
            .board
            .store
            .remove_picture(u.id)
            .await
            .map_err(|e| e.to_string())?
        {
            return Err(format!("{} has no picture.", u.handle));
        }
        self.log(
            Kind::Picture,
            format!("removed {}'s picture", u.handle),
            Some(u.id),
        )
        .await;
        Ok(format!("{}'s picture is gone.", u.handle))
    }

    async fn clear_words_of(&mut self, handle: &str) -> Result<String, String> {
        let u = self.member_named(handle).await?;
        self.board
            .store
            .clear_profile(u.id)
            .await
            .map_err(|e| e.to_string())?;
        self.log(
            Kind::Report,
            format!("cleared what {} wrote about themselves", u.handle),
            Some(u.id),
        )
        .await;
        Ok(format!("What {} wrote about themselves is cleared.", u.handle))
    }

    async fn approve_member(&mut self, handle: &str) -> Result<String, String> {
        let store = self.board.store.clone();
        let u = store
            .user_by_handle(handle)
            .await
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("No member is called {handle}."))?;
        let Some(a) = crate::join::approve(&store, &u).await? else {
            return Ok(format!("{} was already approved.", u.handle));
        };
        let by = self.user().map(|u| u.handle.clone()).unwrap_or_default();
        activity::log(
            &store,
            Entry::new(
                Kind::Approved,
                Some(u.id),
                format!("{} approved by {by}, now on {}", u.handle, a.template),
            ),
            // No node: the sysop's node is not the member's.
        )
        .await;
        Ok(format!("Approved {}: they are now on {}.", u.handle, a.template))
    }

    async fn turn_away(&mut self, handle: &str) -> Result<String, String> {
        let store = self.board.store.clone();
        let u = store
            .user_by_handle(handle)
            .await
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("No member is called {handle}."))?;
        if u.approved {
            return Err(format!(
                "{} is approved already: removing a member is done in thea-conf.",
                u.handle
            ));
        }
        let r = crate::removal::remove(&store, &self.board.config, u.id, crate::removal::How::Remove).await?;
        let by = self.user().map(|u| u.handle.clone()).unwrap_or_default();
        self.log(
            Kind::NewUser,
            format!("turned away {}, who was waiting ({by})", r.handle),
            None,
        )
        .await;
        Ok(format!(
            "Turned {} away: the account is gone, and the handle held for a while.",
            r.handle
        ))
    }

    // ----- broadcasts ------------------------------------------------------

    async fn sysop_broadcast(&mut self, text: &str) -> Result<String, String> {
        let text = text.trim();
        if text.is_empty() || text.chars().count() > MAX_TEXT {
            return Err(format!("A broadcast is 1 to {MAX_TEXT} characters."));
        }
        self.board
            .store
            .broadcast(text, None)
            .await
            .map_err(|e| e.to_string())?;
        self.log(Kind::PageUser, format!("broadcast: {text}"), None).await;
        Ok(format!(
            "Sent to everyone on ({} now); it shows within a second.",
            self.board.online_count()
        ))
    }
}

fn log_row(r: thea_store::activity::Row) -> LogRow {
    let who = match (&r.handle, r.node) {
        (Some(h), Some(n)) => format!("{h} (node {n})"),
        (Some(h), None) => h.clone(),
        (None, Some(n)) => format!("node {n}"),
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
    let fields = store.profile_fields().await.unwrap_or_default();
    let mut out = Vec::new();
    for r in all {
        let What::Profile = r.what;
        let (location, about) = store.profile(r.target).await.unwrap_or_default();
        let values = store.user_fields(r.target).await.unwrap_or_default();
        let mut words = Vec::new();
        if !location.is_empty() {
            words.push(format!("Where: {location}"));
        }
        if !about.is_empty() {
            words.push(format!("About: {about}"));
        }
        for f in &fields {
            if let Some((_, v)) = values.iter().find(|(k, _)| *k == f.key) {
                words.push(format!("{}: {v}", f.label));
            }
        }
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
            words: words.join("\n"),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_terminal_knows_every_kind() {
        let board: Vec<&str> = crate::activity::Kind::ALL.iter().map(|k| k.name()).collect();
        assert_eq!(board, thea_proto::sysop::LOG_KINDS);
    }
}
