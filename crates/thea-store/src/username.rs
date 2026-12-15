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
        return Err("a username has only letters, digits, spaces, _ - and .");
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
}
