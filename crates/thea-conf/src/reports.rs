//! Reports (community moderation), for the Members page: what members
//! reported, how many reports hide a profile, and the sysop's answers.

use crate::board::Board;
use thea_server::activity::Kind as LogKind;
use thea_store::moderation::{MAX_REPORT_LIMIT, Reported, What};

fn words(e: thea_store::StoreError) -> String {
    e.to_string()
}

/// Everything reported or hidden, the most reported first.
pub fn list(board: &Board) -> Result<Vec<Reported>, String> {
    board.run(board.store.reported()).map_err(words)
}

pub fn limit(board: &Board) -> Result<i64, String> {
    board.run(board.store.report_limit()).map_err(words)
}

pub fn set_limit(board: &Board, n: i64) -> Result<String, String> {
    if !(0..=MAX_REPORT_LIMIT).contains(&n) {
        return Err(format!("From 0 to {MAX_REPORT_LIMIT}."));
    }
    board.run(board.store.set_report_limit(n)).map_err(words)?;
    board.note(
        LogKind::Setting,
        None,
        format!("set reports that hide a profile to {n}"),
    );
    Ok(if n == 0 {
        "Reports no longer hide a profile by themselves.".into()
    } else {
        format!("{n} reports now hide a profile until you look.")
    })
}

/// The member's handle, for the log and the answer.
fn handle(board: &Board, user: i64) -> Result<String, String> {
    Ok(board
        .run(board.store.user(user))
        .map_err(words)?
        .map_or_else(|| format!("member {user}"), |u| u.handle))
}

/// The sysop has looked and it is fine: shown again, reports cleared.
pub fn fine(board: &Board, user: i64) -> Result<String, String> {
    let n = board
        .run(board.store.clear_reports(What::Profile, user))
        .map_err(words)?;
    let h = handle(board, user)?;
    board.note(
        LogKind::Report,
        Some(user),
        format!(
            "looked at {h}'s profile: fine ({} cleared)",
            thea_store::moderation::reports_words(n)
        ),
    );
    Ok(format!("{h}'s profile is shown again."))
}

pub fn hide(board: &Board, user: i64) -> Result<String, String> {
    board.run(board.store.hide(What::Profile, user)).map_err(words)?;
    let h = handle(board, user)?;
    board.note(LogKind::Report, Some(user), format!("hid {h}'s profile"));
    Ok(format!("{h}'s profile is hidden from members."))
}

pub fn is_hidden(board: &Board, user: i64) -> Result<bool, String> {
    board
        .run(board.store.is_hidden(What::Profile, user))
        .map_err(words)
}

pub fn picture(board: &Board, user: i64) -> Result<Option<Vec<u8>>, String> {
    board.run(board.store.picture(user)).map_err(words)
}

pub fn remove_picture(board: &Board, user: i64) -> Result<String, String> {
    let h = handle(board, user)?;
    if !board.run(board.store.remove_picture(user)).map_err(words)? {
        return Err(format!("{h} has no picture."));
    }
    board.note(LogKind::Picture, Some(user), format!("removed {h}'s picture"));
    Ok(format!("{h}'s picture is gone."))
}

/// Clears where they are, their line and their fields.
pub fn clear_words(board: &Board, user: i64) -> Result<String, String> {
    let keys: Vec<(String, String)> = board
        .run(board.store.profile_fields())
        .map_err(words)?
        .into_iter()
        .map(|f| (f.key, String::new()))
        .collect();
    board
        .run(board.store.set_profile_values(user, &keys))
        .map_err(words)?;
    board.run(board.store.set_profile(user, "", "")).map_err(words)?;
    let h = handle(board, user)?;
    board.note(
        LogKind::Report,
        Some(user),
        format!("cleared what {h} wrote about themselves"),
    );
    Ok(format!("What {h} wrote about themselves is cleared."))
}
