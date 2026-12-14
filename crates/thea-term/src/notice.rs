//! The one-line notice under a window's top bar (Files, Mail): always
//! there, so the window does not jump when one appears, and good news
//! fades after a few seconds while bad news stays until the next step.

use gtk::prelude::*;
use gtk4 as gtk;
use std::time::{Duration, Instant};

/// How long good news stays.
const GOOD_FOR: Duration = Duration::from_secs(6);

/// When the notice now shown first appeared.
#[derive(Default)]
pub struct Since(Option<(String, Instant)>);

/// Lets good news go once it has been up long enough (the update pass
/// comes round often enough to see it go).
pub fn tick(notice: &mut Option<(String, bool)>, since: &mut Since) {
    let Some((text, false)) = notice.as_ref() else {
        since.0 = None;
        return;
    };
    let shown = match &since.0 {
        Some((t, at)) if t == text => *at,
        _ => {
            let now = Instant::now();
            since.0 = Some((text.clone(), now));
            now
        }
    };
    if shown.elapsed() >= GOOD_FOR {
        *notice = None;
        since.0 = None;
    }
}

/// A label for the notice: one line, cut short when there is no room.
pub fn label() -> gtk::Label {
    let l = crate::gtk_ui::line(" ", &["dim-label"]);
    l.set_selectable(true);
    l
}

/// Shows `notice` (text, is it bad news) on its label, or an empty line.
pub fn show(l: &gtk::Label, notice: &Option<(String, bool)>) {
    let (text, class) = match notice {
        Some((text, true)) => (text.as_str(), "error"),
        Some((text, false)) => (text.as_str(), "dim-label"),
        None => (" ", "dim-label"),
    };
    crate::gtk_ui::set_label(l, text);
    if !l.has_css_class(class) {
        l.set_css_classes(&[class]);
    }
    l.set_tooltip_text(notice.as_ref().map(|n| n.0.as_str()));
}
