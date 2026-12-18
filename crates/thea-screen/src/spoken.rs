//! What a screen reader can say (D-95): the one rule the builder's screen
//! reader check and the board's publishing at a set time both follow, so
//! a screen that can't be published by hand isn't published by the clock.

use crate::types::{ButtonStyle, Item, Screen};

/// Whether a screen reader would have nothing to say for `item`: a button
/// with neither label nor caption, a field without a label, a picture
/// neither described nor marked as only decoration.
pub fn needs_words(item: &Item) -> bool {
    match item {
        Item::Button { label, style, .. } if label.trim().is_empty() => match style {
            ButtonStyle::Raised { caption } | ButtonStyle::Flat { caption } => {
                caption.replace('&', "").trim().is_empty()
            }
            _ => true,
        },
        Item::Field { label, .. } => label.trim().is_empty(),
        Item::Image { alt, .. } | Item::Video { alt, .. } => alt.is_none(),
        _ => false,
    }
}

/// How many items of `screen` need words, those in condition groups too
/// (someone sees them).
pub fn unspoken(screen: &Screen) -> usize {
    fn count(items: &[Item]) -> usize {
        items
            .iter()
            .map(|it| {
                usize::from(needs_words(it))
                    + match it {
                        Item::If { then, otherwise, .. } => count(then) + count(otherwise),
                        _ => 0,
                    }
            })
            .sum()
    }
    count(&screen.items)
}
