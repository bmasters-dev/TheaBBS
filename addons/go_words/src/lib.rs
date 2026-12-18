//! Go Words: type a word to go straight to a screen (D-120).
//!
//! The admin keeps the words in the `words` setting, `word=screen` with
//! semicolons between: `home=main; home.com=main`. Words may hold dots.
//! Members type a word, or its first letters when only one word starts
//! so, in a box or field on any screen
//! (`Generated(plugin: "go_words", args: "box")`), or pick one from the
//! list (`args: "list"`, or the add-on's own window).
//!
//! A word for a screen that isn't there does nothing but log a warning on
//! the board, so the admin should try each word once. Guests can't be
//! sent anywhere by an add-on; they are asked to sign in.

use std::collections::BTreeMap;
use theabbs_addon::screen::{Items, Look, Screen, quote};
use theabbs_addon::{
    Addon, Fields, Input, Reply, Session, Settings, Value, Visitor, export, log, screens, ui,
};

/// A go word and the screen it goes to.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Word {
    word: String,
    screen: String,
}

/// Reads `word=screen; word=screen`, skipping what makes no sense; the
/// first of two same words wins.
fn parse(text: &str) -> Vec<Word> {
    let mut words: Vec<Word> = Vec::new();
    for part in text.split([';', '\n']) {
        let Some((word, screen)) = part.split_once('=') else {
            continue;
        };
        let word = word.trim().to_lowercase();
        let screen = screen.trim().to_string();
        let fine = |s: &str, extra: &[char]| {
            !s.is_empty() && s.len() <= 40 && s.chars().all(|c| c.is_alphanumeric() || extra.contains(&c))
        };
        if fine(&word, &[' ', '-', '_', '.'])
            && fine(&screen, &['_', '-', '/'])
            && !words.iter().any(|w| w.word == word)
        {
            words.push(Word { word, screen });
        }
    }
    words.sort_by(|a, b| a.word.cmp(&b.word));
    words
}

/// What `typed` goes to: the word itself, or the one word it begins.
/// Failing that, the same with dots, dashes, underscores and spaces left
/// out on both sides: a window hears no punctuation keys, so "homecom"
/// finds home.com there. Otherwise what it might have meant: none, or
/// several.
fn find<'a>(words: &'a [Word], typed: &str) -> Result<&'a Word, Vec<&'a Word>> {
    let typed = typed.trim().to_lowercase();
    if typed.is_empty() {
        return Err(Vec::new());
    }
    let squash = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let squashed = squash(&typed);
    let tries: [&dyn Fn(&Word) -> bool; 4] = [
        &|w| w.word == typed,
        &|w| w.word.starts_with(&typed),
        &|w| !squashed.is_empty() && squash(&w.word) == squashed,
        &|w| !squashed.is_empty() && squash(&w.word).starts_with(&squashed),
    ];
    let mut maybe = Vec::new();
    for found in tries {
        let these: Vec<&Word> = words.iter().filter(|w| found(w)).collect();
        match these[..] {
            [one] => return Ok(one),
            [] => {}
            _ if maybe.is_empty() => maybe = these,
            _ => {}
        }
    }
    Err(maybe)
}

/// What to say when `typed` isn't a word.
fn not_found(words: &[Word], typed: &str, maybe: &[&Word]) -> String {
    let list = |ws: Vec<&str>| ws.join(", ");
    if typed.trim().is_empty() {
        format!(
            "Type a go word: {}.",
            list(words.iter().map(|w| w.word.as_str()).collect())
        )
    } else if maybe.is_empty() {
        format!(
            "There's no go word \"{}\". Try one of: {}.",
            typed.trim(),
            list(words.iter().map(|w| w.word.as_str()).collect())
        )
    } else {
        format!(
            "\"{}\" could be {}: type more of it.",
            typed.trim(),
            list(maybe.iter().map(|w| w.word.as_str()).collect())
        )
    }
}

pub struct GoWords {
    words: Vec<Word>,
    /// What each open window has typed, and what it says back.
    typing: BTreeMap<Session, (bool, String, String)>,
}

impl GoWords {
    /// The box: a field and a Go button that sends it here.
    fn input_box(x: i32, y: i32, w: u32) -> Items {
        let mut items = GoWords::field(x, y, w.saturating_sub(120));
        items.raw(format!(
            "Button(rect: ({}, {y}, 110, 48), style: Raised(caption: \"Go\"), tip: \"Goes to the screen of the word typed\", actions: [Submit(to: \"go_words\")])",
            x + w as i32 - 110
        ));
        items
    }

    /// Just the field: Enter sends it. Enter presses the screen's first
    /// button that sends a form, so an invisible one lies under the field.
    fn field(x: i32, y: i32, w: u32) -> Items {
        let mut items = Items::new();
        items
            .raw(format!(
                "Button(rect: ({x}, {y}, {w}, 48), style: Hotspot, label: \"Go\", actions: [Submit(to: \"go_words\")])"
            ))
            .raw(format!(
                "Field(id: \"word\", rect: ({x}, {y}, {w}, 48), kind: Text(max: 40), label: \"Go word\")"
            ));
        items
    }

    /// Every word as a button that goes there, in columns.
    fn list(&self, x: i32, y: i32, w: u32) -> Items {
        let mut items = Items::new();
        let per_row = (w / 170).max(1) as usize;
        for (i, word) in self.words.iter().enumerate() {
            let bx = x + 170 * (i % per_row) as i32;
            let by = y + 54 * (i / per_row) as i32;
            items.raw(format!(
                "Button(rect: ({bx}, {by}, 160, 46), style: Raised(caption: {}), tip: {}, actions: [Goto({})])",
                quote(&word.word),
                quote(&format!("Goes to {}", word.screen)),
                quote(&word.screen)
            ));
        }
        items
    }

    fn screen(&self, session: Session) -> Screen {
        let mut s = Screen::new("Go Words", 720, 560);
        s.background("#1e2a38");
        s.text_with(
            (30, 18, 660, 46),
            "Go Words",
            &Look::new(34, "#ffd27a").bold().shadow(),
        );
        let Some((member, typed, said)) = self.typing.get(&session) else {
            return s;
        };
        if !member {
            s.text(
                (30, 80, 660, 60),
                "Go words are for members: sign in to use them.",
                22,
                "white",
            );
            return s;
        }
        s.text(
            (30, 70, 660, 28),
            "Type a word and press Enter, or click one below.",
            18,
            "#b8c8d8",
        );
        s.round_rect((30, 108, 660, 52), 8, "#2e3e52");
        s.text_with(
            (46, 114, 630, 40),
            &format!("{typed}_"),
            &Look::new(28, "white").face("monospace"),
        );
        if !said.is_empty() {
            s.text((30, 168, 660, 30), said, 17, "#ffd27a");
        }
        let per_row = 4;
        for (i, word) in self.words.iter().enumerate() {
            let bx = 30 + 170 * (i % per_row) as i32;
            let by = 210 + 54 * (i / per_row) as i32;
            if by > 500 {
                break;
            }
            s.button((bx, by, 160, 46), &word.word, &format!("w{i}"));
        }
        s.any_key();
        s
    }

    fn show(&self, session: Session) {
        if let Err(e) = ui::show(session, &self.screen(session)) {
            log::warn(&format!("go words could not draw: {e}"));
        }
    }

    fn go(&mut self, session: Session, screen: &str) {
        match screens::goto(session, screen) {
            // Gone: the window has done its job.
            Ok(()) => {
                self.typing.remove(&session);
                ui::close(session);
            }
            Err(e) => {
                if let Some((_, _, said)) = self.typing.get_mut(&session) {
                    *said = e;
                }
                self.show(session);
            }
        }
    }
}

impl Addon for GoWords {
    fn init(settings: &Settings) -> Result<GoWords, String> {
        let words = parse(&settings.text("words", ""));
        if words.is_empty() {
            log::warn("go words has no words: set them as word=screen; word=screen");
        }
        Ok(GoWords {
            words,
            typing: BTreeMap::new(),
        })
    }

    fn open(&mut self, visitor: &Visitor, _args: &str) -> Result<(), String> {
        self.typing.insert(
            visitor.session,
            (visitor.member.is_some(), String::new(), String::new()),
        );
        self.show(visitor.session);
        Ok(())
    }

    fn input(&mut self, session: Session, input: Input) {
        match input {
            Input::Click(name) => {
                let picked = name
                    .strip_prefix('w')
                    .and_then(|i| i.parse::<usize>().ok())
                    .and_then(|i| self.words.get(i))
                    .map(|w| w.screen.clone());
                if let Some(screen) = picked {
                    return self.go(session, &screen);
                }
            }
            Input::Key(key) => {
                let Some((true, typed, said)) = self.typing.get_mut(&session) else {
                    return;
                };
                match key.as_str() {
                    "Enter" => {
                        let typed = std::mem::take(typed);
                        match find(&self.words, &typed) {
                            Ok(w) => {
                                let screen = w.screen.clone();
                                said.clear();
                                return self.go(session, &screen);
                            }
                            Err(maybe) => *said = not_found(&self.words, &typed, &maybe),
                        }
                    }
                    "Backspace" | "Delete" => {
                        typed.pop();
                    }
                    "Escape" => typed.clear(),
                    k if (k.chars().count() == 1 || k == "Space") && typed.len() < 40 => {
                        let c = match k {
                            "Space" => ' ',
                            k => k.chars().next().unwrap_or(' ').to_ascii_lowercase(),
                        };
                        if c.is_alphanumeric() || " -_.".contains(c) {
                            typed.push(c);
                        }
                    }
                    _ => return,
                }
            }
        }
        self.show(session);
    }

    fn close(&mut self, session: Session) {
        self.typing.remove(&session);
    }

    fn value(&mut self, _visitor: &Visitor, name: &str) -> Option<Value> {
        (name == "count").then_some(Value::Number(self.words.len() as i64))
    }

    /// `Generated(plugin: "go_words", args: "field [x y width]")` makes a
    /// field where Enter goes; `"box [x y width]"` the field and a Go
    /// button; `"list [x y width]"` the words as buttons.
    fn generate(&mut self, _visitor: &Visitor, args: &str) -> Result<Items, String> {
        let mut words = args.split_whitespace();
        let what = words.next().unwrap_or("box").to_lowercase();
        let n: Vec<i32> = words.filter_map(|n| n.parse().ok()).collect();
        let (x, y, w) = match n[..] {
            [x, y, w] => (x, y, w.max(if what == "field" { 120 } else { 240 }) as u32),
            _ => (100, 300, 500),
        };
        match what.as_str() {
            "field" => Ok(GoWords::field(x, y, w)),
            "box" => Ok(GoWords::input_box(x, y, w)),
            "list" => Ok(self.list(x, y, w)),
            other => Err(format!("go words draws a field, a box or a list, not {other:?}")),
        }
    }

    fn submit(&mut self, visitor: &Visitor, fields: &Fields) -> Result<Reply, String> {
        if visitor.member.is_none() {
            return Ok(Reply::Say(
                "Go words are for members: sign in to use them.".into(),
            ));
        }
        let typed = fields.get("word").unwrap_or("");
        Ok(match find(&self.words, typed) {
            Ok(w) => Reply::Goto(w.screen.clone()),
            Err(maybe) => Reply::Say(not_found(&self.words, typed, &maybe)),
        })
    }
}

export!(GoWords);

#[cfg(test)]
mod tests {
    use super::*;
    use theabbs_addon::pretend::Board;

    const WORDS: &str = "games=games; Gallery = pictures; help=help_desk; Home.com=main; mail=mail; bad word!=x; mail=elsewhere";

    #[test]
    fn words_are_read_and_found_by_their_start() {
        let w = parse(WORDS);
        let names: Vec<&str> = w.iter().map(|w| w.word.as_str()).collect();
        assert_eq!(names, ["gallery", "games", "help", "home.com", "mail"]);
        assert_eq!(find(&w, "home.COM").map(|w| w.screen.as_str()), Ok("main"));
        assert_eq!(find(&w, "homecom").map(|w| w.screen.as_str()), Ok("main"));
        assert_eq!(
            find(&w, "home").map(|w| w.word.as_str()),
            Ok("home.com"),
            "the one word it begins"
        );
        assert_eq!(find(&w, "GAMES").map(|w| w.screen.as_str()), Ok("games"));
        assert_eq!(find(&w, "he").map(|w| w.screen.as_str()), Ok("help_desk"));
        assert_eq!(
            find(&w, "mail").map(|w| w.screen.as_str()),
            Ok("mail"),
            "the first mail wins"
        );
        assert_eq!(find(&w, "ga").map_err(|m| m.len()), Err(2));
        assert_eq!(find(&w, "zebra").map_err(|m| m.len()), Err(0));
    }

    #[test]
    fn the_box_goes_or_says_why_not() {
        let mut board = Board::<GoWords>::start(&[("words", WORDS)]).expect("starts");
        let ann = board.member("Ann");
        let a = board.visit(&ann);
        let drawn = board.generate(&a, "box 40 200 500").expect("draws");
        assert!(drawn.contains("Submit(to: \"go_words\")"), "{drawn}");
        assert_eq!(
            board.submit(&a, &[("word", "Help")]),
            Ok(Reply::Goto("help_desk".into()))
        );
        match board.submit(&a, &[("word", "ga")]) {
            Ok(Reply::Say(s)) => assert!(s.contains("gallery, games"), "{s}"),
            other => panic!("{other:?}"),
        }
        match board.submit(&a, &[("word", "zebra")]) {
            Ok(Reply::Say(s)) => assert!(
                s.contains("Try one of: gallery, games, help, home.com, mail"),
                "{s}"
            ),
            other => panic!("{other:?}"),
        }
        let g = board.guest();
        assert!(matches!(board.submit(&g, &[("word", "help")]), Ok(Reply::Say(s)) if s.contains("sign in")));
        let field = board.generate(&a, "field 40 200 300").expect("draws");
        assert!(field.contains("Hotspot") && !field.contains("Raised"), "{field}");
        assert!(
            field.find("Hotspot") < field.find("Field("),
            "the field lies on top: {field}"
        );
        let list = board.generate(&a, "list 40 300 700").expect("draws");
        assert!(list.contains("Goto(\"pictures\")"), "{list}");
        assert_eq!(board.value(&a, "count"), Some(Value::Number(5)));
    }

    #[test]
    fn the_window_takes_typing_and_clicks() {
        let mut board = Board::<GoWords>::start(&[("words", WORDS)]).expect("starts");
        let ann = board.member("Ann");
        let a = board.visit(&ann);
        board.open(&a, "").expect("opens");
        for k in ["h", "e", "Enter"] {
            board.key(&a, k);
        }
        assert_eq!(board.went_to(&a), Some("help_desk".to_string()));
        assert!(!board.is_open(&a), "a jump closes the window");
        board.open(&a, "").expect("opens");
        for k in ["x", "Enter"] {
            board.key(&a, k);
        }
        assert!(board.screen(&a).expect("drawn").contains("no go word"));
        // The terminal sends a window letters, not dots, in upper case.
        for k in ["H", "O", "M", "E", "C", "O", "M", "Enter"] {
            board.key(&a, k);
        }
        assert_eq!(board.went_to(&a), Some("main".to_string()));
        board.open(&a, "").expect("opens");
        board.click(&a, "w1");
        assert_eq!(board.went_to(&a), Some("games".to_string()));
    }
}
