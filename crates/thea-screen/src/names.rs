//! Screen and handler names from before D-83, still accepted: a board's
//! `sign_in.screen` is its sign-in screen, `Goto("whos_online")` goes to
//! `whos_online`, and `Submit(to: "new_member")` joins.

/// Old built-in screen names and the names they now read as.
pub const OLD_SCREENS: [(&str, &str); 4] = [
    ("login", "sign_in"),
    ("logoff", "sign_out"),
    ("newuser", "new_member"),
    ("whoison", "whos_online"),
];

/// Old built-in form handler names and the names they now read as.
pub const OLD_HANDLERS: [(&str, &str); 2] = [("login", "sign_in"), ("newuser", "new_member")];

/// The name a screen goes by: itself, or its new name if it is an old one.
pub fn modern_screen(name: &str) -> &str {
    OLD_SCREENS
        .iter()
        .find(|(old, _)| *old == name)
        .map_or(name, |(_, new)| new)
}

/// The old name of a built-in screen, if it had one (a board made before
/// D-83 keeps its screens in folders of the old names).
pub fn old_screen(name: &str) -> Option<&'static str> {
    OLD_SCREENS
        .iter()
        .find(|(_, new)| *new == name)
        .map(|(old, _)| *old)
}

/// The name a form handler goes by.
pub fn modern_handler(name: &str) -> &str {
    OLD_HANDLERS
        .iter()
        .find(|(old, _)| *old == name)
        .map_or(name, |(_, new)| new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_names_read_as_new_ones() {
        assert_eq!(modern_screen("whoison"), "whos_online");
        assert_eq!(modern_screen("main"), "main");
        assert_eq!(old_screen("sign_in"), Some("login"));
        assert_eq!(old_screen("main"), None);
        assert_eq!(modern_handler("newuser"), "new_member");
        assert_eq!(modern_handler("guest"), "guest");
    }
}
