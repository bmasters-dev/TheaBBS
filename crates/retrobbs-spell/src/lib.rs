//! RetroBBS's own spell checker (D-42): bundled English word lists (SCOWL;
//! American by default, British or both by choice), our own word
//! splitting, and suggestions by
//! weighted edit distance. No I/O and no outside spell-checking library:
//! the terminal runs it, so drafts never leave the caller's machine.

mod words;

pub use words::words;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::sync::OnceLock;

/// The bundled lists, one word a line (see `data/SCOWL-LICENSE.txt`):
/// words American and British English share, and those only one uses.
const COMMON: &str = include_str!("../data/en-common.words");
const AMERICAN: &str = include_str!("../data/en-us.words");
const BRITISH: &str = include_str!("../data/en-gb.words");

/// Which spellings count as right.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Spelling {
    /// "color", "center" (the default: RetroBBS is an American program).
    #[default]
    American,
    /// "colour", "centre".
    British,
    /// Either.
    Both,
}

impl Spelling {
    pub fn word(self) -> &'static str {
        match self {
            Spelling::American => "american",
            Spelling::British => "british",
            Spelling::Both => "both",
        }
    }

    pub fn parse(s: &str) -> Option<Spelling> {
        match s.trim().to_ascii_lowercase().as_str() {
            "american" | "us" | "en-us" => Some(Spelling::American),
            "british" | "uk" | "gb" | "en-gb" => Some(Spelling::British),
            "both" => Some(Spelling::Both),
            _ => None,
        }
    }
}

/// The most words a personal dictionary keeps, and the longest word.
pub const MAX_PERSONAL: usize = 10_000;
pub const MAX_WORD: usize = 64;

/// A word list, ready for lookups.
#[derive(Debug)]
pub struct Dictionary {
    /// Lower-case form → the entries with it ("london" → ["London"]).
    folded: HashMap<String, Vec<String>>,
}

impl Dictionary {
    pub fn from_words<'a>(words: impl IntoIterator<Item = &'a str>) -> Dictionary {
        let mut folded: HashMap<String, Vec<String>> = HashMap::new();
        for w in words {
            let w = w.trim();
            if !w.is_empty() {
                folded.entry(w.to_lowercase()).or_default().push(w.to_string());
            }
        }
        Dictionary { folded }
    }

    pub fn len(&self) -> usize {
        self.folded.values().map(Vec::len).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.folded.is_empty()
    }

    /// Whether `word` is spelled right as written: a lower-case entry
    /// accepts any capitals at the start of a sentence ("Colour"); a name
    /// ("London") must keep its capital.
    pub fn knows(&self, word: &str) -> bool {
        let word = normalize(word);
        if self.knows_exactly(&word) {
            return true;
        }
        // Possessives: "Sam's", "dogs'".
        if let Some(stem) = word.strip_suffix("'s").or_else(|| word.strip_suffix("'S")) {
            return !stem.is_empty() && self.knows_exactly(stem);
        }
        if let Some(stem) = word.strip_suffix('\'')
            && (stem.ends_with('s') || stem.ends_with('S'))
        {
            return self.knows_exactly(stem);
        }
        false
    }

    fn knows_exactly(&self, word: &str) -> bool {
        let Some(entries) = self.folded.get(&word.to_lowercase()) else {
            return false;
        };
        entries.iter().any(|e| {
            e == word
                // A lower-case entry, written with a capital first letter.
                || (e.chars().all(|c| !c.is_uppercase()) && capitalized(e) == word)
                // Anything written in capitals.
                || (word.chars().all(|c| !c.is_lowercase()) && e.to_uppercase() == word)
        })
    }

    /// Up to `max` suggestions for `word`, best first, in the word's own
    /// capitals ("Recieve" → "Receive").
    pub fn suggest(&self, word: &str, max: usize) -> Vec<String> {
        let word = normalize(word);
        let lower = word.to_lowercase();
        if lower.chars().count() > MAX_WORD || max == 0 {
            return Vec::new();
        }
        let near = edits(&lower);
        let mut found: HashSet<&str> = near.iter().filter_map(|c| self.key(c)).collect();
        // Two slips away: always for short words, where one slip finds
        // mostly other short words; for long ones only when one slip finds
        // too little, as it is much slower.
        if lower.chars().count() <= 10 || found.len() < max {
            for c in &near {
                for c2 in edits(c) {
                    if let Some(k) = self.key(&c2) {
                        found.insert(k);
                    }
                }
            }
        }
        found.remove(lower.as_str());
        let starts_lower = word.chars().next().is_some_and(char::is_lowercase);
        let mut ranked: Vec<(f32, String)> = found
            .into_iter()
            .flat_map(|k| self.folded.get(k).into_iter().flatten())
            .map(|entry| {
                let mut cost = distance(&lower, &entry.to_lowercase());
                // Typing in lower case usually means an ordinary word.
                if starts_lower && entry.chars().any(char::is_uppercase) {
                    cost += 0.35;
                }
                (cost, entry.clone())
            })
            .collect();
        // Two words run together: "alot" → "a lot".
        for (i, _) in lower.char_indices().skip(1) {
            let (x, y) = (&lower[..i], &lower[i..]);
            let short_ok = |p: &str| p.chars().count() > 1 || p == "a" || p == "i";
            if short_ok(x) && short_ok(y) && self.knows_exactly(x) && self.knows_exactly(y) {
                ranked.push((0.4, format!("{x} {y}")));
            }
        }
        ranked.sort_by(|a, b| {
            a.0.total_cmp(&b.0)
                .then_with(|| a.1.len().cmp(&b.1.len()))
                .then(a.1.cmp(&b.1))
        });
        let mut out: Vec<String> = Vec::new();
        for (_, entry) in ranked {
            let s = match_case(&word, &entry);
            if !out.contains(&s) {
                out.push(s);
            }
            if out.len() == max {
                break;
            }
        }
        out
    }

    fn key(&self, lower: &str) -> Option<&str> {
        self.folded.get_key_value(lower).map(|(k, _)| k.as_str())
    }
}

/// The bundled English dictionary with `spelling`, read once.
pub fn english(spelling: Spelling) -> &'static Dictionary {
    static US: OnceLock<Dictionary> = OnceLock::new();
    static GB: OnceLock<Dictionary> = OnceLock::new();
    static BOTH: OnceLock<Dictionary> = OnceLock::new();
    let (cell, extra): (_, &[&str]) = match spelling {
        Spelling::American => (&US, &[AMERICAN]),
        Spelling::British => (&GB, &[BRITISH]),
        Spelling::Both => (&BOTH, &[AMERICAN, BRITISH]),
    };
    cell.get_or_init(|| Dictionary::from_words(COMMON.lines().chain(extra.iter().flat_map(|l| l.lines()))))
}

/// A caller's checker: the dictionary, their own words, and words they
/// chose to ignore in this message.
#[derive(Debug)]
pub struct Checker {
    dict: &'static Dictionary,
    personal: BTreeSet<String>,
    ignored: HashSet<String>,
}

impl Default for Checker {
    fn default() -> Self {
        Checker::new(english(Spelling::default()))
    }
}

impl Checker {
    pub fn new(dict: &'static Dictionary) -> Checker {
        Checker {
            dict,
            personal: BTreeSet::new(),
            ignored: HashSet::new(),
        }
    }

    /// Changes the dictionary (American, British or both), keeping the
    /// caller's own words.
    pub fn set_dictionary(&mut self, dict: &'static Dictionary) {
        self.dict = dict;
    }

    /// Reads a personal word list: one word a line, `#` starts a comment.
    pub fn load_personal(&mut self, text: &str) {
        for line in text.lines() {
            let w = line.trim();
            if !w.is_empty() && !w.starts_with('#') {
                self.add(w);
            }
        }
    }

    /// The personal word list as a file's text.
    pub fn personal_text(&self) -> String {
        let mut s = String::from("# Words added to the spell checker in retroterm, one a line.\n");
        for w in &self.personal {
            s.push_str(w);
            s.push('\n');
        }
        s
    }

    /// Adds a word to the caller's own list. `false` if it is not a
    /// plausible word or the list is full.
    pub fn add(&mut self, word: &str) -> bool {
        let w = normalize(word.trim());
        let ok = !w.is_empty()
            && w.chars().count() <= MAX_WORD
            && w.chars().all(|c| c.is_alphanumeric() || c == '\'' || c == '-')
            && self.personal.len() < MAX_PERSONAL;
        if ok {
            self.personal.insert(w);
        }
        ok
    }

    pub fn remove(&mut self, word: &str) -> bool {
        self.personal.remove(&normalize(word))
    }

    pub fn personal(&self) -> impl Iterator<Item = &str> {
        self.personal.iter().map(String::as_str)
    }

    /// Accepts a word until [`Checker::forget_ignored`] (the next message).
    pub fn ignore(&mut self, word: &str) {
        self.ignored.insert(normalize(word));
    }

    pub fn forget_ignored(&mut self) {
        self.ignored.clear();
    }

    pub fn knows(&self, word: &str) -> bool {
        let w = normalize(word);
        self.dict.knows(&w)
            || self.ignored.contains(&w)
            || self.personal.contains(&w)
            // A personal word in lower case accepts a capital, like the dictionary.
            || self.personal.iter().any(|p| {
                p.chars().all(|c| !c.is_uppercase()) && (capitalized(p) == w || p.to_uppercase() == w)
            })
    }

    /// The byte ranges of the words in `text` that are spelled wrong.
    pub fn check(&self, text: &str) -> Vec<Range<usize>> {
        words(text).filter(|r| !self.knows(&text[r.clone()])).collect()
    }

    /// Suggestions for a word, with the caller's own words considered too.
    pub fn suggest(&self, word: &str, max: usize) -> Vec<String> {
        let mut out = Vec::new();
        let lower = normalize(word).to_lowercase();
        for p in &self.personal {
            if distance(&lower, &p.to_lowercase()) <= 1.0 {
                out.push(p.clone());
            }
        }
        for s in self.dict.suggest(word, max) {
            if !out.contains(&s) {
                out.push(s);
            }
        }
        out.truncate(max);
        out
    }
}

/// Typographic apostrophes count as plain ones.
fn normalize(word: &str) -> String {
    word.replace(['\u{2019}', '\u{02bc}'], "'")
}

fn capitalized(w: &str) -> String {
    let mut c = w.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// `entry` written the way `typed` was: all capitals, or a capital first.
fn match_case(typed: &str, entry: &str) -> String {
    let letters: Vec<char> = typed.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.len() > 1 && letters.iter().all(|c| c.is_uppercase()) {
        entry.to_uppercase()
    } else if typed.chars().next().is_some_and(char::is_uppercase) {
        capitalized(entry)
    } else {
        entry.to_string()
    }
}

/// Every string one slip away: a letter left out, added, changed, or two
/// letters swapped.
fn edits(word: &str) -> Vec<String> {
    const LETTERS: &str = "abcdefghijklmnopqrstuvwxyz'-éèêëàâäçîïôöûüñ";
    let chars: Vec<char> = word.chars().collect();
    let n = chars.len();
    let mut out = Vec::with_capacity(n * 90 + 45);
    let make = |v: &[char]| v.iter().collect::<String>();
    for i in 0..n {
        let mut v = chars.clone();
        v.remove(i);
        out.push(make(&v));
    }
    for i in 0..n.saturating_sub(1) {
        let mut v = chars.clone();
        v.swap(i, i + 1);
        out.push(make(&v));
    }
    for i in 0..n {
        for l in LETTERS.chars() {
            if l != chars[i] {
                let mut v = chars.clone();
                v[i] = l;
                out.push(make(&v));
            }
        }
    }
    for i in 0..=n {
        for l in LETTERS.chars() {
            let mut v = chars.clone();
            v.insert(i, l);
            out.push(make(&v));
        }
    }
    out
}

/// Where each key sits on a QWERTY keyboard, for "the next key along".
fn key_pos(c: char) -> Option<(f32, f32)> {
    const ROWS: [&str; 3] = ["qwertyuiop", "asdfghjkl", "zxcvbnm"];
    ROWS.iter()
        .enumerate()
        .find_map(|(r, row)| row.find(c).map(|i| (i as f32 + r as f32 * 0.5, r as f32)))
}

fn sub_cost(a: char, b: char) -> f32 {
    const VOWELS: &str = "aeiouy";
    if let (Some(p), Some(q)) = (key_pos(a), key_pos(b))
        && (p.0 - q.0).abs() <= 1.0
        && (p.1 - q.1).abs() <= 1.0
    {
        return 0.6;
    }
    if VOWELS.contains(a) && VOWELS.contains(b) {
        return 0.7;
    }
    1.0
}

/// A weighted Damerau–Levenshtein distance: neighboring keys, swapped
/// letters, other vowels and doubled letters cost less than other slips.
fn distance(a: &str, b: &str) -> f32 {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let (n, m) = (a.len(), b.len());
    let mut d = vec![vec![0.0f32; m + 1]; n + 1];
    // A letter typed twice, or once where it should be twice.
    let indel = |s: &[char], i: usize| {
        if i > 0 && s[i - 1] == s[i] || i + 1 < s.len() && s[i + 1] == s[i] {
            0.45
        } else {
            0.9
        }
    };
    for i in 1..=n {
        d[i][0] = d[i - 1][0] + indel(&a, i - 1);
    }
    for j in 1..=m {
        d[0][j] = d[0][j - 1] + indel(&b, j - 1);
    }
    for i in 1..=n {
        for j in 1..=m {
            let sub = if a[i - 1] == b[j - 1] {
                0.0
            } else {
                sub_cost(a[i - 1], b[j - 1])
            };
            let mut best = (d[i - 1][j - 1] + sub)
                .min(d[i - 1][j] + indel(&a, i - 1))
                .min(d[i][j - 1] + indel(&b, j - 1));
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(d[i - 2][j - 2] + 0.5);
            }
            d[i][j] = best;
        }
    }
    d[n][m]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn american_by_default_british_or_both_by_choice() {
        let us = english(Spelling::American);
        let gb = english(Spelling::British);
        let both = english(Spelling::Both);
        assert!(us.len() > 70_000, "{}", us.len());
        for (american, british) in [
            ("color", "colour"),
            ("center", "centre"),
            ("organize", "organise"),
            ("favorite", "favourite"),
            ("behavior", "behaviour"),
        ] {
            assert!(us.knows(american) && !us.knows(british), "{american}/{british}");
            assert!(gb.knows(british) && !gb.knows(american), "{american}/{british}");
            assert!(
                both.knows(american) && both.knows(british),
                "{american}/{british}"
            );
        }
        let (us5, gb5) = (us.suggest("colur", 5), gb.suggest("colur", 5));
        assert!(
            us5.contains(&"color".into()) && !us5.contains(&"colour".into()),
            "{us5:?}"
        );
        assert!(
            gb5.contains(&"colour".into()) && !gb5.contains(&"color".into()),
            "{gb5:?}"
        );
        assert_eq!(
            Checker::default().check("colour").len(),
            1,
            "the default is American"
        );
        assert_eq!(Spelling::parse("UK"), Some(Spelling::British));
        assert_eq!(Spelling::parse(Spelling::Both.word()), Some(Spelling::Both));
    }

    #[test]
    fn capitals_names_and_possessives() {
        let d = english(Spelling::American);
        assert!(d.knows("Color"), "a sentence starts with a capital");
        assert!(d.knows("COLOR"));
        assert!(d.knows("London"));
        assert!(!d.knows("london"), "a name keeps its capital");
        assert!(d.knows("LONDON"));
        assert!(!d.knows("cOLOR"));
        assert!(d.knows("dog's") && d.knows("dogs'") && d.knows("London's"));
        assert!(
            d.knows("don't") && d.knows("don\u{2019}t"),
            "typographic apostrophes too"
        );
        assert!(!d.knows("colr"));
    }

    #[test]
    fn suggestions_for_common_slips() {
        let d = english(Spelling::American);
        for (typo, want) in [
            ("teh", "the"),
            ("recieve", "receive"),
            ("occured", "occurred"),
            ("seperate", "separate"),
            ("colr", "color"),
            ("wierd", "weird"),
            ("definately", "definitely"),
            ("goverment", "government"),
            ("accomodate", "accommodate"),
            ("tommorow", "tomorrow"),
        ] {
            let s = d.suggest(typo, 5);
            assert!(s.iter().any(|x| x == want), "{typo}: {s:?}");
        }
        assert_eq!(d.suggest("teh", 1), ["the"]);
        assert_eq!(d.suggest("alot", 1), ["a lot"]);
        assert!(d.suggest("thankyou", 3).contains(&"thank you".to_string()));
        assert_eq!(d.suggest("Recieve", 1), ["Receive"], "keeps the capital");
        assert_eq!(d.suggest("RECIEVE", 1), ["RECEIVE"]);
    }

    #[test]
    fn personal_words_and_ignoring() {
        let mut c = Checker::default();
        assert!(!c.knows("retroterm"));
        assert!(c.add("retroterm"));
        assert!(c.knows("retroterm") && c.knows("Retroterm"));
        assert!(!c.add("two words"), "one word at a time");
        assert!(!c.add(""));
        let text = c.personal_text();
        let mut again = Checker::default();
        again.load_personal(&text);
        assert!(again.knows("retroterm"));
        assert_eq!(
            again.suggest("retrotrem", 3).first().map(String::as_str),
            Some("retroterm")
        );

        assert!(!c.knows("Zorbly"));
        c.ignore("Zorbly");
        assert!(c.knows("Zorbly"));
        c.forget_ignored();
        assert!(!c.knows("Zorbly"));
        assert!(c.remove("retroterm"));
        assert!(!c.knows("retroterm"));
    }

    #[test]
    fn check_finds_the_wrong_words() {
        let c = Checker::default();
        let text = "Teh color of the center is wierd, isn\u{2019}t it?";
        let wrong: Vec<&str> = c.check(text).into_iter().map(|r| &text[r]).collect();
        assert_eq!(wrong, ["Teh", "wierd"]);
    }

    #[test]
    fn distance_weights() {
        assert!(distance("teh", "the") < distance("teh", "ten") + 0.01);
        assert!(distance("occured", "occurred") < 0.5);
        assert!(distance("cst", "cat") < distance("cmt", "cat"), "s is next to a");
    }
}
