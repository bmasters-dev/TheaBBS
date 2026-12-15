//! The Search window's side on the board (plan-m5.md 5.6, content.md §7,
//! D-58): files, forum messages, documents and members, each filtered by
//! what the caller may see, and opening a result in its own window.

use super::Session;
use crate::{documents, facts, files, forums};
use thea_proto::files::FileAsk;
use thea_proto::forum::{ForumAsk, ForumNews};
use thea_proto::msg::CONTROL;
use thea_proto::msg::{SlotKind, ToTerminal};
use thea_proto::search::{
    DocumentHit, FileHit, Found, MAX_HITS, MAX_WORDS, MemberHit, MessageHit, Results, SearchAsk, SearchNews,
};
use thea_store::files::FileStatus;
use thea_store::search::terms;
use tracing::warn;

const GONE: &str = "That is no longer on the board, or not open to you.";

/// `text` with its line breaks and runs of spaces made single spaces.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A few words of `text` around the first of `terms` in it (or its start).
pub(crate) fn snippet(text: &str, terms: &[String]) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let at = words
        .iter()
        .position(|w| {
            let w = w.to_lowercase();
            terms.iter().any(|t| w.contains(t.as_str()))
        })
        .unwrap_or(0);
    let from = at.saturating_sub(6);
    let to = (at + 12).min(words.len());
    let mut s = words.get(from..to).unwrap_or_default().join(" ");
    if from > 0 {
        s.insert(0, '…');
    }
    if to < words.len() {
        s.push('…');
    }
    s
}

impl Session {
    pub(super) fn open_search(&mut self) {
        self.open_slot(SlotKind::Search, "Search");
    }

    pub(super) async fn search_ask(&mut self, channel: u32, ask: SearchAsk) {
        match ask {
            SearchAsk::Find { words } => {
                let news = if words.len() > MAX_WORDS {
                    SearchNews::Refused("That is too long to search for.".into())
                } else {
                    let found = self.find(&words).await;
                    if let Some(slot) = self.slots.get_mut(&channel) {
                        slot.searched = Some(words);
                    }
                    SearchNews::Results(Box::new(found))
                };
                self.out.push((channel, ToTerminal::Search(news)));
            }
            SearchAsk::Open(found) => {
                let done = match found {
                    Found::File(id) => self.open_found_file(id).await,
                    Found::Message(id) => self.open_found_message(id).await,
                    Found::Document(name) => self.open_found_document(&name).await,
                    Found::Member(handle) => self.write_to_found(&handle).await,
                };
                if let Err(why) = done {
                    self.out
                        .push((channel, ToTerminal::Search(SearchNews::Refused(why.into()))));
                }
            }
        }
    }

    /// Runs each open Search window's last search again: a profile was
    /// hidden or shown, or its words cleared (the guide test's C28).
    pub(super) async fn search_again(&mut self) {
        let open: Vec<(u32, String)> = self
            .slots
            .iter()
            .filter_map(|(c, s)| Some((*c, s.searched.clone()?)))
            .collect();
        for (channel, words) in open {
            let found = self.find(&words).await;
            self.out
                .push((channel, ToTerminal::Search(SearchNews::Results(Box::new(found)))));
        }
    }

    async fn find(&mut self, words: &str) -> Results {
        let mut r = Results {
            words: words.to_string(),
            ..Results::default()
        };
        let Some(user) = self.user().cloned() else {
            return r;
        };
        let terms = terms(words);
        if terms.is_empty() {
            return r;
        }
        let store = self.board.store.clone();
        let table = self.table().await;
        let want = MAX_HITS + 1;

        // Files: approved ones where the caller may look, waiting ones where
        // they may see those, and their own.
        let who = files::Who {
            user: user.id,
            guest: self.guest,
            table: &table,
        };
        let (mut approved, mut pending) = (Vec::new(), Vec::new());
        for library in store.libraries(None).await.unwrap_or_default() {
            let may = files::may(&store, &who, &library).await;
            if may.view {
                approved.push(library.id);
            }
            if may.view_new {
                pending.push(library.id);
            }
        }
        // Own waiting uploads count only where the library can be seen.
        let mut seen = approved.clone();
        seen.extend(&pending);
        match store.search_files(words, &seen, &pending, user.id, want).await {
            Ok(found) => {
                r.more[0] = found.len() > MAX_HITS;
                r.files = found
                    .into_iter()
                    .take(MAX_HITS)
                    .map(|f| FileHit {
                        id: f.file.id,
                        about: if f.file.title.is_empty() {
                            one_line(&f.snippet)
                        } else {
                            f.file.title.clone()
                        },
                        name: f.file.name,
                        library: f.library,
                        size: u64::try_from(f.file.size).unwrap_or(0),
                        uploaded: f.file.uploaded_at,
                    })
                    .collect();
            }
            Err(e) => warn!("search files: {e}"),
        }

        // Forum messages, in the conferences the caller may read.
        let fwho = forums::Who {
            node: self.node(),
            user: user.id,
            handle: &user.handle,
            guest: self.guest,
            table: &table,
            edit_minutes: self.board.config.forums.edit_minutes,
        };
        let conferences: Vec<i64> = forums::readable(&store, &fwho)
            .await
            .into_iter()
            .map(|c| c.id)
            .collect();
        match store.search_messages(words, &conferences, want).await {
            Ok(found) => {
                r.more[1] = found.len() > MAX_HITS;
                r.messages = found
                    .into_iter()
                    .take(MAX_HITS)
                    .map(|m| MessageHit {
                        id: m.id,
                        topic: m.topic,
                        conference: m.conference,
                        author: m.author,
                        at: m.at,
                        snippet: one_line(&m.snippet),
                    })
                    .collect();
            }
            Err(e) => warn!("search messages: {e}"),
        }

        // Documents: read afresh, so a sysop's edit shows at once.
        let cfg = &self.board.config;
        let dir = cfg.path(&cfg.paths.documents);
        for name in documents::all(&dir).await {
            if cfg.search.hides(&name) {
                continue;
            }
            let Ok(mut doc) = documents::load(&dir, &name, 0).await else {
                continue;
            };
            doc.fill(&table, &mut Vec::new());
            let title = documents::title(&doc, "", &name);
            let text = thea_rtext::plain(&doc);
            let hay = format!("{title}\n{text}").to_lowercase();
            if terms.iter().all(|t| hay.contains(t.as_str())) {
                if r.documents.len() == MAX_HITS {
                    r.more[2] = true;
                    break;
                }
                r.documents.push(DocumentHit {
                    snippet: snippet(&text, &terms),
                    name,
                    title,
                });
            }
        }

        // Members: not for guests, who see the file lists only.
        if !self.guest {
            let fields = self.visible_fields().await;
            let sees_hidden = facts::condition(&self.table().await, super::profile::SEES_ALL_FIELDS);
            let store = &self.board.store;
            match store.search_members_with(words, want, &fields, sees_hidden).await {
                Ok(found) => {
                    r.more[3] = found.len() > MAX_HITS;
                    let found: Vec<_> = found.into_iter().take(MAX_HITS).collect();
                    let shown: Vec<i64> = found
                        .iter()
                        .filter(|m| sees_hidden || !m.hidden)
                        .map(|m| m.id)
                        .collect();
                    let pictures = store.small_pictures(&shown).await.unwrap_or_default();
                    r.members = found
                        .into_iter()
                        .map(|m| MemberHit {
                            picture: pictures.iter().find(|(u, _)| *u == m.id).map(|(_, p)| p.clone()),
                            hidden: m.hidden,
                            handle: m.handle,
                            location: m.location,
                            about: m.about,
                            since: m.since,
                            last_call: m.last_call,
                            calls: m.calls,
                            fields: m.fields,
                        })
                        .collect();
                }
                Err(e) => warn!("search members: {e}"),
            }
        }
        r
    }

    /// The file's library in a Files window (one already open on its
    /// conference, or a new one), with the file's details.
    pub(super) async fn open_found_file(&mut self, id: i64) -> Result<(), &'static str> {
        let user = self.user().cloned().ok_or(GONE)?;
        let store = self.board.store.clone();
        let f = store.file(id).await.ok().flatten().ok_or(GONE)?;
        let library = store.library(f.library_id).await.ok().flatten().ok_or(GONE)?;
        let table = self.table().await;
        let who = files::Who {
            user: user.id,
            guest: self.guest,
            table: &table,
        };
        let may = files::may(&store, &who, &library).await;
        let shown = f.uploaded_by == Some(user.id)
            || if f.status == FileStatus::Pending {
                may.view_new
            } else {
                may.view
            };
        if !shown {
            return Err(GONE);
        }
        let conference = store
            .conference(library.conference_id)
            .await
            .ok()
            .flatten()
            .ok_or(GONE)?;
        let channel = match self.slot_on(SlotKind::Libraries, conference.id) {
            Some(channel) => {
                self.out.push((CONTROL, ToTerminal::FocusSlot { channel }));
                channel
            }
            None => {
                let channel = self
                    .open_slot(SlotKind::Libraries, &format!("{} files", conference.title))
                    .ok_or("Too many windows are open.")?;
                if let Some(slot) = self.slots.get_mut(&channel) {
                    slot.conference = conference.id;
                }
                self.files_answer(channel, FileAsk::Libraries).await;
                channel
            }
        };
        self.files_answer(channel, FileAsk::Library { library: library.id })
            .await;
        self.files_answer(channel, FileAsk::Details { file: id }).await;
        Ok(())
    }

    /// The message's topic in a Forums window, at the message.
    async fn open_found_message(&mut self, id: i64) -> Result<(), &'static str> {
        let user = self.user().cloned().ok_or(GONE)?;
        let store = self.board.store.clone();
        let m = store.message(id).await.ok().flatten().ok_or(GONE)?;
        if m.deleted {
            return Err(GONE);
        }
        let topic = store
            .topic(m.topic_id, user.id)
            .await
            .ok()
            .flatten()
            .ok_or(GONE)?;
        let conference = store
            .conference(topic.conference_id)
            .await
            .ok()
            .flatten()
            .ok_or(GONE)?;
        let table = self.table().await;
        let who = forums::Who {
            node: self.node(),
            user: user.id,
            handle: &user.handle,
            guest: self.guest,
            table: &table,
            edit_minutes: self.board.config.forums.edit_minutes,
        };
        if !forums::may(&store, &who, conference.id).await.read {
            return Err(GONE);
        }
        let mut news = forums::opening(&store, &who, conference.id).await;
        let mut out = forums::Outcome::default();
        news.extend(forums::answer(&store, &who, ForumAsk::Topic { topic: topic.id }, &mut out).await);
        for n in &mut news {
            if let ForumNews::Topic { at, .. } = n {
                *at = Some(id);
            }
        }
        let channel = match self.slot_on(SlotKind::Forums, conference.id) {
            Some(channel) => {
                self.out.push((CONTROL, ToTerminal::FocusSlot { channel }));
                channel
            }
            None => {
                let channel = self
                    .open_slot(SlotKind::Forums, &conference.title)
                    .ok_or("Too many windows are open.")?;
                if let Some(slot) = self.slots.get_mut(&channel) {
                    slot.conference = conference.id;
                }
                channel
            }
        };
        self.send_forum(channel, news).await;
        Ok(())
    }

    /// A member found: a new letter to them, for members only.
    async fn write_to_found(&mut self, handle: &str) -> Result<(), &'static str> {
        if self.member().is_none() {
            return Err("Only members can write letters.");
        }
        match self.board.store.user_by_handle(handle).await {
            Ok(Some(u)) => {
                self.write_mail(u.handle).await;
                Ok(())
            }
            _ => Err("That member is not on the board any more."),
        }
    }

    async fn open_found_document(&mut self, name: &str) -> Result<(), &'static str> {
        if self.board.config.search.hides(name) || !documents::valid_name(name) {
            return Err(GONE);
        }
        let table = self.table().await;
        self.open_document(name, "", &table).await;
        Ok(())
    }

    /// A window of `kind` already open on `conference`.
    fn slot_on(&self, kind: SlotKind, conference: i64) -> Option<u32> {
        self.slots
            .iter()
            .find(|(_, s)| s.kind == kind && s.conference == conference)
            .map(|(c, _)| *c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snippets_show_words_round_the_first_match() {
        let t = |s: &str| vec![s.to_string()];
        let text = "one two three four five six seven eight nine ten eleven twelve thirteen \
                    fourteen fifteen sixteen seventeen eighteen nineteen twenty";
        // Six words before the match, up to twelve from it.
        assert_eq!(
            snippet(text, &t("ten")),
            "…four five six seven eight nine ten eleven twelve thirteen fourteen fifteen \
             sixteen seventeen eighteen nineteen twenty"
        );
        assert_eq!(
            snippet(text, &t("two")),
            "one two three four five six seven eight nine ten eleven twelve thirteen…"
        );
        assert_eq!(snippet("Short and SWEET.", &t("sweet")), "Short and SWEET.");
        // No match: the start.
        assert!(snippet(text, &t("zebra")).starts_with("one two"));
    }
}
