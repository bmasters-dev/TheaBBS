//! What a new board starts with in its database: flag definitions and the
//! three starter templates (plan-m3.md §3.4), and the "General"
//! forum the starter forums screen opens, the Lobby and Games room
//! chat rooms, and the Main and Uploads file libraries. `thea-admin init` calls
//! [`seed`]; the admin changes them afterwards.

use thea_store::{FlagDefinition, Store, StoreError};

/// Templates every new board has.
pub const NEW_MEMBER: &str = "new member";
pub const RESTRICTED: &str = "restricted";
pub const GUEST: &str = "guest";

pub async fn seed(store: &Store) -> Result<(), StoreError> {
    for (name, description, screen_settable) in [
        ("admin", "Runs the board: every admin power", false),
        (
            "games",
            "Shows the games menu; members turn it on and off themselves",
            true,
        ),
        (
            crate::files::TRUSTED,
            "Uploads skip moderation: approved at once",
            false,
        ),
    ] {
        store
            .define_flag(&FlagDefinition {
                name: name.into(),
                description: description.into(),
                granted_to_all: false,
                screen_settable,
            })
            .await?;
    }
    if store.template(NEW_MEMBER).await?.is_none() {
        // Unlimited everything (D-15).
        store.create_template(NEW_MEMBER, "Everyone who joins").await?;
    }
    if store.template(RESTRICTED).await?.is_none() {
        let t = store
            .create_template(RESTRICTED, "Waiting for the admin's approval: no downloads")
            .await?;
        store
            .set_template_allowance(t.id, "download_files", "day", Some(0))
            .await?;
        store
            .set_template_allowance(t.id, "download_bytes", "day", Some(0))
            .await?;
    }
    if store.template(GUEST).await?.is_none() {
        let t = store
            .create_template(
                GUEST,
                "Visitors without an account: short visits, file lists only",
            )
            .await?;
        store
            .set_template_allowance(t.id, "minutes", "visit", Some(30))
            .await?;
        // Guests see lists only (D-57); the session holds them to that
        // whatever these say, and these show it in the template.
        for r in [
            "download_files",
            "download_bytes",
            "stream_bytes",
            "music_bytes",
            "view_files",
        ] {
            store.set_template_allowance(t.id, r, "day", Some(0)).await?;
        }
    }
    if store.forum_by_name("main").await?.is_none() {
        store.create_forum("main", "General").await?;
        store
            .rename_forum("main", "General", Some("Anything and everything"))
            .await?;
    }
    // The file libraries the starter files screen opens: Main for the
    // admin's files, Uploads (writable) where members' files land.
    if let Some(general) = store.forum_by_name("main").await? {
        for (name, title, description, writable) in [
            ("main", "Main", "Files for everyone", false),
            ("uploads", "Uploads", "Send your files here", true),
        ] {
            if store.library_by_name(name).await?.is_none() {
                let l = store
                    .create_library(
                        general.id,
                        name,
                        title,
                        &crate::files::default_path(name),
                        writable,
                    )
                    .await?;
                store
                    .set_library(l.id, None, Some(description), None, None)
                    .await?;
            }
        }
    }
    // The chat rooms the starter chat screen opens.
    for (name, title, topic) in [
        ("lobby", "Lobby", "Say hello"),
        ("games", "Games room", "Games, old and new"),
    ] {
        if store.room_by_name(name).await?.is_none() {
            store.create_room(name, title).await?;
            store.set_room_topic(name, topic).await?;
        }
    }
    Ok(())
}

/// Posts a welcome topic in General, by `admin`, when General has no
/// topics yet. `thea-admin user create --admin` calls it, so a new
/// board's first admin greets the first members. Whether it posted.
pub async fn welcome(store: &Store, admin: i64, board: &str) -> Result<bool, StoreError> {
    let Some(general) = store.forum_by_name("main").await? else {
        return Ok(false);
    };
    if !store.topics(general.id, admin).await?.is_empty() {
        return Ok(false);
    }
    let md = format!(
        "Welcome to **{board}**!\n\n\
         This is the General forum: anything and everything. \
         Say hello with a reply here, and tell us what brought you.\n\n\
         A few things to try:\n\n\
         - **Chat** has the Lobby and the Games room; **Who's online** lets you invite someone to a private chat.\n\
         - **Mail** is private: letters are sealed on your computer and only the people you write to can open them.\n\
         - **House rules** and **News** are on the main menu.\n"
    );
    let body = thea_rtext::from_markdown(&md).to_cbor();
    store
        .new_topic(general.id, admin, &format!("Welcome to {board}"), &body, None)
        .await?;
    Ok(true)
}
