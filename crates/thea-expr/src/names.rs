//! The words TheaBBS used before D-83, still accepted where people type
//! names: screens, permissions and jobs written for an older board keep
//! working, and read as the new names from then on.

use std::borrow::Cow;

/// Old built-in names and the names they now read as.
pub const OLD_NAMES: [(&str, &str); 9] = [
    ("user.handle", "user.username"),
    ("user.calls", "user.visits"),
    ("user.first_call_at", "user.first_visit_at"),
    ("user.last_call_at", "user.last_visit_at"),
    ("session.newuser", "session.new_member"),
    ("session.node", "session.connection"),
    ("bbs.sysop", "bbs.admin"),
    ("bbs.calls_today", "bbs.visits_today"),
    ("bbs.sysop_available", "bbs.admin_available"),
];

/// The flag that gives every admin power.
pub const ADMIN_FLAG: &str = "admin";

/// Old flag names and the flags they now read as.
pub const OLD_FLAGS: [(&str, &str); 1] = [("sysop", ADMIN_FLAG)];

/// The name `name` reads as: itself, or its new name if it is an old one.
/// Allowances per `call` are per `visit` now (`user.allow.minutes.call`).
pub fn modern(name: &str) -> Cow<'_, str> {
    if let Some((_, new)) = OLD_NAMES.iter().find(|(old, _)| *old == name) {
        return Cow::Borrowed(new);
    }
    if (name.starts_with("user.allow.") || name.starts_with("user.left."))
        && let Some(stem) = name.strip_suffix(".call")
    {
        return Cow::Owned(format!("{stem}.visit"));
    }
    Cow::Borrowed(name)
}

/// The flag `flag` reads as (case ignored for the old names).
pub fn modern_flag(flag: &str) -> &str {
    OLD_FLAGS
        .iter()
        .find(|(old, _)| old.eq_ignore_ascii_case(flag))
        .map_or(flag, |(_, new)| new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_names_read_as_new_ones() {
        assert_eq!(modern("user.handle"), "user.username");
        assert_eq!(modern("user.username"), "user.username");
        assert_eq!(modern("trivia.playing"), "trivia.playing");
        assert_eq!(modern("user.allow.minutes.call"), "user.allow.minutes.visit");
        assert_eq!(modern("user.left.minutes.call"), "user.left.minutes.visit");
        assert_eq!(modern_flag("sysop"), "admin");
        assert_eq!(modern_flag("Sysop"), "admin");
        assert_eq!(modern_flag("vip"), "vip");
    }
}
