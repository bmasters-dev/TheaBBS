//! The Members page's work: the list, one member in full, and what the
//! admin does to an account. Each change is an activity-log entry marked
//! as done with thea-conf.

use crate::board::Board;
use thea_server::activity::Kind;
use thea_server::facts;
use thea_store::credits::Source;
use thea_store::{Apply, Member, User};

/// One allowance of a member, in words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Allowance {
    pub resource: String,
    pub period: String,
    pub allowed: String,
    /// Used and left, for the periods counted between calls.
    pub used: Option<(String, String)>,
}

/// A member in full, for the page.
#[derive(Debug, Clone)]
pub struct Detail {
    pub user: User,
    pub credits: i64,
    /// Their own flags (the rest come from the template or everyone).
    pub own_flags: Vec<String>,
    pub allowances: Vec<Allowance>,
    /// When the account ends, in words.
    pub expires: Option<String>,
    pub last_visit: Option<String>,
}

fn words(e: thea_store::StoreError) -> String {
    e.to_string()
}

fn time_zone(board: &Board, user_tz: Option<&str>) -> jiff::tz::TimeZone {
    let board_tz = facts::json_string(
        board
            .run(board.store.setting(facts::TIME_ZONE))
            .ok()
            .flatten()
            .as_deref(),
    );
    facts::time_zone(user_tz, board_tz.as_deref())
}

/// Members whose handle or name contains `search`.
pub fn list(board: &Board, search: &str) -> Result<Vec<Member>, String> {
    board.run(board.store.members(search)).map_err(words)
}

/// One member in full.
pub fn detail(board: &Board, id: i64) -> Result<Detail, String> {
    let store = &board.store;
    let user = board
        .run(store.user(id))
        .map_err(words)?
        .ok_or("that member is no longer on the board")?;
    let tz = time_zone(board, user.time_zone.as_deref());
    let now = thea_store::now();
    let starts = facts::period_starts(now, &tz, now);
    let mut allowances = Vec::new();
    for a in board.run(store.allowances(id)).map_err(words)? {
        let Some(amount) = a.amount else { continue };
        let say = |n| thea_server::amounts::words(&a.resource, Some(n));
        let n = thea_store::templates::PERIODS
            .iter()
            .position(|p| *p == a.period)
            .filter(|n| *n > 0 && !a.resource.starts_with("ratio"));
        let used = n.map(|n| {
            let u = board.run(facts::usage_since(store, id, starts[n]));
            let u = facts::used_of(&u, &a.resource);
            (say(u), say((amount - u).max(0)))
        });
        allowances.push(Allowance {
            resource: a.resource.clone(),
            period: a.period.clone(),
            allowed: say(amount),
            used,
        });
    }
    let when = |t: i64| thea_server::live::when(t, &tz);
    Ok(Detail {
        credits: board.run(store.balance(id)).map_err(words)?,
        own_flags: board.run(store.own_flags(id)).map_err(words)?,
        allowances,
        expires: user.expires_at.map(|e| {
            if e <= now {
                format!("expired {}", when(e))
            } else {
                format!("ends {}", when(e))
            }
        }),
        last_visit: user.last_visit_at.map(when),
        user,
    })
}

/// Writes an activity entry for a change made here.
fn note(board: &Board, kind: Kind, user: Option<i64>, text: String) {
    board.note(kind, user, text);
}

/// Approves a waiting member; what it did, in words.
pub fn approve(board: &Board, id: i64) -> Result<String, String> {
    let u = detail(board, id)?.user;
    let Some(a) = board.run(thea_server::join::approve(&board.store, &u))? else {
        return Ok(format!("{} was already approved.", u.username));
    };
    note(
        board,
        Kind::Approved,
        Some(id),
        format!("{} approved, now on {}", u.username, a.template),
    );
    let mut said = format!("Approved {}: they are now on {}.", u.username, a.template);
    if a.credits > 0 {
        said += &format!(
            " They start with {}.",
            thea_server::words::count(a.credits, "credit", "credits")
        );
    }
    Ok(said)
}

/// Puts a member back in the waiting room.
pub fn wait(board: &Board, id: i64) -> Result<String, String> {
    let u = detail(board, id)?.user;
    board
        .run(board.store.set_awaiting_approval(id, true))
        .map_err(words)?;
    note(
        board,
        Kind::Setting,
        Some(id),
        format!("{} back in the waiting room", u.username),
    );
    Ok(format!(
        "{} is back in the waiting room until approved.",
        u.username
    ))
}

/// Sets a temporary password: the member picks their own at next sign-in.
pub fn temporary_password(board: &Board, id: i64, password: &str) -> Result<String, String> {
    let u = detail(board, id)?.user;
    board
        .run(board.store.set_password(id, password, true))
        .map_err(words)?;
    note(
        board,
        Kind::Setting,
        Some(id),
        format!("temporary password for {}", u.username),
    );
    Ok(format!(
        "{} must choose a new password at their next sign-in.",
        u.username
    ))
}

/// Turns two-step sign-in off for a member who lost their device.
pub fn two_step_off(board: &Board, id: i64) -> Result<String, String> {
    let u = detail(board, id)?.user;
    board.run(board.store.set_totp_secret(id, None)).map_err(words)?;
    note(
        board,
        Kind::Setting,
        Some(id),
        format!("two-step sign-in off for {}", u.username),
    );
    Ok(format!(
        "Two-step sign-in is off for {}: the password alone logs them in.",
        u.username
    ))
}

/// Puts a member on a template, exactly or as a minimum.
pub fn set_template(board: &Board, id: i64, template: &str, minimum: bool) -> Result<String, String> {
    let u = detail(board, id)?.user;
    let t = board
        .run(board.store.template(template))
        .map_err(words)?
        .ok_or_else(|| format!("there is no template {template:?}"))?;
    let how = if minimum { Apply::Minimum } else { Apply::Absolute };
    board
        .run(board.store.apply_template(id, t.id, how))
        .map_err(words)?;
    note(
        board,
        Kind::Setting,
        Some(id),
        format!("{} put on {}", u.username, t.name),
    );
    Ok(if minimum {
        format!("{} has at least what {} gives.", u.username, t.name)
    } else {
        format!("{} is now on {}.", u.username, t.name)
    })
}

/// Gives (or, below 0, takes) credits.
pub fn credits(board: &Board, id: i64, amount: i64, reason: &str) -> Result<String, String> {
    let u = detail(board, id)?.user;
    let reason = if reason.trim().is_empty() {
        "from the admin"
    } else {
        reason.trim()
    };
    let before = board.run(board.store.balance(id)).map_err(words)?;
    let now = board
        .run(board.store.add_credits(id, amount, Source::Grant, reason))
        .map_err(words)?;
    let text = if amount >= 0 {
        format!(
            "gave {} to {} ({reason})",
            thea_server::words::count(amount, "credit", "credits"),
            u.username
        )
    } else {
        format!(
            "took {} from {} ({reason})",
            // A balance never goes below nothing: what was really taken.
            thea_server::words::count(before - now, "credit", "credits"),
            u.username
        )
    };
    note(board, Kind::Credit, Some(id), text);
    if amount < 0 && before - now < -amount {
        return Ok(format!(
            "{} had only {}: that much was taken. They now have 0.",
            u.username,
            thea_server::words::count(before, "credit", "credits")
        ));
    }
    Ok(format!(
        "{} now has {}.",
        u.username,
        thea_server::words::count(now, "credit", "credits")
    ))
}

/// Sets the account's last day (`2027-06-30`, or `never`).
pub fn set_last_day(board: &Board, id: i64, text: &str) -> Result<String, String> {
    let u = detail(board, id)?.user;
    let at = facts::last_day(text, &time_zone(board, None))?;
    board.run(board.store.set_expires(id, at)).map_err(words)?;
    let what = match at {
        None => "never expires".to_string(),
        Some(_) => format!("works through {}", text.trim()),
    };
    // Filed under the member, who is named there already (A27).
    note(board, Kind::Setting, Some(id), format!("last day: {what}"));
    let warn = board.run(thea_server::expiry::last_day_note(&board.store, id, at));
    Ok(match warn {
        Some(n) => format!("{} {what}. {n}", u.username),
        None => format!("{} {what}.", u.username),
    })
}

/// Sets the flags the member holds themselves (`vip, beta`; empty for
/// none). Flags from their template or for everyone are not touched.
pub fn set_own_flags(board: &Board, id: i64, text: &str) -> Result<String, String> {
    let u = detail(board, id)?.user;
    let want = crate::templates::flag_words(text)?;
    let had = board.run(board.store.own_flags(id)).map_err(words)?;
    let mut changes = Vec::new();
    for f in &want {
        if !had.contains(f) {
            board.run(board.store.add_flag(id, f)).map_err(words)?;
            changes.push(format!("+{f}"));
        }
    }
    for f in &had {
        if !want.contains(f) {
            board.run(board.store.remove_flag(id, f)).map_err(words)?;
            changes.push(format!("-{f}"));
        }
    }
    if changes.is_empty() {
        return Ok(format!("{}'s flags are as they were.", u.username));
    }
    note(
        board,
        Kind::Setting,
        Some(id),
        format!("{} flags {}", u.username, changes.join(" ")),
    );
    let mut said = format!(
        "{} holds: {}.",
        u.username,
        if want.is_empty() {
            "no flags of their own".to_string()
        } else {
            want.join(", ")
        }
    );
    said += &crate::templates::undefined_note(board, &want);
    if !text.contains(',') && text.split_whitespace().count() > 1 {
        // "NoSuch Flag" is two flags (the guide test's A28).
        said += " (A space separates flags, as a comma does.)";
    }
    Ok(said)
}

/// The templates a member can be put on, by name.
pub fn templates(board: &Board) -> Vec<String> {
    board
        .run(board.store.templates())
        .map(|ts| ts.into_iter().map(|t| t.name).collect())
        .unwrap_or_default()
}

/// Removes a member (#62, accounts.md §8): `erase` also deletes what they
/// wrote, for a request to erase their data. What it did, in words.
/// Whether the member can be removed at all: an error for the board's
/// only admin, said before asking how.
pub fn removable(board: &Board, id: i64) -> Result<(), String> {
    board.run(thea_server::removal::check(&board.store, id))
}

pub fn remove(board: &Board, id: i64, erase: bool) -> Result<String, String> {
    use thea_server::removal::{self, How};
    let config = board.config()?;
    let how = if erase { How::Erase } else { How::Remove };
    let r = board.run(removal::remove(&board.store, &config, id, how))?;
    note(board, Kind::Setting, None, r.log);
    Ok(r.text)
}

/// The names of the files `id` uploaded, which erasing deletes.
pub fn upload_names(board: &Board, id: i64) -> Vec<String> {
    let ids = board.run(board.store.uploads_by(id)).unwrap_or_default();
    ids.into_iter()
        .filter_map(|f| board.run(board.store.file(f)).ok().flatten())
        .map(|f| f.name)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh() -> (tempfile::TempDir, Board) {
        let d = tempfile::tempdir().expect("dir");
        std::fs::write(
            d.path().join("thea-server.toml"),
            thea_server::config::template("Castle BBS"),
        )
        .expect("write");
        let b = Board::open(d.path()).expect("open");
        b.run(thea_server::starter::seed(&b.store)).expect("seed");
        (d, b)
    }

    #[test]
    fn find_show_and_change_a_member() {
        let (_d, b) = fresh();
        let ann = b
            .run(b.store.create_user("Ann", "a good password", false))
            .expect("ann");
        b.run(b.store.create_user("Bob", "a good password", false))
            .expect("bob");
        let all = list(&b, "").expect("list");
        assert_eq!(
            all.iter().map(|m| m.username.as_str()).collect::<Vec<_>>(),
            ["Ann", "Bob"]
        );
        assert_eq!(list(&b, "an").expect("search").len(), 1);

        b.run(b.store.set_awaiting_approval(ann.id, true)).expect("wait");
        let said = approve(&b, ann.id).expect("approve");
        assert!(said.starts_with("Approved Ann: they are now on"), "{said}");
        assert!(approve(&b, ann.id).expect("again").contains("already approved"));
        // Back to the waiting room and approved again: what she had stays (C9).
        set_own_flags(&b, ann.id, "beta").expect("flags");
        let had = detail(&b, ann.id).expect("detail").user.template;
        wait(&b, ann.id).expect("wait");
        approve(&b, ann.id).expect("approve again");
        assert_eq!(detail(&b, ann.id).expect("detail").user.template, had);
        assert_eq!(b.run(b.store.own_flags(ann.id)).expect("own"), ["beta"]);

        assert_eq!(
            credits(&b, ann.id, 40, "").expect("give"),
            "Ann now has 40 credits."
        );
        assert_eq!(
            credits(&b, ann.id, -100, "oops").expect("take"),
            "Ann had only 40 credits: that much was taken. They now have 0."
        );
        assert!(
            set_last_day(&b, ann.id, "2031-01-31")
                .expect("end")
                .contains("works through 2031-01-31")
        );
        assert!(set_last_day(&b, ann.id, "soon").is_err());
        let d = detail(&b, ann.id).expect("detail");
        assert!(
            d.expires.as_deref().is_some_and(|e| e.starts_with("ends")),
            "{:?}",
            d.expires
        );

        let said = set_own_flags(&b, ann.id, "Beta, tester").expect("flags");
        assert!(said.starts_with("Ann holds: beta, tester."), "{said}");
        assert!(set_own_flags(&b, ann.id, "beta, 2nd").is_err());
        assert_eq!(
            b.run(b.store.own_flags(ann.id)).expect("own").len(),
            2,
            "a bad name changes nothing"
        );
        set_own_flags(&b, ann.id, "tester").expect("one goes");
        assert_eq!(b.run(b.store.own_flags(ann.id)).expect("own"), ["tester"]);

        let t = templates(&b);
        assert!(!t.is_empty());
        let said = set_template(&b, ann.id, &t[0], false).expect("template");
        assert!(said.contains("is now on"), "{said}");
        assert!(temporary_password(&b, ann.id, "short").is_err(), "too short");
        temporary_password(&b, ann.id, "a long temporary one").expect("password");

        let log = b
            .run(b.store.activity(&thea_store::activity::Filter::default()))
            .expect("log");
        assert!(
            log.iter()
                .all(|r| r.text.ends_with("(by the admin, with thea-conf)"))
        );
        assert!(log.len() >= 6, "{log:?}");
    }

    #[test]
    fn removing_a_member() {
        let (_d, b) = fresh();
        let sam = b
            .run(b.store.create_user("Sam", "a good password", true))
            .expect("sam");
        let ann = b
            .run(b.store.create_user("Ann", "a good password", false))
            .expect("ann");
        let e = remove(&b, sam.id, false).expect_err("only admin");
        assert!(e.contains("only admin"), "{e}");
        let said = remove(&b, ann.id, false).expect("remove");
        assert!(said.starts_with("Removed Ann."), "{said}");
        assert!(b.run(b.store.username_held("Ann")).expect("held"));
        let log = crate::activity::entries(&b, None, "", 1, 0).expect("log");
        assert!(log[0].text.starts_with("removed the member Ann"), "{:?}", log[0]);

        let bob = b
            .run(b.store.create_user("Bob", "a good password", false))
            .expect("bob");
        let said = remove(&b, bob.id, true).expect("erase");
        assert!(said.contains("erased what they wrote"), "{said}");
        let log = crate::activity::entries(&b, None, "", 1, 0).expect("log");
        assert!(
            !log[0].text.contains("Bob"),
            "no name for an erasure: {:?}",
            log[0]
        );
    }
}
