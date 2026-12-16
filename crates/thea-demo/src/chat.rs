//! Chat rooms with their logs kept, and a few hundred lines said in them
//! over the last weeks, by members who were on at the time.

use crate::words::{Topic, Words};
use crate::{Demo, R, db, st};
use thea_store::activity::Kind;

const ROOMS: [(&str, &str, &str, Topic, usize); 3] = [
    ("lobby", "Lobby", "Say hello, stay a while", Topic::General, 170),
    (
        "cafe",
        "Cloud Nine Café",
        "Coffee, tea and cloud talk",
        Topic::Skies,
        130,
    ),
    (
        "music",
        "Music Lounge",
        "Now playing: whatever you like",
        Topic::Music,
        100,
    ),
];

const HELLOS: [&str; 8] = [
    "hi all!",
    "evening, everyone",
    "hello hello",
    "o/",
    "hey folks, what's new?",
    "good morning from here",
    "*waves*",
    "hiya",
];

const BYES: [&str; 6] = [
    "night all!",
    "off to bed, see you tomorrow",
    "gotta run, bye!",
    "later, folks",
    "that's me for today, take care",
    "bye bye o/",
];

pub async fn fill(d: &mut Demo) -> R<()> {
    let mut rng = d.rng.fork("chat");
    let mut lines: Vec<(i64, i64, i64, String, bool, String)> = Vec::new(); // at, room, user, name, action, text
    for (name, title, topic_line, topic, wanted) in ROOMS {
        let room = match d.store.room_by_name(name).await.map_err(st)? {
            Some(r) => r,
            None => d.store.create_room(name, title).await.map_err(st)?,
        };
        d.store.set_room_topic(name, topic_line).await.map_err(st)?;
        d.store.set_room_log(name, true).await.map_err(st)?;
        let mut said = 0;
        let mut tries = 0;
        while said < wanted && tries < 400 {
            tries += 1;
            // Chats cluster in the last weeks; the log keeps them all.
            let ago = (rng.unit().powf(2.0) * 60.0 * 86_400.0) as i64;
            let around = d.now - ago - 1800;
            let Some((first, t0)) = d.someone_on(Some(topic), &[], around, around + 86_400) else {
                continue;
            };
            // Who else was on then.
            let mut here = vec![first];
            for (p, person) in d.people.iter().enumerate() {
                if p != first
                    && person.active()
                    && person
                        .visits
                        .iter()
                        .any(|(s, e)| *s <= t0 + 300 && t0 + 600 <= *e)
                    && here.len() < 5
                {
                    here.push(p);
                }
            }
            if here.len() < 2 {
                continue;
            }
            let mut t = t0;
            let n = rng.range(6, 22) as usize;
            for (k, &p) in here.iter().enumerate() {
                let text = if k == 0 {
                    rng.pick(&HELLOS).to_string()
                } else if rng.chance(0.5) {
                    format!("hey {}!", d.people[here[0]].name())
                } else {
                    rng.pick(&HELLOS).to_string()
                };
                lines.push((t, room.id, d.people[p].id, d.people[p].name().into(), false, text));
                t += rng.range(8, 70);
            }
            for _ in 0..n {
                let p = here[rng.below(here.len())];
                let theirs = crate::members::talk(&mut rng, topic);
                let mut w = Words { rng: &mut rng };
                let (action, text) = if w.rng.chance(0.08) {
                    (true, w.chat_action(theirs))
                } else {
                    (false, w.chat_line(theirs))
                };
                lines.push((
                    t,
                    room.id,
                    d.people[p].id,
                    d.people[p].name().into(),
                    action,
                    text,
                ));
                t += rng.range(10, 140);
            }
            let p = here[rng.below(here.len())];
            lines.push((
                t,
                room.id,
                d.people[p].id,
                d.people[p].name().into(),
                false,
                rng.pick(&BYES).to_string(),
            ));
            said += n + here.len() + 1;
            // Sometimes one asks another to chat in private.
            if rng.chance(0.2) {
                let (a, b) = (here[0], here[1]);
                let text = format!("asked {} to chat", d.people[b].name());
                d.note_on(t + 30, Kind::ChatRequest, a, None, text);
            }
        }
        d.count("chat rooms", 1);
    }
    lines.sort_by_key(|l| l.0);
    lines.retain(|l| l.0 < d.now - 30);
    let mut tx = d.db.begin().await.map_err(db)?;
    for (at, room, user, name, action, text) in &lines {
        sqlx::query(
            "INSERT INTO chat_lines (room_id, at, user_id, username, action, text) VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(room)
        .bind(at)
        .bind(user)
        .bind(name)
        .bind(i64::from(*action))
        .bind(text)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    }
    tx.commit().await.map_err(db)?;
    d.count("chat lines", lines.len() as i64);
    Ok(())
}
