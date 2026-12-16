//! The Templates and flags page's work: templates (flags, allowances,
//! starting credits, whether screens may apply them), flag definitions,
//! and the whole board's permissions and admin powers
//! (docs/accounts.md §3 to §5). Each change is an activity-log entry.

use crate::board::Board;
use thea_server::activity::Kind;
use thea_server::amounts;
use thea_server::remove_areas;
use thea_server::words::count;
use thea_store::permissions::{ADMIN_POWERS, AREA_PERMISSIONS, Scope, default_expression, is_permission};
use thea_store::templates::{FlagDefinition, PERIODS, RATIOS, RESOURCES, Template, check_flag};

fn words(e: thea_store::StoreError) -> String {
    e.to_string()
}

/// What removing a template would change; an error when the board needs
/// it (#62).
pub fn template_question(board: &Board, id: i64) -> Result<Option<String>, String> {
    board.run(remove_areas::template_question(&board.store, id))
}

pub fn remove_template(board: &Board, id: i64) -> Result<String, String> {
    let done = board.run(remove_areas::template(&board.store, id))?;
    board.note(Kind::Setting, None, done.log);
    Ok(done.text)
}

/// Who holds a flag now, to ask before removing it.
pub fn flag_question(board: &Board, name: &str) -> Result<Option<String>, String> {
    if name == thea_store::templates::ADMIN_FLAG {
        return Err("The admin flag gives every admin power, so it stays.".into());
    }
    let (members, templates) = board.run(board.store.flag_holders(name)).map_err(words)?;
    Ok((members + templates > 0).then(|| {
        format!(
            "{} and {} have it now, and nothing remembers which.",
            count(members, "member", "members"),
            count(templates, "template", "templates")
        )
    }))
}

/// Takes a flag off the board: definition, members and templates.
pub fn remove_flag(board: &Board, name: &str) -> Result<String, String> {
    let done = board.run(remove_areas::flag(&board.store, name))?;
    board.note(Kind::Setting, None, done.log);
    Ok(done.text)
}

/// The flags in `text` (`vip, beta` or `vip beta`; empty or `none` for
/// none), checked and in lower case, each once.
pub fn flag_words(text: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for w in text.split([',', ' ']).filter(|w| !w.trim().is_empty()) {
        if w.trim().eq_ignore_ascii_case("none") {
            continue;
        }
        let f = check_flag(w).map_err(words)?;
        if !out.contains(&f) {
            out.push(f);
        }
    }
    Ok(out)
}

/// A sentence naming the flags no definition describes, or nothing.
pub fn undefined_note(board: &Board, flags: &[String]) -> String {
    let defined: Vec<String> = board
        .run(board.store.flag_definitions())
        .map(|d| d.into_iter().map(|d| d.name).collect())
        .unwrap_or_default();
    let missing: Vec<&str> = flags
        .iter()
        .filter(|f| !defined.contains(f))
        .map(String::as_str)
        .collect();
    match missing.as_slice() {
        [] => String::new(),
        [one] => format!(" No flag \"{one}\" is defined yet; it works anyway."),
        many => format!(
            " These are not defined yet: {}; they work anyway.",
            many.join(", ")
        ),
    }
}

/// Every template, by name.
pub fn list(board: &Board) -> Result<Vec<Template>, String> {
    board.run(board.store.templates()).map_err(words)
}

/// One template.
pub fn template(board: &Board, id: i64) -> Result<Template, String> {
    board
        .run(board.store.template_by_id(id))
        .map_err(words)?
        .ok_or_else(|| "that template is no longer on the board".to_string())
}

/// Makes a template: no flags, everything without limit.
pub fn create(board: &Board, name: &str, description: &str) -> Result<(i64, String), String> {
    let t = board
        .run(board.store.create_template(name, description.trim()))
        .map_err(words)?;
    board.note(Kind::Setting, None, format!("made the template {}", t.name));
    Ok((
        t.id,
        format!("Made the template {}: everything is without limit.", t.name),
    ))
}

/// Replaces a template's flags.
pub fn set_flags(board: &Board, id: i64, text: &str) -> Result<String, String> {
    let t = template(board, id)?;
    let flags = flag_words(text)?;
    let refs: Vec<&str> = flags.iter().map(String::as_str).collect();
    board
        .run(board.store.set_template_flags(id, &refs))
        .map_err(words)?;
    let list = if flags.is_empty() {
        "no flags".to_string()
    } else {
        flags.join(", ")
    };
    board.note(Kind::Setting, None, format!("{} gives {list}", t.name));
    Ok(format!(
        "{} gives {list}.{}",
        t.name,
        undefined_note(board, &flags)
    ))
}

/// Sets the credits new accounts on the template start with.
pub fn set_balance(board: &Board, id: i64, credits: i64) -> Result<String, String> {
    let t = template(board, id)?;
    board
        .run(board.store.set_template_start_balance(id, credits))
        .map_err(words)?;
    board.note(
        Kind::Setting,
        None,
        format!(
            "new accounts on {} start with {}",
            t.name,
            thea_server::words::count(credits, "credit", "credits")
        ),
    );
    Ok(format!(
        "New accounts on {} start with {}.",
        t.name,
        thea_server::words::count(credits, "credit", "credits")
    ))
}

/// Whether screens may apply the template (D-41).
pub fn set_screens(board: &Board, id: i64, on: bool) -> Result<String, String> {
    let t = template(board, id)?;
    board
        .run(board.store.set_template_screen_applicable(id, on))
        .map_err(words)?;
    let said = format!("Screens {} apply {}.", if on { "may" } else { "may not" }, t.name);
    board.note(Kind::Setting, None, said.trim_end_matches('.'));
    Ok(said)
}

/// The allowances a template can set, as (resource, period): every
/// resource for every period, then the ratios, which are for ever.
pub fn allowance_slots() -> Vec<(&'static str, &'static str)> {
    let mut out: Vec<(&str, &str)> = RESOURCES
        .iter()
        .flat_map(|r| PERIODS.iter().map(move |p| (*r, *p)))
        .collect();
    out.extend(RATIOS.iter().map(|r| (*r, "ever")));
    out
}

/// A template's allowance in words, empty when it has no limit.
pub fn allowance_text(t: &Template, resource: &str, period: &str) -> String {
    t.allowances
        .iter()
        .find(|a| a.resource == resource && a.period == period)
        .and_then(|a| a.amount)
        .map(|n| amounts::words(resource, Some(n)))
        .unwrap_or_default()
}

/// Sets one allowance from typed words (`5 MB`, `30 min`, `3:1`); empty
/// or `unlimited` is no limit.
pub fn set_allowance(
    board: &Board,
    id: i64,
    resource: &str,
    period: &str,
    text: &str,
) -> Result<String, String> {
    let t = template(board, id)?;
    let text = if text.trim().is_empty() {
        "unlimited"
    } else {
        text.trim()
    };
    let amount = amounts::parse(resource, text)?;
    board
        .run(board.store.set_template_allowance(id, resource, period, amount))
        .map_err(words)?;
    let what = amounts::words(resource, amount);
    let name = amounts::name(resource, period);
    board.note(Kind::Setting, None, format!("{}: {name} is {what}", t.name));
    Ok(format!("{}: {name} is {what}.", t.name))
}

/// Every defined flag.
pub fn definitions(board: &Board) -> Result<Vec<FlagDefinition>, String> {
    board.run(board.store.flag_definitions()).map_err(words)
}

/// Defines a flag, or changes its definition.
pub fn define(board: &Board, d: &FlagDefinition) -> Result<String, String> {
    board.run(board.store.define_flag(d)).map_err(words)?;
    let name = d.name.trim().to_ascii_lowercase();
    let mut said = format!("Defined {name}.");
    let mut logged = format!("defined the flag {name}");
    if d.granted_to_all {
        said += " Everyone has it.";
        logged += ", which everyone has";
    }
    if d.screen_settable {
        said += " Screens may set it.";
        logged += ", which screens may set";
    }
    board.note(Kind::Setting, None, logged);
    Ok(said)
}

/// One of the whole board's permissions or powers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Permission {
    pub name: &'static str,
    /// Who it lets, as a condition.
    pub expression: String,
    /// Whether that is the default, nothing having been set.
    pub default: bool,
    pub help: &'static str,
}

/// What a permission or power lets a member do.
pub fn permission_help(p: &str) -> &'static str {
    match p {
        "admin.users" => "Edit accounts, flags, allowances and templates; approve new members.",
        "admin.files" => "Approve uploads, edit and move files, manage libraries.",
        "admin.forums" => "Moderate topics and messages; manage forums.",
        "admin.screens" => "Reload screens, see screen errors, preview as another member.",
        "admin.settings" => "Board settings, add-on settings, scheduled jobs.",
        "admin.chat" => "Moderate chat rooms, page and break into chat.",
        "admin.monitor" => "See who's online and the activity log; disconnect members.",
        "view" => "See a library's file list.",
        "download" => "Download (and so see the list).",
        "view_new" => "See files waiting for approval. Closed until set.",
        "download_new" => "Download files waiting for approval. Closed until set.",
        "upload" => "Add files.",
        "replace" => "Replace or delete files. Closed until set.",
        "read" => "Read a forum's topics.",
        "write" => "Reply (and so read).",
        "add_topic" => "Start topics (and so reply and read).",
        "delete_own" => "Delete one's own messages.",
        "delete_any" => "Delete anyone's messages. Closed until set.",
        _ => "",
    }
}

/// The admin powers, then the area permissions, for the whole board.
pub fn permissions(board: &Board) -> Result<Vec<Permission>, String> {
    let rows = board.run(board.store.permissions()).map_err(words)?;
    Ok(ADMIN_POWERS
        .iter()
        .chain(&AREA_PERMISSIONS)
        .map(|p| {
            let set = rows.iter().find(|r| r.scope == "system" && r.permission == *p);
            Permission {
                name: p,
                expression: set.map_or(default_expression(p).to_string(), |r| r.expression.clone()),
                default: set.is_none(),
                help: permission_help(p),
            }
        })
        .collect())
}

/// Checks a condition as it is typed: what is wrong with it, if anything.
pub fn check_condition(text: &str) -> Result<(), String> {
    thea_expr::Expression::condition(text, &thea_expr::check::Builtin)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Sets a permission for the whole board; empty goes back to the default.
pub fn set_permission(board: &Board, p: &str, text: &str) -> Result<String, String> {
    if !is_permission(p) {
        return Err(format!("{p:?} is not a permission"));
    }
    let text = text.trim();
    if text.is_empty() {
        board
            .run(board.store.clear_permission(Scope::System, p))
            .map_err(words)?;
        let d = default_expression(p);
        board.note(Kind::Setting, None, format!("{p} back to its default, {d}"));
        return Ok(format!("{p} is back to its default: {d}."));
    }
    check_condition(text).map_err(|e| format!("{text:?}: {e}"))?;
    board
        .run(board.store.set_permission(Scope::System, p, text))
        .map_err(words)?;
    board.note(Kind::Setting, None, format!("{p} set to {text}"));
    Ok(format!("{p}: {text}"))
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
    fn flags_are_checked_words() {
        assert_eq!(flag_words("VIP, beta beta").expect("ok"), ["vip", "beta"]);
        assert!(flag_words("none").expect("none").is_empty());
        assert!(flag_words("1st").is_err());
        assert!(flag_words("and").is_err(), "a keyword");
    }

    #[test]
    fn templates_and_flags_are_removed_after_saying_what_goes() {
        let (_d, b) = fresh();
        let guest = list(&b)
            .expect("list")
            .into_iter()
            .find(|t| t.name == "guest")
            .expect("guest");
        assert!(template_question(&b, guest.id).is_err(), "the board keeps it");
        let (id, _) = create(&b, "Gone", "").expect("create");
        assert_eq!(template_question(&b, id), Ok(None), "nobody on it");
        let said = remove_template(&b, id).expect("remove");
        assert!(said.contains("Nobody was on it"), "{said}");
        assert!(template(&b, id).is_err());

        assert!(flag_question(&b, "admin").is_err());
        assert_eq!(flag_question(&b, "games"), Ok(None));
        let said = remove_flag(&b, "games").expect("remove");
        assert!(said.starts_with("Removed the flag games."), "{said}");
        assert!(definitions(&b).expect("defs").iter().all(|d| d.name != "games"));
    }

    #[test]
    fn make_and_change_a_template() {
        let (_d, b) = fresh();
        let (id, said) = create(&b, "VIP", "for friends").expect("create");
        assert!(said.starts_with("Made the template VIP"), "{said}");
        assert!(create(&b, "VIP", "").is_err(), "the name is taken");

        let said = set_flags(&b, id, "vip, Friend").expect("flags");
        assert!(said.starts_with("VIP gives vip, friend."), "{said}");
        assert!(said.contains("not defined"), "{said}");
        assert!(set_flags(&b, id, "vip, 9lives").is_err());
        assert_eq!(template(&b, id).expect("t").flags.len(), 2, "unchanged");

        set_allowance(&b, id, "download_bytes", "day", "5 MB").expect("bytes");
        set_allowance(&b, id, "ratio_bytes", "ever", "3:1").expect("ratio");
        assert!(set_allowance(&b, id, "minutes", "day", "lots").is_err());
        let t = template(&b, id).expect("t");
        assert_eq!(allowance_text(&t, "download_bytes", "day"), "5.0 MB");
        assert_eq!(allowance_text(&t, "ratio_bytes", "ever"), "3:1");
        assert_eq!(allowance_text(&t, "minutes", "day"), "");
        set_allowance(&b, id, "download_bytes", "day", "").expect("unlimited");
        let t = template(&b, id).expect("t");
        assert_eq!(allowance_text(&t, "download_bytes", "day"), "");
        assert_eq!(allowance_slots().len(), 34);

        set_balance(&b, id, 25).expect("balance");
        set_screens(&b, id, true).expect("screens");
        let t = template(&b, id).expect("t");
        assert_eq!((t.start_balance, t.screen_applicable), (25, true));

        let said = define(
            &b,
            &FlagDefinition {
                name: "Friend".into(),
                description: "a friend of the board".into(),
                granted_to_all: false,
                screen_settable: true,
            },
        )
        .expect("define");
        assert_eq!(said, "Defined friend. Screens may set it.");
        assert!(undefined_note(&b, &["friend".into()]).is_empty());
    }

    #[test]
    fn permissions_for_the_whole_board() {
        let (_d, b) = fresh();
        let all = permissions(&b).expect("list");
        assert_eq!(all.len(), 18);
        assert!(all.iter().all(|p| !p.help.is_empty()), "every one is explained");
        let users = &all[0];
        assert_eq!(
            (users.name, users.expression.as_str(), users.default),
            ("admin.users", "admin", true)
        );

        assert!(check_condition("admin or coadmin").is_ok());
        assert!(check_condition("admin or").is_err());
        assert!(
            check_condition("user.visits").is_err(),
            "a number, not a condition"
        );
        assert!(set_permission(&b, "admin.forums", "admin or").is_err());
        set_permission(&b, "admin.forums", "admin or coadmin").expect("set");
        let p = permissions(&b).expect("list");
        let forums = p.iter().find(|p| p.name == "admin.forums").expect("forums");
        assert_eq!(
            (forums.expression.as_str(), forums.default),
            ("admin or coadmin", false)
        );
        let said = set_permission(&b, "admin.forums", " ").expect("clear");
        assert_eq!(said, "admin.forums is back to its default: admin.");
        assert!(set_permission(&b, "admin.everything", "true").is_err());
    }
}
