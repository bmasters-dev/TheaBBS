//! The rest of a lived-in board: reports waiting for the admin, a hidden
//! profile, invitations, messages left for the admin, broadcasts, the
//! board's own letters waiting in mailboxes, credits, a last day coming
//! up, the sample add-ons with their history, the documents, and the
//! starter bookmarks.

use crate::files::credits;
use crate::people::{ADMIN, DEMO, Role};
use crate::words::{Topic, Words};
use crate::{Demo, R, db, st};
use thea_store::activity::Kind;
use thea_store::moderation::{Filed, What};

const BY_ADMIN: &str = "(by the admin, with thea-admin)";

/// A day as YYYY-MM-DD, in UTC.
pub fn ymd(t: i64) -> String {
    // Howard Hinnant's days-to-civil.
    let z = t.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{m:02}-{d:02}", if m <= 2 { y + 1 } else { y })
}

/// "March 4": for the news.
fn spoken_day(t: i64) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let s = ymd(t);
    let m: usize = s[5..7].parse().unwrap_or(1);
    let d: u32 = s[8..10].parse().unwrap_or(1);
    format!("{} {d}", MONTHS[m.clamp(1, 12) - 1])
}

pub async fn fill(d: &mut Demo) -> R<()> {
    reports(d).await?;
    invitations(d).await?;
    admin_messages(d).await?;
    broadcasts(d).await?;
    letters(d).await?;
    credit_grants(d).await?;
    last_day(d).await?;
    mail_log(d);
    addons(d).await?;
    documents(d)?;
    bookmarks(d).await?;
    jobs(d).await?;
    admin_name(d)?;
    Ok(())
}

/// Reports: one profile hidden after three, and two waiting for the
/// admin (a picture, and what someone wrote).
async fn reports(d: &mut Demo) -> R<()> {
    let reported = [
        (
            d.people.iter().position(|p| p.spec.role == Role::Hidden),
            vec![
                ("Nimbus", "An advert for modems, not a profile"),
                ("TeaAndToast", "Spam: selling things to everyone"),
                ("SwapQueen", "Looks like an ad, and he wrote to me three times"),
            ],
        ),
        (
            Some(d.index("Thunderhead")),
            vec![(
                "MistyMorning",
                "The picture flashes like lightning; a bit much for me",
            )],
        ),
        (
            Some(d.index("Overclocked")),
            vec![
                ("Daydreamer", "The line about other people's computers is unkind"),
                ("TeaAndToast", "Not very friendly words in the profile"),
            ],
        ),
    ];
    let mut n = 0;
    for (target, by) in reported {
        let Some(target) = target else { continue };
        let tid = d.people[target].id;
        let tname = d.people[target].name();
        // When each reporter came across it: on a visit after the target
        // joined, recently if they can; the reports go in that order.
        let since = d.people[target].joined_at + 3600;
        let mut when = Vec::new();
        for (who, reason) in by {
            let r = d.index(who);
            let t = d
                .moment(r, since.max(d.now - 40 * 86_400), d.now - 3600)
                .or_else(|| d.moment(r, since, d.now - 60));
            if let Some(t) = t {
                when.push((t, r, reason));
            }
        }
        when.sort();
        for (t, r, reason) in when {
            let filed = d
                .store
                .report(What::Profile, tid, d.people[r].id, reason)
                .await
                .map_err(st)?;
            sqlx::query("UPDATE reports SET at = ? WHERE what = 'profile' AND target = ? AND reporter = ?")
                .bind(t)
                .bind(tid)
                .bind(d.people[r].id)
                .execute(&d.db)
                .await
                .map_err(db)?;
            d.note_on(
                t,
                Kind::Report,
                r,
                Some(tid),
                format!("reported {tname}'s profile: {reason}"),
            );
            n += 1;
            if let Filed::Taken { count, hidden: true } = filed {
                sqlx::query("UPDATE hidden SET since = ? WHERE what = 'profile' AND target = ?")
                    .bind(t)
                    .bind(tid)
                    .execute(&d.db)
                    .await
                    .map_err(db)?;
                d.note(
                    t + 1,
                    Kind::Report,
                    Some(tid),
                    Some(tid),
                    format!("profile hidden after {count} reports, until the admin looks at it"),
                );
            }
        }
    }
    d.count("reports waiting for the admin", n);
    let hidden = d.store.hidden(What::Profile).await.map_err(st)?.len() as i64;
    d.count("profiles hidden after reports", hidden);
    Ok(())
}

async fn invitations(d: &mut Demo) -> R<()> {
    let admin = d.people[0].id;
    let mut made = 0;
    for (uses, days, ago, used) in [(1, 14, 3, 0), (5, 30, 12, 3), (1, 14, 40, 1)] {
        d.store
            .create_invite(uses, Some(days), Some(admin))
            .await
            .map_err(st)?;
        let created = d
            .next_moment(0, d.now - ago * 86_400)
            .unwrap_or(d.now - ago * 86_400);
        sqlx::query(
            "UPDATE invites SET created_at = ?, expires_at = ?, uses_left = ? WHERE id = (SELECT max(id) FROM invites)",
        )
        .bind(created)
        .bind(created + days * 86_400)
        .bind(uses - used)
        .execute(&d.db)
        .await
        .map_err(db)?;
        made += 1;
    }
    d.count("invitations", made);
    Ok(())
}

/// Messages left for the admin when nobody answered "chat with the
/// admin": kept for the admin, and each a letter from the board to the
/// admin that waits for their keys, as the board does it.
async fn admin_messages(d: &mut Demo) -> R<()> {
    let messages = [
        (
            "Daydreamer",
            50,
            "Hi! Could the café room keep its log a little longer? I missed a good conversation.",
        ),
        (
            "RetroRalph",
            21,
            "Found an old modem manual that might suit the documents library. Shall I upload it?",
        ),
        (
            "Puddlejumper",
            4,
            "Thanks for approving me so quickly. Where do I post my first cloud picture?",
        ),
        (
            "Glimmer",
            2,
            "Hello! I'm waiting to be approved, no rush. A friend told me about the Cloud Watching forum.",
        ),
    ];
    let mut n = 0;
    for (who, ago, text) in messages {
        let p = d.index(who);
        let Some(t) = d
            .moment(p, d.now - ago * 86_400, d.now - 600)
            .or_else(|| d.moment(p, d.start, d.now - 600))
        else {
            continue;
        };
        let (id, name) = (d.people[p].id, d.people[p].name());
        let m = d
            .store
            .leave_admin_message(Some(id), name, text)
            .await
            .map_err(st)?;
        d.set_time("admin_messages", "created_at", m, t).await?;
        d.note_on(t, Kind::AdminChatRequest, p, None, "left a message for the admin");
        let body = thea_server::mail::body(text);
        d.store
            .wait_mail(d.people[0].id, &format!("A message from {name}"), &body)
            .await
            .map_err(st)?;
        set_last_waiting(d, t).await?;
        n += 1;
    }
    d.count("messages left for the admin", n);
    Ok(())
}

async fn set_last_waiting(d: &Demo, at: i64) -> R<()> {
    sqlx::query("UPDATE mail_waiting SET created_at = ? WHERE id = (SELECT max(id) FROM mail_waiting)")
        .bind(at)
        .execute(&d.db)
        .await
        .map_err(db)?;
    Ok(())
}

/// Broadcasts the admin sent to everyone on. The board keeps them as a
/// record; members who come later never see them.
async fn broadcasts(d: &mut Demo) -> R<()> {
    let texts = [
        (
            150,
            "Welcome, early birds! The forums are open; say hello in General chat.",
        ),
        (
            95,
            "The board restarts in five minutes for an update. Back before your tea is cold.",
        ),
        (40, "Trivia night in ten minutes: open the Games corner!"),
        (
            6,
            "Look up! Big cumulus towers over half the country this afternoon.",
        ),
    ];
    for (ago, text) in texts {
        let t = d
            .next_moment(0, d.now - ago * 86_400)
            .unwrap_or(d.now - ago * 86_400);
        let id = d.store.broadcast(text, None).await.map_err(st)?;
        d.set_time("broadcasts", "created_at", id, t).await?;
        d.note_on(t, Kind::ChatRequest, 0, None, format!("broadcast: {text}"));
    }
    d.count("broadcasts", texts.len() as i64);
    Ok(())
}

/// Letters the board itself writes, waiting for the Visitor's and the
/// admin's keys: their terminal makes the keys at the first visit, and the
/// board seals the letters to them then.
async fn letters(d: &mut Demo) -> R<()> {
    let board = d.config.board.name.clone();
    let demo = d.index(DEMO);
    let letters = [
        (
            demo,
            d.people[demo].joined_at + 3600,
            format!("Welcome to {board}"),
            format!(
                "Welcome aboard!\n\
                 This account is the one everyone trying {board} shares, so be kind to it.\n\
                 Have a look around: the forums, the file libraries with their pictures and songs, the chat rooms, and the games corner.\n\
                 Letters like this one are sealed on your computer: only you can read them."
            ),
        ),
        (
            demo,
            d.now - 9 * 86_400,
            "Trivia night on Friday".to_string(),
            "Trivia night is on Friday evening in the Games corner.\nThe winner gets 10 credits. Questions about clouds are not guaranteed, but likely.".into(),
        ),
        (
            demo,
            d.now - 2 * 86_400,
            "Your weekly digest".to_string(),
            "This week on the board: new pictures in Cloud pictures, two new songs, and a lively thread about lenticular clouds.\nSee you in the Lobby!".into(),
        ),
        (
            0,
            d.people[0].joined_at + 600,
            format!("{board} is ready"),
            "Your board is set up. Approve new members with Admin, Waiting for approval, and keep an eye on the activity log.".into(),
        ),
    ];
    let n = letters.len() as i64;
    for (p, at, subject, text) in letters {
        let body = thea_server::mail::body(&text);
        d.store
            .wait_mail(d.people[p].id, &subject, &body)
            .await
            .map_err(st)?;
        set_last_waiting(d, at).await?;
    }
    let waiting: i64 = sqlx::query_scalar("SELECT count(*) FROM mail_waiting WHERE user_id IN (?, ?)")
        .bind(d.people[0].id)
        .bind(d.people[demo].id)
        .fetch_one(&d.db)
        .await
        .map_err(db)?;
    d.count("board letters waiting for Visitor and Skywatcher", waiting.max(n));
    Ok(())
}

/// Credits the admin gave, with reasons.
async fn credit_grants(d: &mut Demo) -> R<()> {
    let grants = [
        ("PixelPetra", 50, "for the best wallpapers of the season"),
        ("Nimbus", 40, "thanks for moderating"),
        ("ModemMarge", 40, "thanks for moderating"),
        ("BasslineBen", 30, "song of the month"),
        ("CirrusFan", 25, "cloud of the day, ten days running"),
        ("TeaAndToast", 20, "for tidying the documents library"),
        (DEMO, 25, "a welcome gift for everyone trying the board"),
        ("Puddlejumper", 10, "first picture posted"),
        ("RetroRalph", 15, "for the modem manual"),
    ];
    let mut n = 0;
    for (who, amount, why) in grants {
        let p = d.index(who);
        let after = d.people[p].joined_at + 3 * 86_400;
        let Some(t) = d.next_moment(0, after.max(d.now - 120 * 86_400)) else {
            continue;
        };
        if t >= d.now {
            continue;
        }
        sqlx::query(
            "INSERT INTO credit_ledger (user_id, at, amount, kind, reason) VALUES (?, ?, ?, 'grant', ?)",
        )
        .bind(d.people[p].id)
        .bind(t)
        .bind(amount)
        .bind(why)
        .execute(&d.db)
        .await
        .map_err(db)?;
        let text = format!(
            "gave {} to {} ({why}) {BY_ADMIN}",
            credits(amount),
            d.people[p].name()
        );
        d.note(t, Kind::Credit, Some(d.people[p].id), None, text);
        n += 1;
    }
    d.count("credit grants", n);
    Ok(())
}

/// One VIP's membership ends in a few days, and the board moves lapsed
/// accounts back to `new member`.
async fn last_day(d: &mut Demo) -> R<()> {
    let p = d.index("SynthSister");
    let end = d.today + 7 * 86_400;
    d.store.set_expires(d.people[p].id, Some(end)).await.map_err(st)?;
    d.store
        .set_setting(thea_server::session::EXPIRED, "\"new member\"")
        .await
        .map_err(st)?;
    let t = d.next_moment(0, d.now - 30 * 86_400).unwrap_or(d.now - 86_400);
    let last = ymd(end - 86_400);
    let id = d.people[p].id;
    d.note(
        t,
        Kind::Setting,
        Some(id),
        None,
        format!("last day: works through {last} {BY_ADMIN}"),
    );
    d.note(
        d.start + 7200,
        Kind::Setting,
        None,
        None,
        format!("expired accounts: new member {BY_ADMIN}"),
    );
    d.count("accounts with a last day", 1);
    Ok(())
}

/// Letters between members: sealed, so nothing of them can be made up,
/// but the log says who wrote to whom.
fn mail_log(d: &mut Demo) {
    let mut rng = d.rng.fork("mail");
    let not = [d.index(ADMIN), d.index(DEMO)];
    for _ in 0..90 {
        let Some((p, t)) = d.someone_on(None, &not, d.start, d.now - 60) else {
            continue;
        };
        let mut skip = not.to_vec();
        skip.push(p);
        let q = d.someone(None, &skip);
        let mut to = vec![d.people[q].name()];
        if rng.chance(0.1) {
            skip.push(q);
            let r = d.someone(None, &skip);
            to.push(d.people[r].name());
        }
        let text = format!("to {}", to.join(", "));
        d.note_on(t, Kind::MailSent, p, None, text);
    }
}

/// FNV-1a as hex, as the poll add-on names a poll.
pub fn fingerprint(text: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// The sample add-ons on, granted, and with a history in their own notes.
async fn addons(d: &mut Demo) -> R<()> {
    let mut rng = d.rng.fork("addons");
    let at = d
        .next_moment(0, d.now - 75 * 86_400)
        .unwrap_or(d.now - 75 * 86_400);
    let mut on = 0;
    for name in ["trivia", "poll", "tricks", "daily_code", "greeter", "go_words"] {
        if d.store.addon(name).await.map_err(st)?.is_none() {
            eprintln!(
                "thea-demo: the board has no {name} add-on (scripts/build-addons.sh makes the samples before `thea-admin init`): left out"
            );
            continue;
        }
        let caps = thea_server::addons::grant(&d.store, &d.config, name).await?;
        if !caps.is_empty() {
            let list: Vec<&str> = caps.iter().map(|c| c.name()).collect();
            d.note(
                at,
                Kind::Addon,
                None,
                None,
                format!("granted the add-on {name}: {} {BY_ADMIN}", list.join(", ")),
            );
        }
        let poll = [
            ("question", "Which cloud is the best cloud?"),
            (
                "answers",
                "Cumulus | Cirrus | Lenticular | Cumulonimbus | Fog counts too",
            ),
        ];
        let go = [(
            "words",
            "home=main; home.com=main; cloud9.com=main; forums=forums; files=files; mail=mail; chat=chat; \
             online=whos_online; who=whos_online; games=games; daily=daily_code; code=daily_code; \
             settings=settings; bye=sign_out",
        )];
        let settings: &[(&str, &str)] = match name {
            "poll" => &poll,
            "go_words" => &go,
            _ => &[],
        };
        for &(key, value) in settings {
            let v = thea_server::addons::set_setting(&d.store, &d.config, name, key, value).await?;
            d.note(
                at + 30,
                Kind::Addon,
                None,
                None,
                format!("the add-on {name}'s setting {key} is {v:?} {BY_ADMIN}"),
            );
        }
        d.store.set_addon_enabled(name, true).await.map_err(st)?;
        d.note(
            at + 60,
            Kind::Addon,
            None,
            None,
            format!("the add-on {name} is on {BY_ADMIN}"),
        );
        on += 1;
    }
    d.count("add-ons on", on);
    // Votes in the poll, kept as the poll keeps them.
    if d.store.addon("poll").await.map_err(st)?.is_some() {
        let settings = d.store.addon_settings("poll").await.map_err(st)?;
        let question = settings
            .get("question")
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        let answers: Vec<String> = settings
            .get("answers")
            .map(|s| {
                s.split('|')
                    .map(|a| a.trim().to_string())
                    .filter(|a| !a.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        if !question.is_empty() && answers.len() >= 2 {
            let id = fingerprint(&format!("{question}\n{}", answers.join("\n")));
            let leaning = [5.0, 3.0, 4.0, 2.0, 1.5, 1.0, 1.0, 1.0];
            let mut counts = vec![0i64; answers.len()];
            let mut voters = 0;
            for p in 0..d.people.len() {
                if !d.people[p].active() || p == d.index(DEMO) || !rng.chance(0.75) {
                    continue;
                }
                let i = rng.weighted(&leaning[..answers.len()]);
                d.store
                    .set_addon_note(
                        "poll",
                        Some(d.people[p].id),
                        &format!("voted:{id}"),
                        &i.to_string(),
                    )
                    .await
                    .map_err(st)?;
                counts[i] += 1;
                voters += 1;
            }
            for (i, c) in counts.iter().enumerate() {
                d.store
                    .set_addon_note("poll", None, &format!("{id}:{i}"), &c.to_string())
                    .await
                    .map_err(st)?;
            }
            d.count("poll votes", voters);
        }
    }
    // Trivia games played: points and wins, and the winners' prizes.
    if d.store.addon("trivia").await.map_err(st)?.is_some() {
        let prize: i64 = d
            .store
            .addon_settings("trivia")
            .await
            .map_err(st)?
            .get("prize")
            .and_then(|v| v.parse().ok())
            .unwrap_or(10);
        let mut points = std::collections::HashMap::<usize, i64>::new();
        let mut wins = std::collections::HashMap::<usize, i64>::new();
        let mut games = 0;
        for g in 0..34 {
            let around = at + 3600 + g * ((d.now - at - 86_400) / 34);
            let Some((first, t)) = d.someone_on(None, &[], around, around + 3 * 86_400) else {
                continue;
            };
            let mut players = vec![first];
            for p in 0..d.people.len() {
                if p != first
                    && d.people[p].active()
                    && players.len() < 6
                    && d.people[p].visits.iter().any(|(s, e)| *s <= t && t + 300 <= *e)
                {
                    players.push(p);
                }
            }
            if players.len() < 2 {
                let extra = d.someone(None, &players);
                players.push(extra);
            }
            let scores: Vec<i64> = players
                .iter()
                .map(|_| rng.range(0, 5) * rng.range(60, 100))
                .collect();
            let best = scores.iter().copied().max().unwrap_or(0);
            for (k, p) in players.iter().enumerate() {
                *points.entry(*p).or_default() += scores[k];
            }
            if best > 0 && prize > 0 {
                let w = players[scores.iter().position(|s| *s == best).unwrap_or(0)];
                *wins.entry(w).or_default() += 1;
                let why = "Trivia: won a game of trivia";
                sqlx::query("INSERT INTO credit_ledger (user_id, at, amount, kind, reason) VALUES (?, ?, ?, 'addon', ?)")
                    .bind(d.people[w].id)
                    .bind(t + 400)
                    .bind(prize)
                    .bind(why)
                    .execute(&d.db)
                    .await
                    .map_err(db)?;
                d.note(
                    t + 400,
                    Kind::Credit,
                    Some(d.people[w].id),
                    None,
                    format!("{prize:+} credits from {why}"),
                );
            }
            games += 1;
        }
        for (p, n) in &points {
            d.store
                .set_addon_note("trivia", Some(d.people[*p].id), "points", &n.to_string())
                .await
                .map_err(st)?;
        }
        for (p, n) in &wins {
            d.store
                .set_addon_note("trivia", Some(d.people[*p].id), "wins", &n.to_string())
                .await
                .map_err(st)?;
        }
        d.count("trivia games played", games);
        d.count("trivia players", points.len() as i64);
    }
    Ok(())
}

/// The news, the house rules and a pocket cloud atlas, for Cloud Nine.
fn documents(d: &mut Demo) -> R<()> {
    let mut rng = d.rng.fork("documents");
    let dir = d.config.path(&d.config.paths.documents);
    let day = |ago: i64| spoken_day(d.now - ago * 86_400);
    let mut w = Words { rng: &mut rng };
    let news = format!(
        "# News from {{bbs.name}}\n\n\
         *{{bbs.users:thousands}} members and counting. Thank you for looking up with us.*\n\n\
         ## {}: a poll and a game night\n\n\
         The **Games corner** has a poll (which cloud is the best cloud?), **Trivia** most Friday evenings, \
         **Five Tricks** for a pot of credits, and **Daily Code**, a new lock to open every day. \
         The winner of each game gets credits. {}\n\n\
         ## {}: new songs in the Music Lounge\n\n\
         The **Songs** library under the Music Lounge plays right in your terminal: press **Play all** and get on with your day. \
         Give the ones you like some stars. {}\n\n\
         ## {}: Cloud pictures\n\n\
         The **Cloud pictures** library under the Pixel Gallery opens as a gallery. Uploads wait for a quick look \
         from the admin before everyone sees them. {}\n\n\
         ## {}: we're open\n\n\
         Welcome to {{bbs.name}}! Say hello in **General chat**, drop into the **Lobby**, and read the house rules. \
         {}\n\n\
         > Keep your head in the clouds and your feet on the forum.\n",
        day(9),
        w.sentence(Topic::General),
        day(34),
        w.sentence(Topic::Music),
        day(71),
        w.sentence(Topic::Pixels),
        day(crate::HISTORY_DAYS - 1),
        w.sentence(Topic::Skies),
    );
    let rules = "# House rules of {bbs.name}\n\n\
         *Short, so you will read them. Clouds are optional; kindness is not.*\n\n\
         1. **Be kind.** Disagree with ideas, not people.\n\
         2. **Stay roughly on topic.** Clouds in Cloud Watching, songs in the Music Lounge, trades in the Swap Meet.\n\
         3. **No adverts,** spam or chain letters. Swapping with members is fine; selling to everyone isn't.\n\
         4. **Share only what you may share.** Your own pictures and songs, or ones you have the right to pass on.\n\
         5. **One account each.** The Visitor account is for trying the board: please leave it as you found it.\n\
         6. **Keep private things private.** Private mail and private chat are locked so only the people in them can read them; please don't copy them anywhere public.\n\
         7. **The admin's word is final,** and the co-admins help keep the forums tidy.\n\n\
         **What the admin can see:** which files you download, which pictures you view, which videos you watch and which songs you play, and when. \
         Not what is in your private mail or private chats: those stay locked.\n\n\
         **Reporting:** if a profile looks wrong, open it in Search and choose **Report…**. Three reports hide it until the admin has looked.\n\n\
         **Leaving:** ask the admin to close your account. Your posts and uploads stay, shown as by a former member, unless you ask for your data to be erased too.\n\n\
         > A board is only as friendly as the people who visit it.\n\n\
         *{bbs.admin}, for {bbs.name}*\n"
        .to_string();
    let mut atlas = String::from(
        "# A pocket cloud atlas\n\n*What the members of {bbs.name} look for when they look up.*\n\n",
    );
    for (name, line) in [
        ("Cumulus", "The fair-weather puffs everyone draws as a child."),
        ("Cirrus", "High, thin and wispy: ice crystals combed by the wind."),
        ("Stratus", "A gray blanket, low and even. Good for tea."),
        ("Altocumulus", "Rows of small puffs halfway up: a mackerel sky."),
        (
            "Cumulonimbus",
            "The towering thunderstorm cloud with its anvil top.",
        ),
        (
            "Lenticular",
            "Smooth lenses over mountains, often mistaken for saucers.",
        ),
        (
            "Mammatus",
            "Pouches hanging under a storm's anvil, best after the storm.",
        ),
    ] {
        let more = Words { rng: &mut rng }.paragraph(Topic::Skies, 2);
        atlas.push_str(&format!("## {name}\n\n**{line}** {more}\n\n"));
    }
    atlas.push_str("| Cloud | Height | Brings |\n|---|---|---|\n| Cumulus | low | sunshine |\n| Cirrus | high | a change |\n| Cumulonimbus | all of it | thunder |\n");
    let work = d.config.dir.join(".thea-demo-docs");
    std::fs::create_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    let mut n = 0;
    for (name, md) in [("announcements", news), ("rules", rules), ("cloud-atlas", atlas)] {
        let file = work.join(format!("{name}.md"));
        std::fs::write(&file, md).map_err(|e| format!("{}: {e}", file.display()))?;
        thea_server::documents::import(&dir, &file, name, true)?;
        n += 1;
    }
    let _ = std::fs::remove_dir_all(&work);
    d.count("documents written", n);
    Ok(())
}

/// The starter bookmarks (D-118), and a copy for every member made
/// before them, so Visitor's sidebar shows something from the start.
async fn bookmarks(d: &mut Demo) -> R<()> {
    let store = &d.store;
    let forum = |name: &'static str| async move {
        let f = store.forum_by_name(name).await.map_err(st)?;
        f.map(|f| f.id.to_string()).ok_or(format!("no forum {name}"))
    };
    let library = |name: &'static str| async move {
        let l = store.library_by_name(name).await.map_err(st)?;
        l.map(|l| l.id.to_string()).ok_or(format!("no library {name}"))
    };
    let favorites = store.add_category(None, "Favorites").await.map_err(st)?;
    let reading = store.add_category(None, "Read and listen").await.map_err(st)?;
    let marks = [
        (favorites, "screen", "games".to_string(), "Games corner"),
        (favorites, "screen", "daily_code".to_string(), "Daily Code"),
        (favorites, "chat", "lobby".to_string(), "Lobby"),
        (favorites, "forum", forum("main").await?, "General chat"),
        (reading, "document", "announcements".to_string(), "News"),
        (reading, "document", "rules".to_string(), "House rules"),
        (reading, "document", "cloud-atlas".to_string(), "Cloud atlas"),
        (reading, "library", library("songs").await?, "Songs"),
        (reading, "library", library("gallery").await?, "Cloud pictures"),
    ];
    for (category, kind, target, label) in &marks {
        store
            .add_bookmark(None, Some(*category), kind, target, label)
            .await
            .map_err(st)?;
    }
    let ids: Vec<i64> = d.people.iter().map(|p| p.id).collect();
    for id in &ids {
        d.store.copy_bookmarks(None, Some(*id)).await.map_err(st)?;
    }
    d.count("starter bookmarks", marks.len() as i64);
    Ok(())
}

/// The nightly jobs' runs in the log for the last weeks, and their last
/// run where `job list` shows it. Only the two that always have something
/// harmless to say: the backup job's runs would name files that aren't
/// there.
async fn jobs(d: &mut Demo) -> R<()> {
    for (name, text) in [
        ("activity-log", "Nothing older than 200 days."),
        ("time-records", "Nothing to fold."),
    ] {
        let Some(job) = thea_server::scheduler::JOBS.iter().find(|j| j.name == name) else {
            continue;
        };
        let (today, minute) = (d.today, i64::from(job.first.minute));
        let at = |ago: i64| today - ago * 86_400 + minute * 60;
        let mut last = None;
        for ago in 0..45 {
            let t = at(ago);
            if t < d.now - 60 {
                d.note(t, Kind::Job, None, None, format!("{}: {text}", job.title));
                last = last.max(Some(t));
            }
        }
        sqlx::query(
            "INSERT OR IGNORE INTO jobs (name, every, minute, day, since, last_run, last_ok, last_text)
             VALUES (?, ?, ?, ?, ?, ?, 1, ?)",
        )
        .bind(name)
        .bind(job.first.every.name())
        .bind(i64::from(job.first.minute))
        .bind(i64::from(job.first.day))
        .bind(d.start)
        .bind(last)
        .bind(text)
        .execute(&d.db)
        .await
        .map_err(db)?;
    }
    Ok(())
}

/// The name members know the admin by: the admin's username.
fn admin_name(d: &mut Demo) -> R<()> {
    let path = d.config.dir.join("thea-server.toml");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let changed = text.replacen("admin = \"Admin\"", &format!("admin = \"{ADMIN}\""), 1);
    if changed != text {
        std::fs::write(&path, changed).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days() {
        assert_eq!(ymd(0), "1970-01-01");
        assert_eq!(ymd(951_782_400), "2000-02-29");
        assert_eq!(ymd(1_798_675_200), "2026-12-31");
        assert_eq!(spoken_day(951_782_400), "February 29");
    }

    #[test]
    fn the_poll_names_polls_the_same_way() {
        // As addons/poll does: FNV-1a over the question and answers.
        assert_eq!(fingerprint(""), "cbf29ce484222325");
        assert_ne!(fingerprint("a\nb"), fingerprint("a\nc"));
    }
}
