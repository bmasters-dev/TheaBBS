//! Removing a member (#62, accounts.md §8) for the admin's tools: the
//! store's removal, plus the files it leaves behind on disk (their uploads,
//! when erasing; sealed mail attachments no letter needs any more).

use crate::config::Config;
use crate::words::count;
use std::path::PathBuf;
use thea_store::Store;
pub use thea_store::removal::{FORMER_MEMBER, HOLD_DAYS, How};

/// What a removal did, in words for the admin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub username: String,
    /// "Removed Ann: …".
    pub text: String,
    /// For the activity log: no handle when erasing.
    pub log: String,
}

/// The sealed file for an attachment's hash.
pub fn attachment_path(config: &Config, hash: &[u8]) -> PathBuf {
    let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    config.path(&config.paths.attachments).join(hex)
}

fn delete(path: &std::path::Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Whether the member `user` can be removed at all, to say before asking
/// whether to: refused for the board's only admin.
pub async fn check(store: &Store, user: i64) -> Result<(), String> {
    let words = |e: thea_store::StoreError| e.to_string();
    let Some(u) = store.user(user).await.map_err(words)? else {
        return Err("there is no such member".into());
    };
    if store
        .admins()
        .await
        .map_err(words)?
        .iter()
        .map(|(id, _)| *id)
        .collect::<Vec<_>>()
        == [user]
    {
        return Err(format!(
            "{} is the board's only admin: make someone else an admin first",
            u.username
        ));
    }
    Ok(())
}

/// Removes the member `user`. Erasing deletes their uploads, files and
/// all, before the account.
pub async fn remove(store: &Store, config: &Config, user: i64, how: How) -> Result<Report, String> {
    let words = |e: thea_store::StoreError| e.to_string();
    check(store, user).await?;
    let Some(u) = store.user(user).await.map_err(words)? else {
        return Err("there is no such member".into());
    };
    let mut files = 0;
    let mut problems = Vec::new();
    if how == How::Erase {
        for id in store.uploads_by(user).await.map_err(words)? {
            let Some(f) = store.file(id).await.map_err(words)? else {
                continue;
            };
            if let Some(lib) = store.library(f.library_id).await.map_err(words)? {
                let path = crate::files::folder(config, &lib).join(&f.name);
                if let Err(e) = delete(&path) {
                    // The record stays with its file: nothing is half gone.
                    problems.push(e);
                    continue;
                }
            }
            store.remove_file(id).await.map_err(words)?;
            files += 1;
        }
        if !problems.is_empty() {
            return Err(format!(
                "some of {}'s uploads could not be deleted, so the account is kept: {}",
                u.username,
                problems.join("; ")
            ));
        }
    }
    let r = store.remove_user(user, how).await.map_err(words)?;
    for h in &r.unused_attachments {
        // A leftover sealed file is unreadable without the letter's key;
        // the scheduler's clean-up (6.6) takes any that stay.
        let _ = delete(&attachment_path(config, h));
    }
    let held = format!("No one can join as {} for {HOLD_DAYS} days", r.username);
    let (text, log) = match how {
        How::Remove => (
            format!(
                "Removed {}. Their posts and uploads stay, shown as by {FORMER_MEMBER}; their mail{} is deleted. {held}.",
                r.username,
                match r.letters {
                    0 => String::new(),
                    1 => " (1 letter)".into(),
                    n => format!(" ({n} letters)"),
                }
            ),
            format!("removed the member {}", r.username),
        ),
        How::Erase => (
            format!(
                "Removed {} and erased what they wrote: {}, {}, {}, their mail and their activity-log entries. {held}.",
                r.username,
                count(r.posts, "post", "posts"),
                count(files, "upload", "uploads"),
                count(r.chat_lines, "chat line", "chat lines"),
            ),
            format!(
                "removed a member and erased their data at their request ({}, {})",
                count(r.posts, "post", "posts"),
                count(files, "upload", "uploads"),
            ),
        ),
    };
    Ok(Report {
        username: r.username,
        text,
        log,
    })
}
