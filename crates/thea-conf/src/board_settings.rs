//! The Board page's work: the settings kept in the database (joining,
//! guests, access, time zone, paging hours, two-step rules, end dates,
//! reserved handles), read and changed as the admin tool does. Each
//! change is an activity-log entry marked as done with thea-conf.

use crate::board::Board;
use thea_server::activity::{Entry, Kind};
use thea_server::facts::{self, TIME_ZONE};
use thea_server::join::{self, JoinMode};
use thea_server::live::{CHAT_HOURS, ChatHours};
use thea_server::twostep::{self, Required};

/// What the expired-accounts setting says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expired {
    Keep,
    Refuse,
    Template(String),
}

/// The board's settings as they stand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Current {
    /// The walled garden (D-84): while on, joining and guests are off
    /// whatever their own settings say.
    pub walled_garden: bool,
    pub join: JoinMode,
    pub guests: bool,
    pub hide_locked: bool,
    pub two_step: Required,
    pub local_only: bool,
    /// Uploads keep the camera's notes (#76).
    pub keep_camera_notes: bool,
    /// `None`: the server's time zone.
    pub time_zone: Option<String>,
    pub chat_hours: ChatHours,
    pub expired: Expired,
    pub reserved: Vec<String>,
}

fn words(e: thea_store::StoreError) -> String {
    e.to_string()
}

fn note(board: &Board, text: String) {
    let e = Entry::new(
        Kind::Setting,
        None,
        format!("{text} (by the admin, with thea-conf)"),
    );
    let _ = board.run(board.store.log_activity(&e));
}

fn text_setting(board: &Board, key: &str) -> Option<String> {
    facts::json_string(board.run(board.store.setting(key)).ok().flatten().as_deref())
}

pub fn current(board: &Board) -> Current {
    let s = &board.store;
    Current {
        walled_garden: board.run(join::walled_garden(s)),
        join: board.run(join::join_mode(s)),
        guests: board.run(join::guests(s)),
        hide_locked: board.run(join::hide_locked(s)),
        two_step: board.run(twostep::required(s)),
        local_only: thea_server::access::parse(
            board
                .run(s.setting(thea_server::access::LOCAL_ONLY))
                .ok()
                .flatten()
                .as_deref(),
        ),
        keep_camera_notes: board.run(thea_server::files::keep_camera_notes(s)),
        time_zone: text_setting(board, TIME_ZONE),
        chat_hours: text_setting(board, CHAT_HOURS)
            .and_then(|p| ChatHours::parse(&p))
            .unwrap_or_default(),
        expired: match text_setting(board, thea_server::session::EXPIRED).as_deref() {
            None => Expired::Keep,
            Some("refuse") => Expired::Refuse,
            Some(t) => Expired::Template(t.to_string()),
        },
        reserved: board.run(join::reserved(s)),
    }
}

pub fn set_join(board: &Board, mode: JoinMode) -> Result<String, String> {
    board
        .run(join::set_join_mode(&board.store, mode))
        .map_err(words)?;
    note(board, format!("join mode set to {mode}"));
    Ok(format!("Join mode: {mode}: {}.", mode.explain()))
}

pub fn set_walled_garden(board: &Board, on: bool) -> Result<String, String> {
    board
        .run(join::set_walled_garden(&board.store, on))
        .map_err(words)?;
    note(board, format!("walled garden {}", if on { "on" } else { "off" }));
    Ok(join::walled_garden_line(on).into())
}

pub fn set_guests(board: &Board, on: bool) -> Result<String, String> {
    board.run(join::set_guests(&board.store, on)).map_err(words)?;
    note(board, format!("guests {}", if on { "on" } else { "off" }));
    Ok(if on {
        "Guests may visit, on the guest template.".into()
    } else {
        "Guests may not visit.".into()
    })
}

pub fn set_hide_locked(board: &Board, hide: bool) -> Result<String, String> {
    board
        .run(join::set_hide_locked(&board.store, hide))
        .map_err(words)?;
    note(
        board,
        format!("locked tiles {}", if hide { "hidden" } else { "grayed" }),
    );
    Ok(if hide {
        "Tiles a member may not use are hidden.".into()
    } else {
        "Tiles a member may not use are grayed out.".into()
    })
}

pub fn set_two_step(board: &Board, r: Required) -> Result<String, String> {
    board.run(twostep::set_required(&board.store, r)).map_err(words)?;
    note(board, format!("two-step rule set to {}", r.word()));
    let e = r.explain();
    Ok(format!("{}{}.", e[..1].to_uppercase(), &e[1..]))
}

pub fn set_keep_camera_notes(board: &Board, keep: bool) -> Result<String, String> {
    board
        .run(thea_server::files::set_keep_camera_notes(&board.store, keep))
        .map_err(words)?;
    note(
        board,
        format!(
            "camera notes in uploads {}",
            if keep { "kept" } else { "left out" }
        ),
    );
    Ok(thea_server::files::camera_notes_line(keep).into())
}

pub fn set_local_only(board: &Board, local: bool) -> Result<String, String> {
    board
        .run(board.store.set_setting(
            thea_server::access::LOCAL_ONLY,
            if local { "true" } else { "false" },
        ))
        .map_err(words)?;
    note(
        board,
        format!("access set to {}", if local { "local" } else { "internet" }),
    );
    Ok(if local {
        "Only this computer and the local network may connect.".into()
    } else {
        "Visitors from the internet may connect.".into()
    })
}

/// Sets the board's time zone; empty for the server's.
pub fn set_time_zone(board: &Board, zone: &str) -> Result<String, String> {
    let zone = zone.trim();
    let (json, said) = if zone.is_empty() {
        (
            "null".to_string(),
            "The board uses the server's time zone.".to_string(),
        )
    } else if facts::known_time_zone(zone) && !zone.contains(['"', '\\']) {
        (
            format!("\"{zone}\""),
            format!("The board's time zone is now {zone}."),
        )
    } else {
        return Err(format!(
            "{zone:?} is not a time zone this computer knows: use a name such as America/Chicago"
        ));
    };
    board
        .run(board.store.set_setting(TIME_ZONE, &json))
        .map_err(words)?;
    note(
        board,
        format!(
            "time zone set to {}",
            if zone.is_empty() { "the server's" } else { zone }
        ),
    );
    Ok(said)
}

pub fn set_chat_hours(board: &Board, hours: &str) -> Result<String, String> {
    let h = ChatHours::parse(hours).ok_or_else(|| {
        format!("{hours:?} is not chat hours: use always, never, or a range such as 18:00-23:00")
    })?;
    board
        .run(board.store.set_setting(CHAT_HOURS, &format!("\"{h}\"")))
        .map_err(words)?;
    note(board, format!("chat hours set to {h}"));
    Ok(format!("Chat hours: {h}."))
}

pub fn set_expired(board: &Board, what: &Expired) -> Result<String, String> {
    let json = match what {
        Expired::Keep => "null".to_string(),
        Expired::Refuse => "\"refuse\"".to_string(),
        Expired::Template(t) if t.contains(['"', '\\']) => {
            return Err("pick a template name without quotes".into());
        }
        Expired::Template(t) => format!("\"{t}\""),
    };
    board
        .run(board.store.set_setting(thea_server::session::EXPIRED, &json))
        .map_err(words)?;
    let said = match what {
        Expired::Keep => "Accounts past their last day carry on as they are.".to_string(),
        Expired::Refuse => "Accounts past their last day are refused at sign-in.".to_string(),
        Expired::Template(t) => format!("Accounts past their last day are put on {t}."),
    };
    note(board, format!("expired accounts: {said}"));
    Ok(said)
}

/// Sets the reserved handles from a comma-separated list.
pub fn set_reserved(board: &Board, list: &str) -> Result<String, String> {
    let list: Vec<String> = list
        .split(',')
        .map(|h| h.trim().to_string())
        .filter(|h| !h.is_empty())
        .collect();
    board
        .run(join::set_reserved(&board.store, &list))
        .map_err(words)?;
    note(board, "reserved usernames changed".into());
    Ok(format!("{} reserved usernames.", list.len()))
}

/// Invitations that can still be used, for invite mode.
pub fn invites(board: &Board) -> Result<Vec<thea_store::Invite>, String> {
    board.run(board.store.invites()).map_err(words)
}

/// "3 uses left, 12 days left".
pub fn invite_words(i: &thea_store::Invite, now: i64) -> String {
    let left = i.expires_at.map_or("no end date".to_string(), |e| {
        let d = ((e - now).max(0) + 86_399) / 86_400;
        format!("{d} day{} left", if d == 1 { "" } else { "s" })
    });
    format!(
        "{} use{} left, {left}",
        i.uses_left,
        if i.uses_left == 1 { "" } else { "s" }
    )
}

/// A new code, good for `uses` joins for `days` days (or no end date).
/// The code is shown this once.
pub fn make_invite(board: &Board, uses: i64, days: Option<i64>) -> Result<String, String> {
    let code = board
        .run(board.store.create_invite(uses, days, None))
        .map_err(words)?;
    note(
        board,
        format!(
            "made an invitation for {}",
            thea_server::words::count(uses, "join", "joins")
        ),
    );
    Ok(code)
}

pub fn revoke_invite(board: &Board, id: i64) -> Result<String, String> {
    if !board.run(board.store.revoke_invite(id)).map_err(words)? {
        return Err(format!("There is no invitation #{id}."));
    }
    note(board, format!("revoked invitation #{id}"));
    Ok(format!("Invitation #{id} can no longer be used."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_read_back_as_set() {
        let d = tempfile::tempdir().expect("dir");
        std::fs::write(
            d.path().join("thea-server.toml"),
            thea_server::config::template("Castle BBS"),
        )
        .expect("write");
        let b = Board::open(d.path()).expect("open");
        set_join(&b, JoinMode::Open).expect("join");
        set_guests(&b, true).expect("guests");
        set_walled_garden(&b, true).expect("walled");
        set_hide_locked(&b, true).expect("locked");
        set_two_step(&b, Required::Admins).expect("two-step");
        set_local_only(&b, true).expect("access");
        set_time_zone(&b, "America/Chicago").expect("zone");
        assert!(set_time_zone(&b, "Mars/Olympus").is_err());
        set_chat_hours(&b, "18:00-23:00").expect("paging");
        assert!(set_chat_hours(&b, "teatime").is_err());
        set_expired(&b, &Expired::Refuse).expect("expired");
        set_reserved(&b, "sysop, admin ,").expect("reserved");
        assert!(set_reserved(&b, "admin, bad name!").is_err_and(|e| e.contains("could never be a username")));
        let c = current(&b);
        assert_eq!(c.join, JoinMode::Open);
        assert!(c.guests && c.hide_locked && c.local_only);
        assert!(c.walled_garden);
        assert_eq!(c.two_step, Required::Admins);
        assert_eq!(c.time_zone.as_deref(), Some("America/Chicago"));
        assert_eq!(c.chat_hours.to_string(), "18:00-23:00");
        assert_eq!(c.expired, Expired::Refuse);
        assert_eq!(c.reserved, ["sysop", "admin"]);
        set_time_zone(&b, "").expect("server's");
        assert_eq!(current(&b).time_zone, None);
    }
}
