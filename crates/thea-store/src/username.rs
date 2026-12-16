//! Handles (accounts.md §1, D-33): 2 to 24 ASCII letters, digits, space,
//! `_`, `-` and `.`, starting with a letter. Uniqueness ignores case and
//! repeated spaces.

/// Handles nobody may join with, unless the board's setting says otherwise
/// (`board.reserved_usernames`).
pub const RESERVED: [&str; 9] = [
    "sysop",
    "guest",
    "admin",
    "administrator",
    "root",
    "system",
    "theabbs",
    "thea",
    "nobody",
];

/// Names that would pass for the board's own voice (S3): the board's
/// notices are titled "Board", a removed member's posts are by "a former
/// member", and so on. Nobody may join with these, whatever the board's
/// `board.reserved_usernames` says; the admin can still make such an
/// account with `thea-admin`.
pub const BOARD_VOICE: [&str; 14] = [
    "board",
    "the board",
    "this board",
    "a former member",
    "former member",
    "the admin",
    "an admin",
    "admins",
    "moderator",
    "the moderator",
    "support",
    "staff",
    "everyone",
    "a member",
];

/// Whether `username` would pass for the board's own voice: one of
/// [`BOARD_VOICE`], the board's own name, or a guest's name ("Guest 4"),
/// compared the way handles are.
pub fn speaks_for_board(username: &str, board_name: &str) -> bool {
    let k = key(username);
    if BOARD_VOICE.iter().any(|r| key(r) == k) || (!board_name.trim().is_empty() && key(board_name) == k) {
        return true;
    }
    // Guests are called "Guest 1", "Guest 2"… (with or without the space).
    k.strip_prefix("guest")
        .map(|rest| rest.trim_start_matches([' ', '_', '-', '.']))
        .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// Why a handle was refused, in words for the member.
pub fn check(username: &str) -> Result<(), &'static str> {
    let n = username.chars().count();
    if !(2..=24).contains(&n) {
        return Err("a username has 2 to 24 characters");
    }
    if !username.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return Err("a username starts with a letter");
    }
    if !username
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '_' | '-' | '.'))
    {
        return Err("a username has only the letters A to Z (no accents), digits, spaces, _ - and a dot");
    }
    if username.ends_with(' ') {
        return Err("a username does not end with a space");
    }
    Ok(())
}

/// The form used for uniqueness: lower case, runs of spaces made one.
pub fn key(username: &str) -> String {
    let mut out = String::with_capacity(username.len());
    let mut space = false;
    for c in username.trim().chars() {
        if c == ' ' {
            if !space {
                out.push(' ');
            }
            space = true;
        } else {
            out.push(c.to_ascii_lowercase());
            space = false;
        }
    }
    out
}

pub fn is_reserved(username: &str) -> bool {
    is_reserved_in(username, &RESERVED)
}

/// Whether `username` is one of `list` (compared the way handles are).
pub fn is_reserved_in<S: AsRef<str>>(username: &str, list: &[S]) -> bool {
    let k = key(username);
    list.iter().any(|r| key(r.as_ref()) == k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules() {
        for ok in ["Ann", "Night Owl", "x2", "Dr.Tim", "zed_99-a"] {
            assert_eq!(check(ok), Ok(()), "{ok}");
        }
        for bad in [
            "A",
            "9lives",
            " Ann",
            "Ann ",
            "Ѕysop",
            "Ann!",
            "a234567890123456789012345",
            "",
        ] {
            assert!(check(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn keys_fold_case_and_spaces() {
        assert_eq!(key("Night  Owl"), key("night owl"));
        assert_eq!(key("NIGHT OWL"), "night owl");
        assert!(is_reserved("SysOp"));
        assert!(!is_reserved("Admin Jr"));
    }

    #[test]
    fn the_boards_voice_is_kept() {
        for name in [
            "Board",
            "a former member",
            "A  Former Member",
            "The Admin",
            "STAFF",
            "Guest 2",
            "guest12",
            "Night Owl BBS",
        ] {
            assert!(speaks_for_board(name, "Night Owl BBS"), "{name}");
        }
        for name in ["Boardwalk", "Guest Star", "Ann", "Guestly2", "Staffan"] {
            assert!(!speaks_for_board(name, "Night Owl BBS"), "{name}");
        }
        assert!(!speaks_for_board("Ann", ""));
    }
}
