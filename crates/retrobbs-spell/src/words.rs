//! Finding the words to check in a piece of text. Web and mail addresses,
//! @handles, placeholders, code in backticks, numbers, words with digits,
//! words in capitals (usually abbreviations) and words with capitals
//! inside (names such as RetroBBS) are left alone.

use std::ops::Range;

/// The byte ranges of the words in `text` worth checking.
pub fn words(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut out = Vec::new();
    let mut in_code = false;
    for (start, chunk) in chunks(text) {
        // `code` may span several chunks.
        let ticks = chunk.matches('`').count();
        let skip_chunk = in_code || ticks > 0 || skip(chunk);
        if ticks % 2 == 1 {
            in_code = !in_code;
        }
        if skip_chunk {
            continue;
        }
        for r in runs(chunk) {
            let w = &chunk[r.clone()];
            if worth_checking(w) {
                out.push(start + r.start..start + r.end);
            }
        }
    }
    out.into_iter()
}

/// Whitespace-separated pieces with their byte offsets.
fn chunks(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.split_inclusive(char::is_whitespace).scan(0, |at, piece| {
        let start = *at;
        *at += piece.len();
        Some((start, piece.trim_end()))
    })
}

fn skip(chunk: &str) -> bool {
    let lower = chunk.to_ascii_lowercase();
    lower.contains("://")
        || lower.starts_with("www.")
        || lower.starts_with("mailto:")
        || chunk.contains('@')
        || chunk.contains('{')
        || chunk.contains('}')
        || chunk.contains('/')
        || chunk.contains('\\')
        // file.txt, example.org: a dot inside a word.
        || chunk
            .trim_end_matches(|c: char| c.is_ascii_punctuation())
            .contains('.')
}

fn is_apostrophe(c: char) -> bool {
    c == '\'' || c == '\u{2019}' || c == '\u{02bc}'
}

/// Runs of letters, digits and `_`, with apostrophes inside them; hyphens
/// and other punctuation split runs.
fn runs(chunk: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    let chars: Vec<(usize, char)> = chunk.char_indices().collect();
    for (k, &(i, c)) in chars.iter().enumerate() {
        let word_char = c.is_alphanumeric() || c == '_';
        let inner_apostrophe = is_apostrophe(c)
            && start.is_some()
            && chars.get(k + 1).is_some_and(|&(_, n)| n.is_alphanumeric());
        match (start, word_char || inner_apostrophe) {
            (None, true) if word_char => start = Some(i),
            (Some(s), false) => {
                out.push(s..i);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push(s..chunk.len());
    }
    // A trailing possessive apostrophe ("dogs'") belongs to the word.
    for r in &mut out {
        let rest = &chunk[r.end..];
        if let Some(c) = rest.chars().next()
            && is_apostrophe(c)
            && chunk[..r.end].ends_with(['s', 'S'])
            && rest[c.len_utf8()..]
                .chars()
                .next()
                .is_none_or(|n| !n.is_alphanumeric())
        {
            r.end += c.len_utf8();
        }
    }
    out
}

fn worth_checking(w: &str) -> bool {
    let letters = w.chars().filter(|c| c.is_alphabetic()).count();
    if letters < 2 || w.chars().any(|c| c.is_numeric() || c == '_') {
        return false;
    }
    // Only Latin letters: other scripts are not in the dictionary.
    if w.chars().any(|c| c.is_alphabetic() && c > '\u{024f}') {
        return false;
    }
    // Capitals after the first letter: SYSOP, RetroBBS, iPhone.
    let mut cs = w.chars().filter(|c| c.is_alphabetic());
    cs.next();
    !cs.any(char::is_uppercase)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Vec<&str> {
        words(text).map(|r| &text[r]).collect()
    }

    #[test]
    fn plain_words_and_punctuation() {
        assert_eq!(
            found("Hello, world! It's well-known (really)."),
            ["Hello", "world", "It's", "well", "known", "really"]
        );
        assert_eq!(found("the dogs' bowls"), ["the", "dogs'", "bowls"]);
        assert_eq!(found("don\u{2019}t 'quoted'"), ["don\u{2019}t", "quoted"]);
    }

    #[test]
    fn things_that_are_not_words_are_skipped() {
        assert_eq!(
            found(
                "see https://example.org or www.x.y, mail sam@example.org, @Ann, {user.handle}, \
                 `cargo buidl` now, file.txt 2nd mp3 x_y 42 a I BBS RetroBBS iPhone Привет"
            ),
            ["see", "or", "mail", "now"]
        );
        assert_eq!(found("`one two` three"), ["three"]);
    }

    #[test]
    fn offsets_are_bytes_into_the_text() {
        let t = "café  naïve\tword";
        let r: Vec<_> = words(t).collect();
        assert_eq!(&t[r[0].clone()], "café");
        assert_eq!(&t[r[1].clone()], "naïve");
        assert_eq!(&t[r[2].clone()], "word");
    }
}
