//! The member's bookmarks (D-118, protocol 1.4): kept in the store under
//! their account, sent whole after sign-in and after every change, and
//! opened where they were. Members only: guests share one account.

use super::Session;
use super::search::GONE;
use crate::{documents, facts, forums};
use thea_proto::bookmarks::{Bookmark, BookmarkAsk, Category, Place};
use thea_proto::live::NoticeKind;
use thea_proto::msg::{CONTROL, SCREEN, SlotKind, ToTerminal};
use thea_store::StoreError;
use thea_store::files::FileStatus;
use tracing::warn;

/// Said to a guest, or to a terminal too old for the sidebar.
const NO_BOOKMARKS: &str = "Bookmarks are for members, with a terminal from TheaBBS 0.12 or later.";

impl Session {
    /// Whether this call keeps bookmarks: a member, on a 1.4 terminal.
    fn bookmarking(&self) -> Option<i64> {
        let (id, _) = self.member()?;
        (self.visitor.minor >= 4).then_some(id)
    }

    /// Sends the member's bookmarks, whole, Unsorted first.
    pub(super) async fn send_bookmarks(&mut self) {
        let Some(user) = self.bookmarking() else { return };
        let marks = match self.board.store.bookmarks(Some(user)).await {
            Ok(m) => m,
            Err(e) => return warn!("bookmarks: {e}"),
        };
        let of = |c: Option<i64>| {
            marks
                .marks
                .iter()
                .filter(|m| m.category == c)
                .filter_map(|m| {
                    Some(Bookmark {
                        id: m.id,
                        place: Place::from_parts(&m.kind, &m.target)?,
                        label: m.label.clone(),
                    })
                })
                .collect::<Vec<_>>()
        };
        let mut all = vec![Category {
            id: None,
            name: "Unsorted".into(),
            bookmarks: of(None),
        }];
        all.extend(marks.categories.iter().map(|c| Category {
            id: Some(c.id),
            name: c.name.clone(),
            bookmarks: of(Some(c.id)),
        }));
        self.out.push((CONTROL, ToTerminal::Bookmarks(all)));
    }

    /// A screen's `Bookmarks` step, or Go → Bookmarks from an older menu.
    pub(super) fn show_bookmarks(&mut self) {
        if self.bookmarking().is_some() {
            self.out.push((CONTROL, ToTerminal::ShowBookmarks));
        } else {
            self.message(NO_BOOKMARKS);
        }
    }

    pub(super) async fn bookmark_ask(&mut self, channel: u32, ask: BookmarkAsk) {
        let Some(user) = self.bookmarking() else {
            return self.message(NO_BOOKMARKS);
        };
        if channel != CONTROL && !matches!(ask, BookmarkAsk::Here) {
            return self.hostile(&format!("a bookmark request on channel {channel}"));
        }
        let store = self.board.store.clone();
        let me = Some(user);
        let done: Result<(), StoreError> = match ask {
            BookmarkAsk::Here => return self.bookmark_here(channel).await,
            BookmarkAsk::Add { place, category } => return self.bookmark(place, category).await,
            BookmarkAsk::Open(id) => return self.open_bookmark(user, id).await,
            BookmarkAsk::Rename { id, label } => store.rename_bookmark(me, id, &label).await,
            BookmarkAsk::Remove(id) => store.remove_bookmark(me, id).await,
            BookmarkAsk::Move { id, category, index } => {
                store.move_bookmark(me, id, category, index as usize).await
            }
            BookmarkAsk::NewCategory(name) => store.add_category(me, &name).await.map(|_| ()),
            BookmarkAsk::RenameCategory { id, name } => store.rename_category(me, id, &name).await,
            BookmarkAsk::RemoveCategory(id) => store.remove_category(me, id).await,
            BookmarkAsk::MoveCategory { id, index } => store.move_category(me, id, index as usize).await,
        };
        self.after_bookmarks(done).await;
    }

    /// Says what went wrong, if anything, and sends the list as it is now
    /// (also after a refusal, so the sidebar shows the truth).
    async fn after_bookmarks(&mut self, done: Result<(), StoreError>) {
        match done {
            Ok(()) => {}
            Err(StoreError::Refused(why)) => self.message(&why),
            Err(e) => {
                warn!("bookmarks: {e}");
                self.message("The bookmarks could not be changed just now.");
            }
        }
        self.send_bookmarks().await;
    }

    /// Bookmarks what the window on `channel` shows.
    async fn bookmark_here(&mut self, channel: u32) {
        let place = if channel == SCREEN {
            match &self.shown {
                Some(s) => Place::Screen(s.name.clone()),
                None => return,
            }
        } else {
            let Some(slot) = self.slots.get(&channel) else {
                return;
            };
            match (slot.kind, &slot.document) {
                (SlotKind::Document, Some(name)) => Place::Document(name.clone()),
                (SlotKind::Chat, _) => {
                    let room = slot.room;
                    match self.board.store.rooms().await {
                        Ok(rooms) => match rooms.into_iter().find(|r| r.id == room) {
                            Some(r) => Place::Chat(r.name),
                            None => return self.message(GONE),
                        },
                        Err(e) => return warn!("rooms: {e}"),
                    }
                }
                _ => return self.hostile(&format!("a bookmark of window {channel}, which has no place")),
            }
        };
        self.bookmark(place, None).await;
    }

    /// Adds `place`, named by the board, if the member may see it.
    async fn bookmark(&mut self, place: Place, category: Option<i64>) {
        let Some(user) = self.bookmarking() else { return };
        let label = match self.name_place(&place).await {
            Ok(l) => l,
            Err(why) => return self.message(why),
        };
        let done = self
            .board
            .store
            .add_bookmark(Some(user), category, place.kind(), &place.target(), &label)
            .await;
        if done.is_ok() {
            self.notify(NoticeKind::Board, format!("Bookmarked: {label}."));
        }
        self.after_bookmarks(done.map(|_| ())).await;
    }

    /// What a place is called, if it is there and the member may see it.
    async fn name_place(&self, place: &Place) -> Result<String, &'static str> {
        let user = self.user().cloned().ok_or(GONE)?;
        let store = &self.board.store;
        let short = |s: &str| -> String {
            let s = s.trim();
            let max = thea_store::bookmarks::MAX_LABEL;
            if s.chars().count() > max {
                let mut t: String = s.chars().take(max - 1).collect();
                t.push('…');
                t
            } else {
                s.to_string()
            }
        };
        let read = |forum: i64| async move {
            let table = self.table().await;
            let who = forums::Who {
                connection: self.connection(),
                user: user.id,
                username: &user.username,
                guest: self.guest,
                table: &table,
                edit_minutes: self.board.config.forums.edit_minutes,
            };
            forums::may(store, &who, forum).await.read
        };
        Ok(match place {
            Place::Screen(name) => {
                // Only the screen on display: its name is the board's own.
                let s = self.shown.as_ref().filter(|s| &s.name == name).ok_or(GONE)?;
                let title = s.res.screen.title.trim();
                short(if title.is_empty() { name } else { title })
            }
            Place::Forum(id) => {
                let f = store.forum(*id).await.ok().flatten().ok_or(GONE)?;
                if !read(f.id).await {
                    return Err(GONE);
                }
                short(&f.title)
            }
            Place::Topic(id) => {
                let t = store.topic(*id, user.id).await.ok().flatten().ok_or(GONE)?;
                if !read(t.forum_id).await {
                    return Err(GONE);
                }
                short(&t.title)
            }
            Place::Message(id) => {
                let m = store.message(*id).await.ok().flatten().ok_or(GONE)?;
                let t = store
                    .topic(m.topic_id, user.id)
                    .await
                    .ok()
                    .flatten()
                    .ok_or(GONE)?;
                if m.deleted || !read(t.forum_id).await {
                    return Err(GONE);
                }
                match &m.author {
                    Some(a) => short(&format!("{} ({a})", t.title)),
                    None => short(&t.title),
                }
            }
            Place::Library(id) => {
                let l = store.library(*id).await.ok().flatten().ok_or(GONE)?;
                if !self.may_files(&l).await.view {
                    return Err(GONE);
                }
                short(&l.title)
            }
            Place::File(id) => {
                let f = store.file(*id).await.ok().flatten().ok_or(GONE)?;
                let l = store.library(f.library_id).await.ok().flatten().ok_or(GONE)?;
                let may = self.may_files(&l).await;
                let shown = f.uploaded_by == Some(user.id)
                    || if f.status == FileStatus::Pending {
                        may.view_new
                    } else {
                        may.view
                    };
                if !shown {
                    return Err(GONE);
                }
                short(if f.title.trim().is_empty() {
                    &f.name
                } else {
                    &f.title
                })
            }
            Place::Document(name) => {
                // Only a document open in a window: its name is the board's own.
                let s = self
                    .slots
                    .values()
                    .find(|s| s.document.as_deref() == Some(name.as_str()))
                    .ok_or(GONE)?;
                short(if s.title.trim().is_empty() { name } else { &s.title })
            }
            Place::Chat(name) => {
                let room = store.room_by_name(name).await.ok().flatten().ok_or(GONE)?;
                if let Some(expr) = &room.access
                    && !facts::condition(&self.table().await, expr)
                {
                    return Err(GONE);
                }
                short(&room.title)
            }
        })
    }

    /// Opens a bookmark where it was; the checks are the windows' own.
    async fn open_bookmark(&mut self, user: i64, id: i64) {
        let marks = match self.board.store.bookmarks(Some(user)).await {
            Ok(m) => m,
            Err(e) => return warn!("bookmarks: {e}"),
        };
        let Some(place) = marks
            .marks
            .iter()
            .find(|m| m.id == id)
            .and_then(|m| Place::from_parts(&m.kind, &m.target))
        else {
            // Removed on another computer: the sidebar is behind.
            return self.send_bookmarks().await;
        };
        let done = match place {
            Place::Screen(name) => {
                self.goto(&name).await;
                Ok(())
            }
            Place::Forum(id) => match self.board.store.forum(id).await.ok().flatten() {
                Some(f) => {
                    self.open_forums(&f.name, "").await;
                    Ok(())
                }
                None => Err(GONE),
            },
            Place::Topic(id) => self.open_topic(id, None).await,
            Place::Message(id) => self.open_found_message(id).await,
            Place::Library(id) => self.open_library(id).await,
            Place::File(id) => self.open_found_file(id).await,
            Place::Document(name) => {
                if documents::valid_name(&name) {
                    let table = self.table().await;
                    self.open_document(&name, "", &table).await;
                    Ok(())
                } else {
                    Err(GONE)
                }
            }
            Place::Chat(name) => {
                self.open_chat(&name).await;
                Ok(())
            }
        };
        if let Err(why) = done {
            self.message(why);
        }
    }
}
