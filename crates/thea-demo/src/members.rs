//! Members: the board's templates, flags and profile fields, the
//! accounts with what they say about themselves, and six months of their
//! visits.

use crate::people::{self, ADMIN, NEW, REGULAR, Role, VIP};
use crate::words::{Topic, Words};
use crate::{Demo, Person, R, db, st};
use thea_store::activity::Kind;
use thea_store::profile::{Kind as FieldKind, ProfileField, ShownTo};
use thea_store::{Apply, FlagDefinition};

const MIB: i64 = 1024 * 1024;

/// The board-wide settings, templates, flags and profile fields.
pub async fn board_settings(d: &mut Demo) -> R<()> {
    let s = &d.store;
    // Half a year of log, so the board looks lived in from the start.
    s.set_activity_keep_days(200).await.map_err(st)?;
    for (name, description, screen_settable) in [
        ("coadmin", "Helps run the board: moderates the forums", false),
        ("beta_tester", "Tries new things on the board first", false),
    ] {
        s.define_flag(&FlagDefinition {
            name: name.into(),
            description: description.into(),
            granted_to_all: false,
            screen_settable,
        })
        .await
        .map_err(st)?;
    }
    // Co-admins moderate the forums too.
    s.set_permission(
        thea_store::permissions::Scope::System,
        "admin.forums",
        "admin or coadmin",
    )
    .await
    .map_err(st)?;
    if let Some(t) = s.template(NEW).await.map_err(st)? {
        s.set_template_start_balance(t.id, 20).await.map_err(st)?;
    }
    if s.template(REGULAR).await.map_err(st)?.is_none() {
        let t = s
            .create_template(
                REGULAR,
                "Members who have been around a while: more downloads, and the games corner",
            )
            .await
            .map_err(st)?;
        s.set_template_flags(t.id, &["games"]).await.map_err(st)?;
        for (resource, period, amount) in [
            ("download_bytes", "day", 500 * MIB),
            ("download_files", "day", 60),
            ("music_bytes", "day", 2048 * MIB),
            ("stream_bytes", "day", 4096 * MIB),
        ] {
            s.set_template_allowance(t.id, resource, period, Some(amount))
                .await
                .map_err(st)?;
        }
        s.set_template_start_balance(t.id, 50).await.map_err(st)?;
    }
    if s.template(VIP).await.map_err(st)?.is_none() {
        let t = s
            .create_template(VIP, "Friends of Cloud Nine: no limits, and uploads skip the wait")
            .await
            .map_err(st)?;
        s.set_template_flags(t.id, &["games", thea_server::files::TRUSTED])
            .await
            .map_err(st)?;
        s.set_template_start_balance(t.id, 200).await.map_err(st)?;
    }
    if s.profile_fields().await.map_err(st)?.is_empty() {
        let fields = [
            (
                "cloud",
                FieldKind::Choice,
                "Favorite cloud",
                "Which one makes you stop and look up?",
                ShownTo::Members,
            ),
            (
                "computer",
                FieldKind::Choice,
                "First computer",
                "",
                ShownTo::Members,
            ),
            (
                "since",
                FieldKind::Number,
                "On BBSes since",
                "The year you first dialed one, if you ever did.",
                ShownTo::Members,
            ),
            ("night_owl", FieldKind::YesNo, "Night owl", "", ShownTo::Members),
            ("website", FieldKind::Text, "Website", "", ShownTo::Members),
            (
                "more",
                FieldKind::Paragraph,
                "More about me",
                "Anything you like.",
                ShownTo::Members,
            ),
            (
                "birthday",
                FieldKind::Date,
                "Birthday",
                "Only the admin sees it.",
                ShownTo::Admins,
            ),
        ];
        for (key, kind, label, help, shown_to) in fields {
            let choices = match key {
                "cloud" => CLOUDS.iter().map(|c| c.to_string()).collect(),
                "computer" => COMPUTERS.iter().map(|c| c.to_string()).collect(),
                _ => Vec::new(),
            };
            s.add_profile_field(&ProfileField {
                key: key.into(),
                label: label.into(),
                kind,
                choices,
                help: help.into(),
                shown_to,
            })
            .await
            .map_err(st)?;
        }
    }
    Ok(())
}

const CLOUDS: [&str; 8] = [
    "Cumulus",
    "Cirrus",
    "Stratus",
    "Altocumulus",
    "Cumulonimbus",
    "Lenticular",
    "Mammatus",
    "Noctilucent",
];
const COMPUTERS: [&str; 9] = [
    "Commodore 64",
    "Amiga",
    "Atari ST",
    "ZX Spectrum",
    "Apple II",
    "IBM PC",
    "Macintosh",
    "Something newer",
    "My phone",
];

/// A password nobody needs: random, from the system.
fn random_password() -> R<String> {
    let mut b = [0u8; 18];
    getrandom::fill(&mut b).map_err(|e| format!("no random numbers: {e}"))?;
    const ALPHABET: &[u8] = b"abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    Ok(b.iter()
        .map(|x| char::from(ALPHABET[usize::from(*x) % ALPHABET.len()]))
        .collect())
}

/// Six months of visits for one member.
fn visits(d: &mut Demo, spec: &people::Spec) -> Vec<(i64, i64)> {
    let day0 = d.today;
    let mut out = Vec::new();
    let p = match spec.role {
        Role::Admin => 0.92,
        Role::Waiting => 0.0,
        Role::Hidden => 0.25,
        _ => (spec.weight * 0.22).clamp(0.04, 0.85),
    };
    for ago in (0..=spec.joined).rev() {
        let day = day0 - ago * 86_400;
        let first = ago == spec.joined;
        // The spammer gave up after a week; the waiting come back once.
        if spec.role == Role::Hidden && ago < spec.joined - 6 {
            break;
        }
        let n = if first || (spec.role == Role::Waiting && ago == 0 && spec.joined > 1) {
            1
        } else if d.rng.chance(p) {
            1 + usize::from(d.rng.chance(spec.weight * 0.12))
        } else {
            0
        };
        for _ in 0..n {
            // In the evening mostly, in the board's time.
            let hour = *d
                .rng
                .pick(&[8, 10, 12, 13, 15, 17, 18, 19, 19, 20, 20, 21, 21, 21, 22, 22, 23]);
            let start = day + hour * 3600 + d.rng.range(0, 3500);
            let minutes = (d.rng.range(6, 55) as f64 * (0.7 + spec.weight * 0.25)) as i64;
            let end = start + minutes * 60 + d.rng.range(0, 59);
            if end < d.now - 120 && out.last().is_none_or(|(_, e): &(i64, i64)| start > *e + 600) {
                out.push((start, end));
            }
        }
    }
    if out.is_empty() {
        let start = d.now - d.rng.range(3, 20) * 3600;
        out.push((start, start + 900));
    }
    out
}

/// Makes the members, oldest first.
pub async fn make(d: &mut Demo) -> R<()> {
    let roster = people::roster();
    let board_name = d.config.board.name.clone();
    let mut rng = d.rng.fork("members");
    let restricted = d
        .store
        .template(thea_server::starter::RESTRICTED)
        .await
        .map_err(st)?
        .ok_or("the board has no restricted template: was it made with thea-admin init?")?;
    for (n, spec) in roster.into_iter().enumerate() {
        let password = match spec.role {
            Role::Admin | Role::Demo => people::PASSWORD.to_string(),
            _ => random_password()?,
        };
        let admin = spec.role == Role::Admin;
        let u = d
            .store
            .create_user(spec.username, &password, admin)
            .await
            .map_err(|e| format!("making {}: {e}", spec.username))?;
        let visits = visits(d, &spec);
        let joined_at = visits[0].0 - 45;
        let address = format!(
            "{}.{}",
            rng.pick(&["198.51.100", "203.0.113", "192.0.2"]),
            rng.range(2, 250)
        );
        let s = &d.store;
        s.set_real_name(u.id, Some(spec.real_name)).await.map_err(st)?;
        s.set_profile(u.id, spec.location, spec.about).await.map_err(st)?;
        // Joining in approval mode: the restricted template until approved.
        if !admin {
            s.apply_template(u.id, restricted.id, Apply::Absolute)
                .await
                .map_err(st)?;
            s.set_awaiting_approval(u.id, true).await.map_err(st)?;
        }
        let person = Person {
            spec,
            id: u.id,
            joined_at,
            visits,
            address,
            has_picture: false,
        };
        let p = d.people.len();
        d.people.push(person);
        if admin {
            // The first admin's welcome topic, as `user create --admin` posts it.
            thea_server::starter::welcome(&d.store, u.id, &board_name)
                .await
                .map_err(st)?;
        } else {
            let text = format!(
                "{} joined from {} (approval)",
                d.people[p].name(),
                d.people[p].address
            );
            d.note_on(joined_at + 40, Kind::NewMember, p, None, text);
        }
        let person = d.people[p].clone();
        if !matches!(person.spec.role, Role::Admin | Role::Waiting) {
            let user = d.store.user(u.id).await.map_err(st)?.ok_or("a member vanished")?;
            let approved = thea_server::join::approve(&d.store, &user).await?;
            // The admin approves at their next visit after the join.
            let at = d
                .next_moment(0, joined_at)
                .unwrap_or(joined_at + 3600)
                .max(joined_at + 120);
            if let Some(a) = approved {
                d.note(
                    at,
                    Kind::Approved,
                    Some(u.id),
                    None,
                    format!("{} approved by {ADMIN}, now on {}", person.name(), a.template),
                );
            }
            sqlx::query("UPDATE credit_ledger SET at = ? WHERE user_id = ? AND kind = 'start'")
                .bind(at)
                .bind(u.id)
                .execute(&d.db)
                .await
                .map_err(db)?;
            let template = person.spec.template;
            if template != NEW && !template.is_empty() {
                let t = d
                    .store
                    .template(template)
                    .await
                    .map_err(st)?
                    .ok_or("a template vanished")?;
                d.store
                    .apply_template(u.id, t.id, Apply::Absolute)
                    .await
                    .map_err(st)?;
                // Moved up a template some weeks after joining.
                let later = (at + rng.range(10, 40) * 86_400).min(d.now - 86_400);
                let from = d.next_moment(0, later).unwrap_or(later);
                d.note(
                    from,
                    Kind::Setting,
                    Some(u.id),
                    None,
                    format!(
                        "put {} on {template} (by the admin, with thea-admin)",
                        person.name()
                    ),
                );
            }
        }
        for f in person.spec.flags {
            d.store.add_flag(u.id, f).await.map_err(st)?;
        }
        // A picture for most: from the media folder, else drawn here.
        if person.spec.role != Role::Waiting && (n % 5 != 3 || person.spec.role == Role::Hidden) {
            let bytes = crate::media::avatar(d.media.as_deref(), n + 1)
                .unwrap_or_else(|| crate::media::face(&mut rng));
            match thea_store::pictures::prepare(&bytes) {
                Ok((big, small)) => {
                    d.store.set_picture(u.id, &big, &small).await.map_err(st)?;
                    d.people[p].has_picture = true;
                }
                Err(e) => eprintln!("thea-demo: {}'s picture: {e}", person.name()),
            }
        }
        // Profile fields, filled in by most.
        if person.spec.role != Role::Waiting && rng.chance(0.85) {
            let mut values = vec![
                ("cloud".to_string(), rng.pick(&CLOUDS).to_string()),
                ("computer".to_string(), rng.pick(&COMPUTERS).to_string()),
            ];
            if rng.chance(0.7) {
                values.push(("since".into(), rng.range(1984, 2024).to_string()));
            }
            values.push((
                "night_owl".into(),
                if rng.chance(0.5) { "yes" } else { "no" }.into(),
            ));
            if rng.chance(0.3) {
                let site = person.name().to_lowercase().replace(['_', ' '], "");
                values.push(("website".into(), format!("https://{site}.example.net")));
            }
            if rng.chance(0.5) {
                let more = Words { rng: &mut rng }.paragraph(person.spec.likes, 3);
                values.push(("more".into(), more.chars().take(900).collect()));
            }
            if rng.chance(0.6) {
                let birthday = format!(
                    "{}-{:02}-{:02}",
                    rng.range(1950, 2004),
                    rng.range(1, 12),
                    rng.range(1, 28)
                );
                values.push(("birthday".into(), birthday));
            }
            d.store.set_profile_values(u.id, &values).await.map_err(st)?;
        }
        sqlx::query("UPDATE users SET created_at = ? WHERE id = ?")
            .bind(joined_at)
            .bind(u.id)
            .execute(&d.db)
            .await
            .map_err(db)?;
        if d.people[p].has_picture {
            sqlx::query("UPDATE user_pictures SET changed_at = ? WHERE user_id = ?")
                .bind(joined_at + 600)
                .bind(u.id)
                .execute(&d.db)
                .await
                .map_err(db)?;
        }
    }
    // Pictures in the log, the first time on.
    for p in 0..d.people.len() {
        if d.people[p].has_picture {
            let at = d.people[p].visits[0].0 + 600;
            d.note_on(at, Kind::Picture, p, None, "has a new picture");
        }
    }
    // Members' own changes now and then.
    for p in 0..d.people.len() {
        if d.people[p].active() && rng.chance(0.25) {
            let after = d.people[p].joined_at + 86_400;
            if let Some(t) = d.moment(p, after, d.now) {
                d.note_on(t, Kind::Setting, p, None, "changed their password");
            }
        }
    }
    let n = d.people.len() as i64;
    d.count("members", n);
    Ok(())
}

/// After everything: visits, sign-ins and time on the board, from the
/// visits made up for each member.
pub async fn finish(d: &mut Demo) -> R<()> {
    let mut rng = d.rng.fork("visits");
    let mut tx = d.db.begin().await.map_err(db)?;
    let mut rows = Vec::new();
    for (p, person) in d.people.iter().enumerate() {
        for &(s, e) in &person.visits {
            rows.push((s, e, p));
        }
        sqlx::query("UPDATE users SET visits = ?, first_visit_at = ?, last_visit_at = ? WHERE id = ?")
            .bind(person.visits.len() as i64)
            .bind(person.visits.first().map(|v| v.0))
            .bind(person.visits.last().map(|v| v.0))
            .bind(person.id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
    }
    rows.sort();
    let visits = rows.len() as i64;
    for &(s, e, p) in &rows {
        let person = &d.people[p];
        sqlx::query("INSERT INTO sign_in_attempts (at, user_id, address, ok) VALUES (?, ?, ?, 1)")
            .bind(s)
            .bind(person.id)
            .bind(&person.address)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("INSERT INTO time_used (user_id, at, seconds) VALUES (?, ?, ?)")
            .bind(person.id)
            .bind(e)
            .bind(e - s)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
    }
    tx.commit().await.map_err(db)?;
    for (s, e, p) in rows {
        let from = format!("from {}", d.people[p].address);
        d.note_on(s, Kind::SignIn, p, None, from);
        if rng.chance(0.04) {
            d.note_on(
                e,
                Kind::LostConnection,
                p,
                None,
                "the line dropped and they did not come back",
            );
        } else {
            d.note_on(e, Kind::SignOut, p, None, "signed out");
        }
    }
    // Now and then someone mistypes a password.
    for _ in 0..14 {
        let p = d.someone(None, &[]);
        let Some(t) = d.moment(p, d.start, d.now) else {
            continue;
        };
        let text = format!(
            "as \"{}\" from {}: wrong username or password",
            d.people[p].name(),
            d.people[p].address
        );
        d.note(t - 40, Kind::BadSignIn, None, None, text);
    }
    d.count("visits", visits);
    Ok(())
}

/// A topic a member would chat about: their favorite, or anything.
pub fn talk(rng: &mut crate::rng::Rng, likes: Topic) -> Topic {
    if rng.chance(0.6) {
        likes
    } else {
        *rng.pick(&Topic::ALL)
    }
}
