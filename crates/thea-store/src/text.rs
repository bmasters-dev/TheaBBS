//! Member text shown as plain text (S4): names, "Where you are", a line
//! about you, titles and chat lines. Characters that turn the direction of
//! text around, or that cannot be seen, are taken out, so what is drawn is
//! what is stored, searched and reviewed.

/// Whether `c` turns text direction around (the marks, embeddings,
/// overrides and isolates).
pub fn is_direction(c: char) -> bool {
    matches!(
        c,
        '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
    )
}

/// Whether `c` is drawn as nothing: zero-width spaces and joiners, the
/// word joiner and its kin, the byte-order mark, soft hyphen and the like.
pub fn is_invisible(c: char) -> bool {
    matches!(
        c,
        '\u{00ad}'
            | '\u{034f}'
            | '\u{115f}'
            | '\u{1160}'
            | '\u{17b4}'
            | '\u{17b5}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200d}'
            | '\u{2060}'..='\u{2064}'
            | '\u{206a}'..='\u{206f}'
            | '\u{3164}'
            | '\u{feff}'
            | '\u{ffa0}'
            | '\u{fff9}'..='\u{fffb}'
    )
}

/// A picture character, near enough: what a zero-width joiner may join
/// into one emoji (a family, a profession).
fn pictographic(c: char) -> bool {
    matches!(c, '\u{2600}'..='\u{27bf}' | '\u{1f000}'..='\u{1faff}' | '\u{fe0f}')
}

/// `s` without direction marks and invisible characters. A zero-width
/// joiner between two picture characters stays, so emoji such as a family
/// keep drawing as one.
pub fn plain(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    for (i, &c) in chars.iter().enumerate() {
        if c == '\u{200d}' {
            let before = i.checked_sub(1).and_then(|j| chars.get(j)).copied();
            let after = chars.get(i + 1).copied();
            if before.is_some_and(pictographic) && after.is_some_and(pictographic) {
                out.push(c);
            }
            continue;
        }
        if is_direction(c) || is_invisible(c) {
            continue;
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_out_what_turns_or_hides() {
        assert_eq!(plain("\u{202e}nimda eht ma I\u{202c}"), "nimda eht ma I");
        assert_eq!(plain("An\u{200d}n\u{200b}\u{feff}"), "Ann");
        assert_eq!(plain("a\u{2066}b\u{2069}c\u{200f}"), "abc");
        assert_eq!(plain("Renée ☕"), "Renée ☕");
    }

    #[test]
    fn keeps_joined_emoji() {
        let family = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}";
        assert_eq!(plain(family), family);
        assert_eq!(plain("x\u{200d}\u{1f469}"), "x\u{1f469}");
    }
}
