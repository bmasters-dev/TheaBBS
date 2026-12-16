//! Removing a forum, a chat room, a template or a flag (#62), for the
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
            "the template {name} is the one people get when they join: choose another for that first"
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
