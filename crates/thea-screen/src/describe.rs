//! What an action would do, in words, for the tools that run screens
//! without a board: `thea-view` and the builder's Try it.

use crate::types::Action;

/// What an action would do on a real board, for the notes list.
pub fn describe(a: &Action) -> String {
    match a {
        Action::OpenForums { title, .. } => format!("would open forums: {title}"),
        Action::OpenLibraries { title, .. } => format!("would open file libraries: {title}"),
        Action::Document { title, .. } => format!("would show the document: {title}"),
        Action::Mail => "would open mail".into(),
        Action::WriteMail(to) => format!("would start a letter to {to}"),
        Action::WhosOnline => "would show who's online".into(),
        Action::ChatWithAdmin | Action::ChatWithMember => "would send a chat request".into(),
        Action::Chat(room) => format!("would join chat room {room}"),
        Action::Download(f) => format!("would download {f}"),
        Action::Preview(f) => format!("would preview {f}"),
        Action::Upload(to) => format!("would upload to {to}"),
        Action::Plugin { name, args } if args.is_empty() => format!("would start the add-on {name}"),
        Action::Plugin { name, args } => format!("would start the add-on {name} ({args})"),
        Action::Purchase { item, price, .. } => format!("would offer {item} for {price} points"),
        Action::ApplyTemplate { id, .. } => format!("would apply the template {id}"),
        Action::PlaySound(s) => format!("would play {s} (the terminal plays no sounds yet)"),
        Action::Submit { to } => format!("would send the form to {to}"),
        Action::Callback(name) => format!("would call back the add-on: {name}"),
        Action::SignOut => "would sign out".into(),
        Action::Repaint => "would repaint".into(),
        other => format!("would run {other:?}"),
    }
}
