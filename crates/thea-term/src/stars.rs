//! Star ratings (D-105): five stars to click, and the file's rating from
//! every member, weighted by stars on the board (a 1-star counts a fifth
//! of a 5-star). Clicking the stars already given takes the rating back.

use gtk::prelude::*;
use gtk4 as gtk;
use std::cell::Cell;
use std::rc::Rc;
use thea_proto::files::{FileInfo, stars_words};

const FULL: &str = "\u{2605}";
const EMPTY: &str = "\u{2606}";
/// Room for the longest usual words, "★ 4.3 (12) · yours: 4".
const RATING_CHARS: i32 = 22;

/// The rating in words: "★ 4.3 (12)", or "" when no one rated it.
pub fn rating_words(f: &FileInfo) -> String {
    if f.ratings == 0 {
        String::new()
    } else {
        format!("{FULL} {} ({})", stars_words(f.rating), f.ratings)
    }
}

/// What a click on star `n` sends: `n`, or 0 to take back the same stars.
pub fn clicked(mine: u8, n: u8) -> u8 {
    if mine == n { 0 } else { n }
}

/// Five stars and the rating, in one row.
pub struct Stars {
    pub widget: gtk::Box,
    buttons: Vec<gtk::Label>,
    rating: gtk::Label,
    mine: Rc<Cell<u8>>,
}

impl std::fmt::Debug for Stars {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Stars").finish_non_exhaustive()
    }
}

impl Stars {
    /// `rate` gets the stars to send (0 takes the rating back).
    pub fn new(rate: impl Fn(u8) + 'static) -> Stars {
        let rate = Rc::new(rate);
        let widget = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        widget.set_valign(gtk::Align::Center);
        widget.set_halign(gtk::Align::Start);
        let mine = Rc::new(Cell::new(0u8));
        let mut buttons = Vec::new();
        for n in 1..=5u8 {
            // Labels, not buttons: a row of five stays narrow.
            let b = gtk::Label::new(Some(EMPTY));
            b.add_css_class("title-3");
            b.set_cursor_from_name(Some("pointer"));
            b.set_tooltip_text(Some(match n {
                1 => "1 star",
                2 => "2 stars",
                3 => "3 stars",
                4 => "4 stars",
                _ => "5 stars",
            }));
            let (rate, mine) = (rate.clone(), mine.clone());
            let click = gtk::GestureClick::new();
            click.connect_released(move |_, _, _, _| rate(clicked(mine.get(), n)));
            b.add_controller(click);
            widget.append(&b);
            buttons.push(b);
        }
        // One width whatever it says (#138 T2): in a row that is centered or
        // ends at the right, growing text would move the stars, and a
        // second click on "the same stars" would land on others.
        let rating = gtk::Label::new(None);
        rating.add_css_class("dim-label");
        rating.set_margin_start(6);
        rating.set_xalign(0.0);
        rating.set_width_chars(RATING_CHARS);
        rating.set_max_width_chars(RATING_CHARS);
        rating.set_ellipsize(gtk::pango::EllipsizeMode::End);
        widget.append(&rating);
        Stars {
            widget,
            buttons,
            rating,
            mine,
        }
    }

    /// Shows a file's rating; the stars to click only if the member may
    /// rate it. Hidden for files that are not rated at all.
    pub fn show(&self, f: Option<&FileInfo>) {
        let Some(f) = f.filter(|f| f.rateable || f.ratings > 0) else {
            self.widget.set_visible(false);
            return;
        };
        self.widget.set_visible(true);
        self.mine.set(f.mine);
        for (i, b) in self.buttons.iter().enumerate() {
            b.set_visible(f.rateable);
            let word = if usize::from(f.mine) > i { FULL } else { EMPTY };
            if b.text() != word {
                b.set_text(word);
            }
        }
        let words = if f.ratings == 0 {
            "not rated yet".to_string()
        } else if f.mine > 0 {
            format!("{} \u{00b7} yours: {}", rating_words(f), f.mine)
        } else {
            rating_words(f)
        };
        if self.rating.text() != words {
            self.rating.set_text(&words);
            self.rating.set_tooltip_text(Some(&words));
        }
    }
}

impl Stars {
    /// Words in place of the stars, for a file the member can't rate.
    pub fn note(&self, words: &str) {
        self.widget.set_visible(true);
        for b in &self.buttons {
            b.set_visible(false);
        }
        if self.rating.text() != words {
            self.rating.set_text(words);
            self.rating.set_tooltip_text(Some(words));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_stars_again_take_the_rating_back() {
        assert_eq!(clicked(0, 4), 4);
        assert_eq!(clicked(4, 2), 2);
        assert_eq!(clicked(4, 4), 0);
    }
}
