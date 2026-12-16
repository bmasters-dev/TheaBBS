//! Removing a forum, a chat room, a library, a template or a flag (#62), for the
//! admin's tools: what each takes with it, in words, before and after.
//! `thea-admin` and `thea-conf` both use these, so they say the same.

use crate::expiry::EXPIRED;
use crate::facts::json_string;
use crate::session::{DEFAULT_NEW_MEMBER_TEMPLATE, NEW_MEMBER_TEMPLATE};
use crate::words::count;
use thea_store::Store;

/// What a removal did: for the admin, and for the activity log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Done {
    pub text: String,
    pub log: String,
}

fn words(e: thea_store::StoreError) -> String {
    e.to_string()
}

/// What removing the forum would take, to ask about first; `None` when it
/// is empty. An error when it can't be removed at all.
pub async fn forum_question(store: &Store, id: i64) -> Result<Option<String>, String> {
    let (topics, messages, libraries) = store.forum_contents(id).await.map_err(words)?;
    if libraries > 0 {
        return Err(format!(
            "It still has {}: move them to another forum or remove them first.",
            count(libraries, "file library", "file libraries")
        ));
    }
    Ok((topics > 0).then(|| {
        format!(
            "Its {} and {} go with it, and can't be brought back.",
            count(topics, "topic", "topics"),
            count(messages, "message", "messages")
        )
    }))
}

pub async fn forum(store: &Store, id: i64) -> Result<Done, String> {
    let f = store
        .forum(id)
        .await
        .map_err(words)?
        .ok_or("there is no such forum")?;
    let (topics, _, _) = store.forum_contents(id).await.map_err(words)?;
    store.remove_forum(id).await.map_err(words)?;
    let with = if topics == 0 {
        String::new()
    } else {
        format!(" and its {}", count(topics, "topic", "topics"))
    };
    Ok(Done {
        text: format!(
            "Removed the forum {}{with}. Screens that open it now say it isn't there.",
            f.name
        ),
        log: format!(
            "removed the forum {} ({})",
            f.name,
            count(topics, "topic", "topics")
        ),
    })
}

/// What removing a chat room takes, to ask about first: always asked,
/// as members in it are put out (the guide test's A7).
pub async fn room_question(store: &Store, id: i64) -> Result<Option<String>, String> {
    let r = store
        .room(id)
        .await
        .map_err(words)?
        .ok_or("there is no such room")?;
    Ok(Some(if r.keep_log {
        "Members in it are put out, and its log goes too.".to_string()
    } else {
        "Members in it are put out.".to_string()
    }))
}

/// What removing a library takes, to ask about first: always asked.
pub async fn library_question(store: &Store, id: i64) -> Result<Option<String>, String> {
    let files = store.files(id, true, None).await.map_err(words)?.len() as i64;
    Ok(Some(format!(
        "The board forgets it and its permissions, and what it knows of its {}: titles, descriptions, download counts and ratings. The folder and the files in it stay on the disk.",
        count(files, "file", "files")
    )))
}

/// Forgets a library and its file records; the folder stays.
pub async fn library(store: &Store, config: &crate::config::Config, id: i64) -> Result<Done, String> {
    let l = store
        .library(id)
        .await
        .map_err(words)?
        .ok_or("that library is no longer on the board")?;
    let files = store.files(id, true, None).await.map_err(words)?.len() as i64;
    store.remove_library(id).await.map_err(words)?;
    Ok(Done {
        text: format!(
            "Removed the library {}. Its folder {} and the files in it are still there.",
            l.name,
            crate::files::folder(config, &l).display()
        ),
        log: format!(
            "removed the library {} ({})",
            l.name,
            count(files, "file", "files")
        ),
    })
}

/// What removing a flag changes, to ask about first; an error for the
/// admin flag, which stays (asked before anything else, the guide test's
/// A25).
pub async fn flag_question(store: &Store, name: &str) -> Result<Option<String>, String> {
    let name = name.trim().to_ascii_lowercase();
    if name == thea_store::templates::ADMIN_FLAG {
        return Err("the admin flag gives every admin power, so it cannot be removed".into());
    }
    let definition = store.flag_definition(&name).await.map_err(words)?;
    let (members, templates) = store.flag_holders(&name).await.map_err(words)?;
    let mut said = Vec::new();
    if definition.as_ref().is_some_and(|d| d.granted_to_all) {
        said.push("Every member has it now (it is given to everyone).".to_string());
    }
    if members + templates > 0 {
        said.push(format!(
            "{} and {} have it now, and nothing remembers which.",
            count(members, "member", "members"),
            count(templates, "template", "templates")
        ));
    }
    if name == crate::files::TRUSTED {
        said.push(
            "The board itself looks at it: members with it upload without waiting for approval.".into(),
        );
    }
    Ok((!said.is_empty()).then(|| said.join(" ")))
}

/// What removing a member does, to ask about first (always asked: one
/// typo in a username is an account gone).
pub fn member_question(username: &str) -> String {
    format!(
        "{username} can no longer sign in (if they are on, they are signed out); their mail, keys, flags, allowances and credits are deleted. What they wrote for others stays, as by a former member."
    )
}

pub async fn room(store: &Store, id: i64) -> Result<Done, String> {
    let r = store
        .room(id)
        .await
        .map_err(words)?
        .ok_or("there is no such room")?;
    store.remove_room(id).await.map_err(words)?;
    Ok(Done {
        text: format!(
            "Removed the chat room {}. Members in it are put out; screens that open it now say it isn't there.",
            r.name
        ),
        log: format!("removed the chat room {}", r.name),
    })
}

/// Why the board still needs the template `name`, if it does: it is the
/// one people get on joining, wait on for approval, visit on as guests,
/// or move to when their account ends.
pub async fn template_needed(store: &Store, name: &str) -> Option<String> {
    let setting = |key| async move { json_string(store.setting(key).await.ok().flatten().as_deref()) };
    let joining = setting(NEW_MEMBER_TEMPLATE)
        .await
        .unwrap_or_else(|| DEFAULT_NEW_MEMBER_TEMPLATE.to_string());
    if joining.eq_ignore_ascii_case(name) {
        return Some(format!(
            "the template {name} is the one people get when they join: choose another for that first (thea-admin join template <name>)"
        ));
    }
    if name.eq_ignore_ascii_case(crate::starter::RESTRICTED) {
        return Some(format!(
            "the template {name} is the one people wait on until you approve them, so the board keeps it"
        ));
    }
    if name.eq_ignore_ascii_case(crate::starter::GUEST) {
        return Some(format!(
            "the template {name} is the one guests visit on, so the board keeps it (turn guests off instead)"
        ));
    }
    if setting(EXPIRED)
        .await
        .is_some_and(|t| t.eq_ignore_ascii_case(name))
    {
        return Some(format!(
            "accounts move to the template {name} when they end: choose another for that first"
        ));
    }
    None
}

/// What removing the template would change, to ask about first.
pub async fn template_question(store: &Store, id: i64) -> Result<Option<String>, String> {
    let t = store
        .template_by_id(id)
        .await
        .map_err(words)?
        .ok_or("there is no such template")?;
    if let Some(why) = template_needed(store, &t.name).await {
        return Err(capital(&why));
    }
    let members = store.template_members(id).await.map_err(words)?;
    Ok((members > 0).then(|| {
        format!(
            "{} on it {} its flags and allowances (their own stay).",
            count(members, "member", "members"),
            if members == 1 { "loses" } else { "lose" }
        )
    }))
}

pub async fn template(store: &Store, id: i64) -> Result<Done, String> {
    template_question(store, id).await?;
    let t = store
        .template_by_id(id)
        .await
        .map_err(words)?
        .ok_or("there is no such template")?;
    let members = store.template_members(id).await.map_err(words)?;
    store.remove_template(id).await.map_err(words)?;
    let on = if members == 0 {
        "Nobody was on it.".to_string()
    } else {
        format!(
            "{} on it no longer {} its flags and allowances.",
            count(members, "member", "members"),
            if members == 1 { "has" } else { "have" }
        )
    };
    Ok(Done {
        text: format!(
            "Removed the template {}. {on} Screens that apply it now say it isn't there.",
            t.name
        ),
        log: format!(
            "removed the template {} ({} on it)",
            t.name,
            count(members, "member", "members")
        ),
    })
}

/// Takes a flag off the board: its definition, and from every member and
/// template that had it.
pub async fn flag(store: &Store, name: &str) -> Result<Done, String> {
    let name = name.trim().to_ascii_lowercase();
    let (members, templates) = store.remove_flag_everywhere(&name).await.map_err(words)?;
    let from = if members + templates == 0 {
        String::new()
    } else {
        format!(
            ", from {} and {}",
            count(members, "member", "members"),
            count(templates, "template", "templates")
        )
    };
    Ok(Done {
        text: format!("Removed the flag {name}{from}. Screens that look at it now find it off."),
        log: format!(
            "removed the flag {name} (from {} and {})",
            count(members, "member", "members"),
            count(templates, "template", "templates")
        ),
    })
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}
