//! The Messages page: a broadcast to members who are on, and the
//! messages members left for the admin.

use crate::{Shared, ui};
use gtk::prelude::*;
use gtk4 as gtk;
use thea_conf::messages;
use thea_server::live::MAX_BROADCAST;

pub fn build(state: &Shared) -> gtk::Widget {
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    fill(state, &holder);
    // Messages left while the window was open show on coming back.
    {
        let state = state.clone();
        holder.connect_map(move |h| fill(&state, h));
    }
    holder.upcast()
}

/// (Re)builds the page in `holder`.
fn fill(state: &Shared, holder: &gtk::Box) {
    while let Some(c) = holder.first_child() {
        holder.remove(&c);
    }
    let (scroll, content) = ui::page(
        "Messages",
        "Say something to members who are on now, and read what members left for you when nobody answered \u{201c}Ask the admin to chat\u{201d}.",
    );
    scroll.set_vexpand(true);
    holder.append(&scroll);

    let send = ui::section(&content, "Broadcast");
    let text = ui::entry("", "what to say", 40);
    text.set_max_length(i32::try_from(MAX_BROADCAST).unwrap_or(500));
    ui::row(
        &send,
        "Message",
        &format!("Up to {MAX_BROADCAST} characters. It shows at once on every screen it goes to."),
        &text,
    );
    let to = ui::entry("", "everyone who's online", 18);
    let button = thea_icons::tool(
        "mail-send-symbolic",
        "Send",
        "Send the message (Enter in the message box does it too)",
    );
    button.add_css_class("suggested-action");
    {
        let (state, typed, to) = (state.clone(), text.clone(), to.clone());
        let go = move || {
            let (t, who) = (typed.text().to_string(), to.text().to_string());
            if ui::change(&state, |b| messages::broadcast(b, &t, &who)) {
                typed.set_text("");
            }
        };
        let go = std::rc::Rc::new(go);
        {
            let go = go.clone();
            button.connect_clicked(move |_| go());
        }
        text.connect_activate(move |_| go());
    }
    // Send on the To line: the form's last box, then its button.
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    line.append(&to);
    line.append(&button);
    ui::row(
        &send,
        "To",
        "A member's username, or empty for everyone who's online. Members who come later do not see it.",
        &line,
    );

    let list = ui::read(state, messages::left).unwrap_or_default();
    let rows = ui::section(
        &content,
        &format!(
            "Left for you ({})",
            match list.len() {
                0 => "none".to_string(),
                1 => "1 message".to_string(),
                n => format!("{n} messages"),
            }
        ),
    );
    if list.is_empty() {
        ui::row(&rows, "Nothing yet", "", &gtk::Label::new(None));
    }
    for m in list {
        let delete = thea_icons::tool(
            "edit-delete-symbolic",
            "Delete…",
            "Delete this message. Asks first.",
        );
        {
            let (state, holder) = (state.clone(), holder.clone());
            let (id, from) = (m.id, m.from.clone());
            delete.connect_clicked(move |_| {
                let (state2, holder) = (state.clone(), holder.clone());
                ui::confirm(
                    &state,
                    &format!("Delete the message from {from}?"),
                    "It cannot be brought back.",
                    "Delete",
                    move |yes| {
                        if yes && ui::change(&state2, |b| messages::delete(b, id)) {
                            fill(&state2, &holder);
                        }
                    },
                );
            });
        }
        ui::row(&rows, &format!("{} · {}", m.from, m.at), &m.body, &delete);
    }
}
