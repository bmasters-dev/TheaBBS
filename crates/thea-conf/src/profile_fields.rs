//! Profile fields (accounts.md §2a), the Members page's editor: what
//! members fill in about themselves, and who sees it.

use crate::board::Board;
use thea_server::activity::Kind as LogKind;
use thea_store::profile::{Kind, ProfileField, ShownTo};

fn words(e: thea_store::StoreError) -> String {
    match e {
        thea_store::StoreError::Refused(why) => why,
        e => e.to_string(),
    }
}

/// The board's fields, in order.
pub fn list(board: &Board) -> Result<Vec<ProfileField>, String> {
    board.run(board.store.profile_fields()).map_err(words)
}

/// "Birthday: a date, only the sysop sees it".
pub fn summary(f: &ProfileField) -> String {
    let mut s = f.kind.words().to_string();
    if f.kind == Kind::Choice {
        s.push_str(&format!(" ({})", f.choices.join(", ")));
    }
    s.push_str(match f.shown_to {
        ShownTo::Members => "; every member sees it",
        ShownTo::Admins => "; only the admin sees it",
    });
    s
}

/// Choices as typed: "Amiga, Atari ST".
pub fn choices_of(typed: &str) -> Vec<String> {
    typed
        .split(',')
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty())
        .collect()
}

pub fn add(board: &Board, f: &ProfileField) -> Result<String, String> {
    board.run(board.store.add_profile_field(f)).map_err(words)?;
    board.note(
        LogKind::Setting,
        None,
        format!("added the profile field {}", f.key),
    );
    Ok(format!("Added {}.", f.label))
}

pub fn update(board: &Board, f: &ProfileField) -> Result<String, String> {
    let cleared = board.run(board.store.update_profile_field(f)).map_err(words)?;
    let gone = match cleared {
        0 => String::new(),
        1 => ", clearing 1 answer that no longer fit".to_string(),
        n => format!(", clearing {n} answers that no longer fit"),
    };
    board.note(
        LogKind::Setting,
        None,
        format!("changed the profile field {}{gone}", f.key),
    );
    Ok(format!("Saved {}{gone}.", f.label))
}

/// How many members' answers the change to `f` would clear.
pub fn unfit(board: &Board, f: &ProfileField) -> Result<u64, String> {
    board.run(board.store.unfit_answers(f)).map_err(words)
}

pub fn remove(board: &Board, key: &str) -> Result<String, String> {
    let n = board.run(board.store.remove_profile_field(key)).map_err(words)?;
    board.note(LogKind::Setting, None, format!("removed the profile field {key}"));
    Ok(match n {
        0 => format!("Removed {key}."),
        1 => format!("Removed {key} and 1 member's answer."),
        n => format!("Removed {key} and {n} members' answers."),
    })
}

pub fn shift(board: &Board, key: &str, up: bool) -> Result<String, String> {
    board
        .run(board.store.move_profile_field(key, up))
        .map_err(words)?;
    let way = if up { "up" } else { "down" };
    board.note(
        LogKind::Setting,
        None,
        format!("moved the profile field {key} {way}"),
    );
    let place = if up { "earlier" } else { "later" };
    Ok(format!("Moved {key} {place} in the list."))
}

/// A member's answers, (name, answer, only the sysop sees it), with where
/// they are and their line first.
pub fn answers(board: &Board, user: i64) -> Result<Vec<(String, String, bool)>, String> {
    let (location, about) = board.run(board.store.profile(user)).map_err(words)?;
    let values = board.run(board.store.user_fields(user)).map_err(words)?;
    let mut out = vec![
        ("Where they are".to_string(), location, false),
        ("About them".to_string(), about, false),
    ];
    for f in list(board)? {
        let v = values
            .iter()
            .find(|(k, _)| *k == f.key)
            .map(|(_, v)| v.clone())
            .unwrap_or_default();
        out.push((f.label, v, f.shown_to == ShownTo::Admins));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_change_move_remove_and_read_answers() {
        let d = tempfile::tempdir().expect("dir");
        std::fs::write(
            d.path().join("thea-server.toml"),
            thea_server::config::template("Castle BBS"),
        )
        .expect("write");
        let b = Board::open(d.path()).expect("open");
        let ann = b
            .run(b.store.create_user("Ann", "a good password", false))
            .expect("ann");
        let mut platform = ProfileField {
            key: "platform".into(),
            label: "Platform".into(),
            kind: Kind::Choice,
            choices: choices_of("Amiga, Atari ST ,"),
            help: String::new(),
            shown_to: ShownTo::Members,
        };
        assert_eq!(platform.choices, ["Amiga", "Atari ST"]);
        add(&b, &platform).expect("add");
        let birthday = ProfileField {
            key: "birthday".into(),
            label: "Birthday".into(),
            kind: Kind::Date,
            choices: Vec::new(),
            help: "Only the year if you like".into(),
            shown_to: ShownTo::Admins,
        };
        add(&b, &birthday).expect("add");
        assert!(add(&b, &birthday).is_err(), "twice");
        assert_eq!(summary(&birthday), "a date; only the admin sees it");
        shift(&b, "birthday", true).expect("up");
        let keys: Vec<String> = list(&b).expect("list").into_iter().map(|f| f.key).collect();
        assert_eq!(keys, ["birthday", "platform"]);

        b.run(b.store.set_profile_values(
            ann.id,
            &[
                ("platform".into(), "amiga".into()),
                ("birthday".into(), "1984-3-4".into()),
            ],
        ))
        .expect("answers");
        let a = answers(&b, ann.id).expect("answers");
        assert_eq!(a[2], ("Birthday".to_string(), "1984-03-04".to_string(), true));
        assert_eq!(a[3], ("Platform".to_string(), "Amiga".to_string(), false));

        platform.label = "Computer".into();
        update(&b, &platform).expect("update");
        let said = remove(&b, "birthday").expect("remove");
        assert_eq!(said, "Removed birthday and 1 member's answer.");
        assert_eq!(list(&b).expect("list").len(), 1);
    }
}
