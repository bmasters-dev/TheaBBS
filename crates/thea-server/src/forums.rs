//! The forums (content.md §3, plan-m4 4.4): what a Forums window asks and
//! the answers, with the conference permissions of accounts.md §4.1 and the
//! `admin.forums` power for moderators. No session state here: the caller's
//! facts table and account are passed in.

use crate::activity::{Entry, Kind};
use crate::facts::Table;
use crate::facts::condition;
use thea_proto::forum::{ConferenceInfo, ForumAsk, ForumNews, MessageInfo, Rights, TopicChange, TopicInfo};
use thea_store::forums::{Conference, MessageRow, TopicRow};
use thea_store::permissions::{Scope, default_expression};
use thea_store::{Store, StoreError};
use tracing::{info, warn};

/// Who is asking.
#[derive(Debug)]
pub struct Who<'a> {
    pub user: i64,
    /// Their node, for the activity log.
    pub node: Option<u32>,
    pub handle: &'a str,
    pub guest: bool,
    /// Their facts, for permission expressions.
    pub table: &'a Table,
    pub edit_minutes: u32,
}

/// An activity-log entry for a post (never its words).
async fn log(store: &Store, who: &Who<'_>, kind: Kind, text: String, topic: i64) {
    let user = (!who.guest).then_some(who.user);
    crate::activity::log(store, Entry::new(kind, user, text).node(who.node).about(topic)).await;
}

/// What the caller may do in a conference.
#[derive(Debug, Clone, Copy, Default)]
pub struct May {
    pub read: bool,
    pub write: bool,
    pub add_topic: bool,
    pub delete_own: bool,
    pub delete_any: bool,
    pub moderate: bool,
}

impl May {
    fn rights(self) -> Rights {
        Rights {
            write: self.write,
            add_topic: self.add_topic,
            moderate: self.moderate,
        }
    }
}

/// Whether the caller meets a permission the sysop set; `None` if no scope
/// sets it.
async fn set(store: &Store, who: &Who<'_>, conference: i64, p: &str) -> Option<bool> {
    match store.permission_set(Scope::Conference(conference), p).await {
        Ok(e) => e.map(|e| condition(who.table, &e)),
        Err(e) => {
            warn!("permission {p}: {e}");
            Some(false)
        }
    }
}

/// What the caller may do in a conference (accounts.md §4.1, D-44). A
/// permission set by the sysop gives the ones it implies (`add_topic`
/// gives `write` and `read`); an unset `write` follows `read`, and an unset
/// `add_topic` follows `write`, so closing `read` closes the conference.
pub async fn may(store: &Store, who: &Who<'_>, conference: i64) -> May {
    let moderate = !who.guest && condition(who.table, "user.may.admin.forums");
    let read = set(store, who, conference, "read").await;
    let write = set(store, who, conference, "write").await;
    let add = set(store, who, conference, "add_topic").await;
    let read = moderate || read.unwrap_or(true) || write == Some(true) || add == Some(true);
    if !read {
        return May::default();
    }
    let write = moderate || write.unwrap_or(read) || add == Some(true);
    let add = moderate || add.unwrap_or(write);
    let delete_own = moderate || set(store, who, conference, "delete_own").await.unwrap_or(write);
    let delete_any = moderate
        || set(store, who, conference, "delete_any")
            .await
            .unwrap_or(default_expression("delete_any") == "true");
    // Guests read only.
    let member = !who.guest;
    May {
        read,
        write: member && write,
        add_topic: member && add,
        delete_own: member && delete_own,
        delete_any: member && delete_any,
        moderate,
    }
}

/// The conferences the caller may read, in order.
pub async fn readable(store: &Store, who: &Who<'_>) -> Vec<Conference> {
    let mut out = Vec::new();
    for c in store.conferences().await.unwrap_or_default() {
        if may(store, who, c.id).await.read {
            out.push(c);
        }
    }
    out
}

/// Unread messages in every conference the caller may read
/// (`user.new.messages`).
pub async fn unread(store: &Store, who: &Who<'_>) -> i64 {
    let ids: Vec<i64> = readable(store, who).await.iter().map(|c| c.id).collect();
    store.unread(who.user, &ids).await.unwrap_or(0)
}

fn topic_info(t: &TopicRow) -> TopicInfo {
    TopicInfo {
        id: t.id,
        conference: t.conference_id,
        title: t.title.clone(),
        started_by: t
            .created_by
            .clone()
            .unwrap_or_else(|| crate::removal::FORMER_MEMBER.into()),
        started_at: t.created_at,
        last_post_at: t.last_post_at,
        last_by: t.last_by.clone().unwrap_or_default(),
        messages: t.messages.clamp(0, u32::MAX.into()) as u32,
        unread: t.unread.clamp(0, u32::MAX.into()) as u32,
        sticky: t.sticky,
        locked: t.locked,
    }
}

async fn conference_info(store: &Store, who: &Who<'_>, c: &Conference) -> ConferenceInfo {
    let topics = store.topics(c.id, who.user).await.unwrap_or_default();
    ConferenceInfo {
        id: c.id,
        name: c.name.clone(),
        title: c.title.clone(),
        description: c.description.clone(),
        topics: topics.len() as u32,
        unread: topics
            .iter()
            .map(|t| t.unread)
            .sum::<i64>()
            .clamp(0, u32::MAX.into()) as u32,
    }
}

fn refused(why: &str) -> Vec<ForumNews> {
    vec![ForumNews::Refused(why.into())]
}

const NOT_OPEN: &str = "That conference is not open to you.";
const GONE: &str = "That topic is no longer there.";

/// A body as posted: a good rich-text document with something in it.
fn check_body(body: &[u8]) -> Result<thea_rtext::Doc, &'static str> {
    let doc = thea_rtext::Doc::from_cbor(body).map_err(|_| "That message could not be read.")?;
    let has_picture = !doc.pictures().is_empty();
    if thea_rtext::plain(&doc).trim().is_empty() && !has_picture {
        return Err("The message is empty.");
    }
    Ok(doc)
}

/// A handle a public message is addressed to.
async fn addressee(store: &Store, to: Option<&str>) -> Result<Option<i64>, String> {
    let Some(h) = to.map(str::trim).filter(|h| !h.is_empty()) else {
        return Ok(None);
    };
    match store.user_by_handle(h).await {
        Ok(Some(u)) => Ok(Some(u.id)),
        Ok(None) => Err(format!("There is no member called {h}.")),
        Err(e) => Err(format!("{e}")),
    }
}

/// The conferences list and one conference's topics.
pub async fn opening(store: &Store, who: &Who<'_>, conference: i64) -> Vec<ForumNews> {
    let mut out = vec![conferences(store, who).await];
    out.extend(topics(store, who, conference).await);
    out
}

async fn conferences(store: &Store, who: &Who<'_>) -> ForumNews {
    let mut list = Vec::new();
    for c in readable(store, who).await {
        list.push(conference_info(store, who, &c).await);
    }
    ForumNews::Conferences(list)
}

async fn topics(store: &Store, who: &Who<'_>, conference: i64) -> Vec<ForumNews> {
    let Ok(Some(c)) = store.conference(conference).await else {
        return refused("That conference is no longer there.");
    };
    let may = may(store, who, c.id).await;
    if !may.read {
        return refused(NOT_OPEN);
    }
    let list = store.topics(c.id, who.user).await.unwrap_or_default();
    vec![ForumNews::Topics {
        conference: conference_info(store, who, &c).await,
        topics: list.iter().map(topic_info).collect(),
        rights: may.rights(),
    }]
}

/// A topic the caller may read, with what they may do in its conference.
async fn open_topic(store: &Store, who: &Who<'_>, topic: i64) -> Result<(TopicRow, May), Vec<ForumNews>> {
    let Ok(Some(t)) = store.topic(topic, who.user).await else {
        return Err(refused(GONE));
    };
    let may = may(store, who, t.conference_id).await;
    if !may.read {
        return Err(refused(NOT_OPEN));
    }
    Ok((t, may))
}

fn message_info(
    m: &MessageRow,
    who: &Who<'_>,
    may: May,
    last_read: i64,
    locked: bool,
    now: i64,
) -> MessageInfo {
    let own = m.author_id == Some(who.user) && !who.guest;
    let in_time = now - m.created_at < i64::from(who.edit_minutes) * 60;
    MessageInfo {
        id: m.id,
        parent: m.parent_id,
        author: m
            .author
            .clone()
            .unwrap_or_else(|| crate::removal::FORMER_MEMBER.into()),
        to: m.to.clone(),
        body: m.body.clone(),
        created_at: m.created_at,
        edited_at: m.edited_at,
        deleted: m.deleted,
        new: m.id > last_read && !own,
        editable: !m.deleted && (may.moderate || (own && in_time && !locked && may.write)),
        deletable: !m.deleted && (may.moderate || may.delete_any || (own && may.delete_own)),
    }
}

/// A topic's messages; it is then marked read.
async fn show_topic(store: &Store, who: &Who<'_>, topic: i64) -> Vec<ForumNews> {
    let (t, may) = match open_topic(store, who, topic).await {
        Ok(x) => x,
        Err(news) => return news,
    };
    let rows = store.messages(t.id).await.unwrap_or_default();
    let last_read = store.last_read(who.user, t.id).await.unwrap_or(0);
    if let Some(last) = rows.last()
        && !who.guest
        && let Err(e) = store.mark_read(who.user, t.id, last.id).await
    {
        warn!("marking a topic read: {e}");
    }
    let now = thea_store::now();
    let messages = rows
        .iter()
        .map(|m| message_info(m, who, may, last_read, t.locked, now))
        .collect();
    let mut rights = may.rights();
    rights.write &= !t.locked || may.moderate;
    // The topic as it is now: read.
    let mut info = topic_info(&t);
    info.unread = 0;
    vec![ForumNews::Topic {
        topic: info,
        messages,
        rights,
        pictures: Vec::new(),
        at: None,
    }]
}

/// After a change: say so, then the topic and its conference afresh.
async fn after(
    store: &Store,
    who: &Who<'_>,
    conference: i64,
    topic: Option<i64>,
    message: Option<i64>,
) -> Vec<ForumNews> {
    let mut out = vec![ForumNews::Posted { topic, message }];
    if let Some(t) = topic {
        out.extend(show_topic(store, who, t).await);
    }
    out.extend(topics(store, who, conference).await);
    out
}

fn failed(e: &StoreError) -> Vec<ForumNews> {
    match e {
        StoreError::Refused(why) => refused(why),
        other => {
            warn!("forums: {other}");
            refused("That could not be done just now.")
        }
    }
}

/// A notice for a member a new message was addressed to: (user, text).
pub type Addressed = Option<(i64, String)>;

/// What a forum request did besides its answer.
#[derive(Debug, Default)]
pub struct Outcome {
    /// A member to tell of a message addressed to them.
    pub note: Addressed,
    /// A message was posted: its conference and topic (for add-ons'
    /// events, M7 step 7.4).
    pub posted: Option<(i64, String)>,
}

/// Who a new message was addressed to, and what to tell them.
async fn addressed(store: &Store, who: &Who<'_>, to: Option<i64>, conference: i64, title: &str) -> Addressed {
    let to = to.filter(|t| *t != who.user)?;
    let place = match store.conference(conference).await {
        Ok(Some(c)) => c.title,
        _ => "the forums".to_string(),
    };
    Some((
        to,
        format!("{} wrote to you in {place}: \u{201c}{title}\u{201d}", who.handle),
    ))
}

/// Answers one request. `note` is set when a new message was addressed
/// to someone.
pub async fn answer(store: &Store, who: &Who<'_>, ask: ForumAsk, out: &mut Outcome) -> Vec<ForumNews> {
    match ask {
        ForumAsk::Conferences => vec![conferences(store, who).await],
        ForumAsk::Topics { conference } => topics(store, who, conference).await,
        ForumAsk::Topic { topic } => show_topic(store, who, topic).await,
        ForumAsk::NextUnread { conference } => {
            if !may(store, who, conference).await.read {
                return refused(NOT_OPEN);
            }
            match store.first_unread_topic(who.user, conference).await {
                Ok(Some(t)) => {
                    let mut out = show_topic(store, who, t).await;
                    out.extend(topics(store, who, conference).await);
                    out
                }
                Ok(None) => vec![ForumNews::AllRead],
                Err(e) => failed(&e),
            }
        }
        ForumAsk::MarkAllRead { conference } => {
            if !may(store, who, conference).await.read {
                return refused(NOT_OPEN);
            }
            if !who.guest
                && let Err(e) = store.mark_conference_read(who.user, conference).await
            {
                return failed(&e);
            }
            let mut out = vec![conferences(store, who).await];
            out.extend(topics(store, who, conference).await);
            out
        }
        ForumAsk::NewTopic {
            conference,
            title,
            body,
            to,
        } => {
            let may = may(store, who, conference).await;
            if !may.add_topic {
                return refused("You may not start topics in this conference.");
            }
            if let Err(why) = check_body(&body) {
                return refused(why);
            }
            let to = match addressee(store, to.as_deref()).await {
                Ok(to) => to,
                Err(why) => return refused(&why),
            };
            match store.new_topic(conference, who.user, &title, &body, to).await {
                Ok((t, m)) => {
                    info!(user = %who.handle, topic = t, "new topic");
                    log(store, who, Kind::Post, format!("new topic \"{title}\""), t).await;
                    out.note = addressed(store, who, to, conference, &title).await;
                    out.posted = Some((conference, title.clone()));
                    after(store, who, conference, Some(t), Some(m)).await
                }
                Err(e) => failed(&e),
            }
        }
        ForumAsk::Reply {
            topic,
            parent,
            body,
            to,
        } => {
            let (t, may) = match open_topic(store, who, topic).await {
                Ok(x) => x,
                Err(news) => return news,
            };
            if !may.write {
                return refused("You may not write in this conference.");
            }
            if t.locked && !may.moderate {
                return refused("This topic is locked.");
            }
            if let Err(why) = check_body(&body) {
                return refused(why);
            }
            let to = match addressee(store, to.as_deref()).await {
                Ok(to) => to,
                Err(why) => return refused(&why),
            };
            match store.reply(t.id, parent, who.user, &body, to).await {
                Ok(m) => {
                    log(store, who, Kind::Reply, format!("reply in \"{}\"", t.title), t.id).await;
                    out.note = addressed(store, who, to, t.conference_id, &t.title).await;
                    out.posted = Some((t.conference_id, t.title.clone()));
                    after(store, who, t.conference_id, Some(t.id), Some(m)).await
                }
                Err(e) => failed(&e),
            }
        }
        ForumAsk::Edit { message, body } => {
            let Ok(Some(m)) = store.message(message).await else {
                return refused("That message is no longer there.");
            };
            let (t, may) = match open_topic(store, who, m.topic_id).await {
                Ok(x) => x,
                Err(news) => return news,
            };
            let info = message_info(&m, who, may, 0, t.locked, thea_store::now());
            if !info.editable {
                return refused("That message can no longer be changed.");
            }
            if let Err(why) = check_body(&body) {
                return refused(why);
            }
            match store.edit_message(m.id, &body).await {
                Ok(()) => after(store, who, t.conference_id, Some(t.id), Some(m.id)).await,
                Err(e) => failed(&e),
            }
        }
        ForumAsk::Delete { message } => {
            let Ok(Some(m)) = store.message(message).await else {
                return refused("That message is no longer there.");
            };
            let (t, may) = match open_topic(store, who, m.topic_id).await {
                Ok(x) => x,
                Err(news) => return news,
            };
            let info = message_info(&m, who, may, 0, t.locked, thea_store::now());
            if !info.deletable {
                return refused("You may not delete that message.");
            }
            match store.delete_message(m.id).await {
                Ok(gone) => {
                    info!(user = %who.handle, message = m.id, "message deleted");
                    let topic = (!gone).then_some(t.id);
                    after(store, who, t.conference_id, topic, None).await
                }
                Err(e) => failed(&e),
            }
        }
        ForumAsk::Moderate { topic, change } => {
            let (t, may) = match open_topic(store, who, topic).await {
                Ok(x) => x,
                Err(news) => return news,
            };
            if !may.moderate {
                return refused("Only moderators can do that.");
            }
            let mut conference = t.conference_id;
            let done = match &change {
                TopicChange::Lock(on) => store.set_topic_marks(t.id, None, Some(*on)).await,
                TopicChange::Sticky(on) => store.set_topic_marks(t.id, Some(*on), None).await,
                TopicChange::Rename(title) => store.rename_topic(t.id, title).await,
                TopicChange::Move(to) => match store.conference(*to).await {
                    Ok(Some(c)) => {
                        conference = c.id;
                        store.move_topic(t.id, c.id).await
                    }
                    Ok(None) => return refused("That conference is no longer there."),
                    Err(e) => Err(e),
                },
            };
            if let Err(e) = done {
                return failed(&e);
            }
            info!(user = %who.handle, topic = t.id, ?change, "topic moderated");
            let mut out = show_topic(store, who, t.id).await;
            out.extend(topics(store, who, t.conference_id).await);
            if conference != t.conference_id {
                out.push(conferences(store, who).await);
            }
            out
        }
    }
}
