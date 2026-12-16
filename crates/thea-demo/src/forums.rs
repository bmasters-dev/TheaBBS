//! The forums: six of them, with topics and threads by many members,
//! replies and quotes, pinned, locked, moved, edited and deleted ones,
//! and what the demo's Visitor has read.

use crate::people::{ADMIN, DEMO};
use crate::words::{Topic, Words};
use crate::{Demo, R, db, st};
use thea_store::activity::Kind;

/// A forum the demo has: its name, title, description, what it talks
/// about, and titles written by hand for a start.
#[derive(Debug)]
pub struct Plan {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub topic: Topic,
    pub titles: &'static [&'static str],
}

pub const FORUMS: [Plan; 6] = [
    Plan {
        name: "main",
        title: "General chat",
        description: "Anything and everything: say hello, tell us about your day",
        topic: Topic::General,
        titles: &[
            "What's the view out your window today?",
            "Tea or coffee: the eternal thread",
            "What brought you to Cloud Nine?",
            "Good news only",
            "Post your desk",
            "Favorite rainy-day snacks",
            "Cloud Nine turns six months old!",
            "Weekend plans, however small",
        ],
    },
    Plan {
        name: "skies",
        title: "Cloud Watching",
        description: "Clouds, skies, weather and the people who look up",
        topic: Topic::Skies,
        titles: &[
            "Cloud of the day",
            "Lenticular clouds over the ridge",
            "Mammatus after last night's storm",
            "Sun halo spotted at lunch",
            "Fog in the valley again",
            "Do contrails count as clouds?",
            "Best app for cloud spotting?",
            "Cumulonimbus season is here",
            "Sunset thread: post yours",
        ],
    },
    Plan {
        name: "music",
        title: "Music Lounge",
        description: "What you're listening to, playing and making",
        topic: Topic::Music,
        titles: &[
            "What are you listening to right now?",
            "Glass Horizon is stuck in my head",
            "Tracker modules appreciation thread",
            "Songs that sound like clouds",
            "Share your playlists",
            "Vinyl or digital?",
            "Chiptune night recap",
        ],
    },
    Plan {
        name: "pixels",
        title: "Pixel Gallery",
        description: "Pictures, pixel art and wallpapers: show and tell",
        topic: Topic::Pixels,
        titles: &[
            "Show your latest pixel art",
            "Palette swap challenge",
            "Glossy wallpapers from 2007",
            "Help me shade water drops",
            "Weekly theme: bubbles",
            "Gradient tips for skies",
        ],
    },
    Plan {
        name: "tech",
        title: "Tech Talk",
        description: "Computers old and new, modems, terminals and fixing things",
        topic: Topic::Tech,
        titles: &[
            "Modem sounds you still hear in your sleep",
            "Which terminal font do you use?",
            "My Raspberry Pi weather station",
            "Backing up old floppies",
            "Keyboard switch debate",
            "Help: my laptop fan sounds like a jet",
        ],
    },
    Plan {
        name: "swap",
        title: "Swap Meet",
        description: "Trade, give away and hunt for things",
        topic: Topic::Swap,
        titles: &[
            "For trade: boxed joystick, barely used",
            "Looking for a cloud-shaped mug",
            "Postcard swap, round three",
            "Trading cassette tapes",
            "Free to a good home: CRT monitor",
            "Swap meet etiquette",
        ],
    },
];

/// One message planned.
struct Msg {
    at: i64,
    author: usize,
    /// The message replied to, by its place in the thread.
    parent: Option<usize>,
    md: String,
    to: Option<usize>,
}

struct Thread {
    forum: usize,
    title: String,
    msgs: Vec<Msg>,
    sticky: bool,
    locked: bool,
    /// Moved to this forum at this time by this moderator.
    moved: Option<(usize, i64, usize)>,
    /// The topic already there (the welcome topic).
    existing: Option<i64>,
}

/// The first plain sentence of a message, for quoting it.
fn lead(md: &str) -> String {
    let para = md
        .split("\n\n")
        .find(|p| !p.starts_with('>') && !p.starts_with('-') && !p.trim().is_empty())
        .unwrap_or("");
    let plain: String = para.chars().filter(|c| *c != '*').collect();
    let first = plain.split_inclusive(['.', '!', '?']).next().unwrap_or(&plain);
    first.trim().to_string()
}

fn coadmins(d: &Demo) -> Vec<usize> {
    let mut v = vec![0];
    v.extend(
        d.people
            .iter()
            .enumerate()
            .filter(|(_, p)| p.spec.flags.contains(&"coadmin"))
            .map(|(i, _)| i),
    );
    v
}

/// Plans a thread's replies after its first message, in `forum`'s talk.
fn replies(d: &mut Demo, thread: &mut Thread, topic: Topic, wanted: usize) {
    let mut rng = d.rng.fork("replies");
    while thread.msgs.len() < wanted {
        let last = thread.msgs.len() - 1;
        let prev_at = thread.msgs[last].at;
        // Busy threads answer within hours; quiet ones over days.
        let gap = 120 + rng.wait(if wanted > 12 { 5.0 * 3600.0 } else { 20.0 * 3600.0 });
        let after = prev_at + gap;
        if after >= d.now - 600 {
            break;
        }
        let not = [thread.msgs[last].author];
        let Some((author, at)) = d.someone_on(Some(topic), &not, after, after + 3 * 86_400) else {
            break;
        };
        if at >= d.now - 300 {
            break;
        }
        let parent = match rng.below(20) {
            0..=11 => last,
            12..=16 => 0,
            _ => rng.below(last + 1),
        };
        let quote = rng.chance(0.2).then(|| {
            let p = &thread.msgs[parent];
            (d.people[p.author].name().to_string(), lead(&p.md))
        });
        let md = Words { rng: &mut rng }.post(topic, quote.as_ref().map(|(a, b)| (a.as_str(), b.as_str())));
        thread.msgs.push(Msg {
            at,
            author,
            parent: Some(parent),
            md,
            to: None,
        });
    }
}

/// How long a thread is: mostly short, some long.
fn length(rng: &mut crate::rng::Rng) -> usize {
    match rng.below(10) {
        0 => 1,
        1..=5 => rng.range(2, 7) as usize,
        6..=8 => rng.range(6, 14) as usize,
        _ => rng.range(15, 30) as usize,
    }
}

pub async fn fill(d: &mut Demo) -> R<()> {
    let mut rng = d.rng.fork("forums");
    // The forums.
    let mut ids = Vec::new();
    for plan in &FORUMS {
        let f = match d.store.forum_by_name(plan.name).await.map_err(st)? {
            Some(f) => f,
            None => d.store.create_forum(plan.name, plan.title).await.map_err(st)?,
        };
        d.store
            .rename_forum(plan.name, plan.title, Some(plan.description))
            .await
            .map_err(st)?;
        ids.push(f.id);
    }
    let names: Vec<&str> = FORUMS.iter().map(|p| p.name).collect();
    d.store.order_forums(&names).await.map_err(st)?;
    let mods = coadmins(d);
    let demo = d.index(DEMO);
    let mut threads: Vec<Thread> = Vec::new();

    // The welcome topic the admin's account posted, with its answers.
    let general = ids[0];
    let welcome = d.store.topics(general, d.people[0].id).await.map_err(st)?;
    if let Some(t) = welcome.first() {
        let mut th = Thread {
            forum: 0,
            title: t.title.clone(),
            msgs: vec![Msg {
                at: d.people[0].visits[0].0 + 300,
                author: 0,
                parent: None,
                md: String::new(),
                to: None,
            }],
            sticky: true,
            locked: false,
            moved: None,
            existing: Some(t.id),
        };
        let mut w = Words { rng: &mut rng };
        let hellos: Vec<String> = (0..40).map(|_| w.nod()).collect();
        let mut i = 0;
        let mut joined: Vec<usize> = (1..d.people.len()).filter(|p| d.people[*p].active()).collect();
        joined.sort_by_key(|p| d.people[*p].joined_at);
        for p in joined.into_iter().take(22) {
            let after = d.people[p].joined_at;
            if let Some(at) = d.moment(p, after, after + 4 * 86_400) {
                let place = d.people[p].spec.location;
                let md = format!(
                    "Hello from {place}! {} {}",
                    hellos[i % hellos.len()],
                    Words { rng: &mut rng }.sentence(d.people[p].spec.likes)
                );
                i += 1;
                th.msgs.push(Msg {
                    at,
                    author: p,
                    parent: Some(0),
                    md,
                    to: None,
                });
            }
        }
        th.msgs[1..].sort_by_key(|m| m.at);
        threads.push(th);
    }

    // Each forum's topics.
    for (fi, plan) in FORUMS.iter().enumerate() {
        // A pinned, locked note from the admin first (General has the welcome topic).
        if fi > 0 {
            let at = d
                .next_moment(0, d.start + (fi as i64) * 86_400)
                .unwrap_or(d.start);
            let md = format!(
                "Welcome to **{}**: {}.\n\nA few house rules for this corner:\n\n- Be kind, and stay on topic (more or less).\n- One topic per thing; reply rather than start a new one.\n- Pictures, songs and files go in this forum's library.\n\n{}",
                plan.title,
                plan.description.to_lowercase(),
                Words { rng: &mut rng }.paragraph(plan.topic, 2)
            );
            threads.push(Thread {
                forum: fi,
                title: format!("Welcome to {}: read me first", plan.title),
                msgs: vec![Msg {
                    at,
                    author: 0,
                    parent: None,
                    md,
                    to: None,
                }],
                sticky: true,
                locked: true,
                moved: None,
                existing: None,
            });
        }
        let count = match fi {
            0 => rng.range(18, 24),
            1 => rng.range(20, 25),
            _ => rng.range(9, 18),
        } as usize;
        for k in 0..count {
            let title = match plan.titles.get(k) {
                Some(t) => t.to_string(),
                None => Words { rng: &mut rng }.title(plan.topic),
            };
            // Newer boards are busier: topics lean towards recent months.
            let span = (d.now - d.start - 4 * 86_400) as f64;
            let at = d.now - (span * rng.unit().powf(1.3)) as i64 - 3600;
            let Some((author, at)) = d.someone_on(Some(plan.topic), &[], at, at + 4 * 86_400) else {
                continue;
            };
            let md = Words { rng: &mut rng }.post(plan.topic, None);
            let mut th = Thread {
                forum: fi,
                title,
                msgs: vec![Msg {
                    at,
                    author,
                    parent: None,
                    md,
                    to: None,
                }],
                sticky: false,
                locked: false,
                moved: None,
                existing: None,
            };
            let wanted = length(&mut rng);
            replies(d, &mut th, plan.topic, wanted);
            threads.push(th);
        }
    }

    // A few topics started in General that a moderator moved where they belong.
    for (to, title) in [
        (4, "Anyone know why my modem won't dial?"),
        (5, "Selling my old camera, any takers?"),
    ] {
        let at = d.now - rng.range(20, 90) * 86_400;
        let topic = FORUMS[to].topic;
        let Some((author, at)) = d.someone_on(Some(topic), &[], at, at + 4 * 86_400) else {
            continue;
        };
        let md = Words { rng: &mut rng }.post(topic, None);
        let mut th = Thread {
            forum: 0,
            title: title.into(),
            msgs: vec![Msg {
                at,
                author,
                parent: None,
                md,
                to: None,
            }],
            sticky: false,
            locked: false,
            moved: None,
            existing: None,
        };
        let m = mods[rng.below(mods.len())];
        if let Some(mt) = d.next_moment(m, at + 1800) {
            th.msgs.push(Msg {
                at: mt,
                author: m,
                parent: Some(0),
                md: format!(
                    "Moving this to **{}**, where it will find its people.",
                    FORUMS[to].title
                ),
                to: None,
            });
            th.moved = Some((to, mt + 60, m));
        }
        let wanted = th.msgs.len() + rng.range(2, 8) as usize;
        replies(d, &mut th, topic, wanted);
        threads.push(th);
    }

    // A heated one, locked by a moderator.
    if let Some(th) = threads
        .iter_mut()
        .filter(|t| t.forum == 4 && !t.sticky && t.msgs.len() >= 8)
        .max_by_key(|t| t.msgs.len())
    {
        let last = th.msgs.last().map_or(d.now, |m| m.at);
        let m = mods[1 % mods.len()];
        let at = d.next_moment(m, last + 600);
        if let Some(at) = at.filter(|t| *t < d.now - 60) {
            th.msgs.push(Msg {
                at,
                author: m,
                parent: None,
                md: "Locking this one: it has run its course, and the fans are getting loud. Thanks, all."
                    .into(),
                to: None,
            });
            th.locked = true;
        }
    }
    // A few replies are addressed to the demo's Visitor.
    let mut addressed = 0;
    for th in threads.iter_mut().filter(|t| t.msgs.len() > 2) {
        if addressed == 3 {
            break;
        }
        if let Some(m) = th
            .msgs
            .iter_mut()
            .skip(1)
            .rev()
            .find(|m| m.author != demo && m.at > d.now - 20 * 86_400)
        {
            m.to = Some(demo);
            m.md = format!("{}\n\n{DEMO}, what do you make of it?", m.md);
            addressed += 1;
        }
    }

    // Write them in time order, so ids follow time.
    let mut events: Vec<(i64, usize, usize)> = Vec::new();
    for (ti, th) in threads.iter().enumerate() {
        for (mi, m) in th.msgs.iter().enumerate() {
            events.push((m.at, ti, mi));
        }
    }
    events.sort();
    let mut topic_ids: Vec<Option<i64>> = threads.iter().map(|t| t.existing).collect();
    let mut message_ids: Vec<Vec<i64>> = threads.iter().map(|t| vec![0; t.msgs.len()]).collect();
    let mut posts = 0;
    for (at, ti, mi) in events {
        let th = &threads[ti];
        let m = &th.msgs[mi];
        let author = d.people[m.author].id;
        let to = m.to.map(|p| d.people[p].id);
        if mi == 0 {
            let message = if let Some(t) = th.existing {
                let first = d.store.messages(t).await.map_err(st)?;
                first.first().map(|m| m.id).ok_or("the welcome topic is empty")?
            } else {
                let body = thea_rtext::from_markdown(&m.md).to_cbor();
                let (t, message) = d
                    .store
                    .new_topic(ids[th.forum], author, &th.title, &body, to)
                    .await
                    .map_err(st)?;
                topic_ids[ti] = Some(t);
                message
            };
            let t = topic_ids[ti].ok_or("no topic")?;
            sqlx::query("UPDATE topics SET created_at = ?, last_post_at = ? WHERE id = ?")
                .bind(at)
                .bind(at)
                .bind(t)
                .execute(&d.db)
                .await
                .map_err(db)?;
            d.set_time("messages", "created_at", message, at).await?;
            message_ids[ti][0] = message;
            let title = th.title.clone();
            d.note_on(
                at,
                Kind::Post,
                m.author,
                Some(t),
                format!("new topic \"{title}\""),
            );
        } else {
            let t = topic_ids[ti].ok_or("a reply before its topic")?;
            let parent = m.parent.map(|p| message_ids[ti][p]).filter(|id| *id > 0);
            let body = thea_rtext::from_markdown(&m.md).to_cbor();
            let message = d.store.reply(t, parent, author, &body, to).await.map_err(st)?;
            d.set_time("messages", "created_at", message, at).await?;
            sqlx::query("UPDATE topics SET last_post_at = max(last_post_at, ?) WHERE id = ?")
                .bind(at)
                .bind(t)
                .execute(&d.db)
                .await
                .map_err(db)?;
            message_ids[ti][mi] = message;
            let title = th.title.clone();
            d.note_on(
                at,
                Kind::Reply,
                m.author,
                Some(t),
                format!("reply in \"{title}\""),
            );
        }
        posts += 1;
    }

    // Pins, locks and moves.
    for (ti, th) in threads.iter().enumerate() {
        let Some(t) = topic_ids[ti] else { continue };
        if th.sticky || th.locked {
            d.store
                .set_topic_marks(t, Some(th.sticky), Some(th.locked))
                .await
                .map_err(st)?;
        }
        if let Some((to, _, _)) = th.moved {
            d.store.move_topic(t, ids[to]).await.map_err(st)?;
        }
    }
    // Some messages were changed a little after writing them.
    let mut edited = 0;
    for (ti, th) in threads.iter().enumerate() {
        for (mi, m) in th.msgs.iter().enumerate() {
            if th.existing.is_some() && mi == 0 || !rng.chance(0.05) {
                continue;
            }
            let id = message_ids[ti][mi];
            let md = format!("{}\n\n*Edit: {}*", m.md, rng.pick(&EDITS));
            let body = thea_rtext::from_markdown(&md).to_cbor();
            d.store.edit_message(id, &body).await.map_err(st)?;
            d.set_time("messages", "edited_at", id, m.at + rng.range(60, 14 * 60))
                .await?;
            edited += 1;
        }
    }
    // And a few were deleted, by their writers or a moderator.
    let mut deleted = 0;
    for (ti, th) in threads.iter().enumerate() {
        if th.msgs.len() > 4 && rng.chance(0.12) {
            let mi = rng.range(1, th.msgs.len() as i64 - 1) as usize;
            d.store.delete_message(message_ids[ti][mi]).await.map_err(st)?;
            deleted += 1;
        }
    }
    // What the Visitor and the admin have read: the admin nearly all, the
    // Visitor most of what is older than their last visits.
    let demo_last = d.people[demo].visits.last().map_or(d.now, |v| v.0);
    let admin = d.index(ADMIN);
    for (ti, th) in threads.iter().enumerate() {
        let Some(t) = topic_ids[ti] else { continue };
        for (p, cutoff) in [
            (admin, d.now - 2 * 86_400),
            (demo, demo_last - rng.range(0, 12) * 86_400),
        ] {
            if p == demo && rng.chance(0.1) {
                continue;
            }
            let upto = th
                .msgs
                .iter()
                .enumerate()
                .filter(|(_, m)| m.at <= cutoff)
                .map(|(mi, _)| message_ids[ti][mi])
                .max();
            if let Some(upto) = upto {
                d.store.mark_read(d.people[p].id, t, upto).await.map_err(st)?;
            }
        }
    }
    let topics = topic_ids.iter().filter(|t| t.is_some()).count() as i64;
    d.count("forums", FORUMS.len() as i64);
    d.count("forum topics", topics);
    d.count("forum messages", posts);
    d.count("forum messages edited", edited);
    d.count("forum messages deleted", deleted);
    d.count(
        "forum topics moved",
        threads.iter().filter(|t| t.moved.is_some()).count() as i64,
    );
    d.count(
        "forum topics pinned",
        threads.iter().filter(|t| t.sticky).count() as i64,
    );
    d.count(
        "forum topics locked",
        threads.iter().filter(|t| t.locked).count() as i64,
    );
    let unread = d.store.unread(d.people[demo].id, &ids).await.map_err(st)?;
    d.count("forum messages unread by Visitor", unread);
    Ok(())
}

const EDITS: [&str; 6] = [
    "typo.",
    "fixed the link.",
    "spelling, sorry!",
    "added a bit.",
    "clearer now, I hope.",
    "wrong cloud, corrected.",
];
