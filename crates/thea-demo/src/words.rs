//! English-sounding gibberish: real words in plausible grammar that mean
//! little ("The quiet folder kept its promise to the morning glass, and
//! nobody minded the extra clouds."). Sentence templates and word lists,
//! with a vocabulary of its own for each forum so Cloud Watching talks of
//! skies and the Music Lounge of songs.

use crate::rng::Rng;

/// What a piece of text is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Topic {
    General,
    Skies,
    Music,
    Pixels,
    Tech,
    Swap,
}

impl Topic {
    pub const ALL: [Topic; 6] = [
        Topic::General,
        Topic::Skies,
        Topic::Music,
        Topic::Pixels,
        Topic::Tech,
        Topic::Swap,
    ];
}

const NOUNS: &[&str] = &[
    "folder",
    "window",
    "morning",
    "kettle",
    "garden",
    "promise",
    "letter",
    "ladder",
    "lantern",
    "harbor",
    "bicycle",
    "notebook",
    "pocket",
    "meadow",
    "button",
    "teacup",
    "staircase",
    "umbrella",
    "compass",
    "blanket",
    "postcard",
    "orchard",
    "river",
    "pebble",
    "doorway",
    "attic",
    "ribbon",
    "breakfast",
    "afternoon",
    "neighbor",
    "corner",
    "puzzle",
    "whistle",
    "candle",
    "porch",
    "station",
    "island",
    "wallpaper",
    "keyboard",
    "pillow",
    "sandwich",
    "bridge",
    "chimney",
    "rooftop",
    "thunder",
    "weekend",
];

const ADJECTIVES: &[&str] = &[
    "quiet", "extra", "gentle", "bright", "patient", "silver", "round", "careful", "sleepy", "honest",
    "tiny", "golden", "friendly", "crooked", "curious", "polite", "humble", "loud", "faithful", "borrowed",
    "fresh", "glossy", "soft", "early", "late", "secret", "ordinary", "wobbly", "cheerful", "spare",
    "distant", "lucky", "brave", "old", "new", "warm", "cool", "second", "proper",
];

const VERBS_PAST: &[&str] = &[
    "kept",
    "borrowed",
    "folded",
    "painted",
    "followed",
    "answered",
    "carried",
    "polished",
    "remembered",
    "forgave",
    "visited",
    "counted",
    "watered",
    "trusted",
    "measured",
    "repeated",
    "promised",
    "noticed",
    "rearranged",
    "collected",
    "explained",
    "fixed",
    "opened",
    "misplaced",
    "admired",
    "ignored",
];

const VERBS_PRESENT: &[&str] = &[
    "keeps",
    "borrows",
    "folds",
    "paints",
    "follows",
    "answers",
    "carries",
    "polishes",
    "remembers",
    "visits",
    "counts",
    "waters",
    "trusts",
    "measures",
    "notices",
    "collects",
    "explains",
    "fixes",
    "opens",
    "admires",
    "hums at",
    "waits for",
    "leans on",
];

const VERBS_ING: &[&str] = &[
    "keeping",
    "borrowing",
    "folding",
    "painting",
    "following",
    "carrying",
    "polishing",
    "counting",
    "watering",
    "measuring",
    "collecting",
    "fixing",
    "rearranging",
    "explaining",
    "watching",
    "sorting",
];

const VERBS_INTRANSITIVE: &[&str] = &[
    "drifted", "hummed", "waited", "wandered", "settled", "sparkled", "giggled", "rattled", "glowed",
    "lingered", "wobbled", "blinked", "shrugged", "yawned", "sighed", "behaved",
];

const ADVERBS: &[&str] = &[
    "quietly",
    "gladly",
    "slowly",
    "politely",
    "suddenly",
    "happily",
    "carefully",
    "honestly",
    "mostly",
    "nearly",
    "frankly",
    "gently",
    "boldly",
    "warmly",
    "sideways",
    "twice",
];

const PREPOSITIONS: &[&str] = &[
    "over", "under", "beside", "behind", "near", "across", "around", "past", "between", "toward",
];

const TIMES: &[&str] = &[
    "this morning",
    "last night",
    "on Sunday",
    "every Tuesday",
    "after lunch",
    "before breakfast",
    "all weekend",
    "yesterday",
    "this week",
    "at teatime",
    "around midnight",
    "in the spring",
    "after the rain",
    "since Friday",
];

const OPENERS: &[&str] = &[
    "Honestly,",
    "To be fair,",
    "Funny thing,",
    "As it happens,",
    "Well,",
    "Between you and me,",
    "For what it's worth,",
    "Oddly enough,",
    "In my experience,",
    "Mind you,",
    "Then again,",
    "Still,",
];

const AGREE: &[&str] = &[
    "Agreed!",
    "Same here.",
    "This, exactly.",
    "Ha, so true.",
    "I second that.",
    "Couldn't agree more.",
    "Oh, nice one.",
    "Seconded, with sprinkles.",
    "Yes! Finally someone said it.",
    "Lovely.",
];

const THANKS: &[&str] = &[
    "Thanks for sharing!",
    "Thank you, this made my day.",
    "Much obliged.",
    "Cheers for this.",
    "Thanks, I owe you a teacup.",
    "Bookmarked, thanks.",
];

/// Nouns and adjectives a topic adds to the common ones.
fn flavor(topic: Topic) -> (&'static [&'static str], &'static [&'static str]) {
    match topic {
        Topic::General => (
            &[
                "board",
                "thread",
                "chat",
                "visit",
                "newcomer",
                "welcome",
                "cup of tea",
                "weekend",
                "hobby",
            ],
            &["cozy", "busy", "chatty", "homey"],
        ),
        Topic::Skies => (
            &[
                "cloud",
                "sky",
                "horizon",
                "sunset",
                "sunrise",
                "cumulus",
                "cirrus",
                "rainbow",
                "drizzle",
                "breeze",
                "haze",
                "fog bank",
                "thunderhead",
                "contrail",
                "halo",
                "anvil",
                "updraft",
            ],
            &[
                "fluffy",
                "towering",
                "wispy",
                "blue",
                "stormy",
                "misty",
                "pink",
                "billowing",
                "hazy",
            ],
        ),
        Topic::Music => (
            &[
                "song",
                "chorus",
                "melody",
                "bassline",
                "mixtape",
                "record",
                "synth",
                "drum loop",
                "verse",
                "album",
                "tune",
                "harmony",
                "remix",
                "playlist",
                "tracker module",
                "chord",
            ],
            &[
                "catchy", "dreamy", "funky", "mellow", "upbeat", "lo-fi", "jangly", "groovy",
            ],
        ),
        Topic::Pixels => (
            &[
                "picture",
                "palette",
                "pixel",
                "sprite",
                "sketch",
                "canvas",
                "gradient",
                "brush",
                "shadow",
                "outline",
                "highlight",
                "dither",
                "wallpaper",
                "thumbnail",
            ],
            &[
                "colorful",
                "pixelated",
                "crisp",
                "pastel",
                "shiny",
                "blurry",
                "dithered",
                "vivid",
            ],
        ),
        Topic::Tech => (
            &[
                "modem",
                "terminal",
                "cable",
                "laptop",
                "router",
                "driver",
                "update",
                "backup",
                "hard drive",
                "keyboard",
                "screen",
                "battery",
                "firmware",
                "cache",
                "fan",
            ],
            &[
                "noisy",
                "stubborn",
                "speedy",
                "vintage",
                "beige",
                "wireless",
                "overclocked",
                "sturdy",
            ],
        ),
        Topic::Swap => (
            &[
                "box",
                "cassette",
                "joystick",
                "mug",
                "poster",
                "book",
                "lamp",
                "camera",
                "record player",
                "sticker",
                "parcel",
                "cartridge",
                "postcard",
            ],
            &[
                "mint",
                "boxed",
                "used",
                "spare",
                "dusty",
                "unopened",
                "secondhand",
                "lovingly worn",
            ],
        ),
    }
}

/// Makes the gibberish.
#[derive(Debug)]
pub struct Words<'a> {
    pub rng: &'a mut Rng,
}

fn plural(noun: &str) -> String {
    if noun.contains(' ') {
        let (head, last) = noun.rsplit_once(' ').unwrap_or(("", noun));
        return format!("{head} {}", plural(last));
    }
    if let Some(stem) = noun.strip_suffix('y')
        && !stem.ends_with(['a', 'e', 'i', 'o', 'u'])
    {
        return format!("{stem}ies");
    }
    if noun.ends_with('s') || noun.ends_with("sh") || noun.ends_with("ch") || noun.ends_with('x') {
        return format!("{noun}es");
    }
    format!("{noun}s")
}

fn article(word: &str) -> &'static str {
    match word.chars().next() {
        Some('a' | 'e' | 'i' | 'o' | 'u') => "an",
        _ => "a",
    }
}

/// The first letter in capitals.
pub fn capital(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

impl Words<'_> {
    fn noun(&mut self, topic: Topic) -> String {
        let (extra, _) = flavor(topic);
        // The topic's own words come up more often than their share.
        if self.rng.chance(0.55) {
            self.rng.pick(extra).to_string()
        } else {
            self.rng.pick(NOUNS).to_string()
        }
    }

    fn adj(&mut self, topic: Topic) -> String {
        let (_, extra) = flavor(topic);
        if self.rng.chance(0.4) {
            self.rng.pick(extra).to_string()
        } else {
            self.rng.pick(ADJECTIVES).to_string()
        }
    }

    fn a(&mut self, topic: Topic) -> String {
        let adj = self.adj(topic);
        let noun = self.noun(topic);
        format!("{} {adj} {noun}", article(&adj))
    }

    fn the(&mut self, topic: Topic) -> String {
        if self.rng.chance(0.6) {
            let adj = self.adj(topic);
            let noun = self.noun(topic);
            format!("the {adj} {noun}")
        } else {
            format!("the {}", self.noun(topic))
        }
    }

    fn some(&mut self, topic: Topic) -> String {
        let n = self.noun(topic);
        if self.rng.chance(0.5) {
            format!("{} {}", self.adj(topic), plural(&n))
        } else {
            plural(&n)
        }
    }

    fn pick(&mut self, list: &[&str]) -> String {
        self.rng.pick(list).to_string()
    }

    /// One sentence.
    pub fn sentence(&mut self, topic: Topic) -> String {
        let s = match self.rng.below(16) {
            0 => format!(
                "{} {} {}, and nobody minded {}.",
                self.the(topic),
                self.pick(VERBS_PAST),
                self.the(topic),
                self.some(topic)
            ),
            1 => format!(
                "{} {} {} {}.",
                self.the(topic),
                self.pick(VERBS_INTRANSITIVE),
                self.pick(ADVERBS),
                {
                    let p = self.pick(PREPOSITIONS);
                    format!("{p} {}", self.the(topic))
                }
            ),
            2 => format!(
                "I {} {} {}, and it {} {}.",
                self.pick(VERBS_PAST),
                self.a(topic),
                self.pick(TIMES),
                self.pick(VERBS_INTRANSITIVE),
                self.pick(ADVERBS)
            ),
            3 => format!(
                "{} {} {} {}.",
                self.pick(OPENERS),
                self.the(topic),
                self.pick(VERBS_PRESENT),
                self.the(topic)
            ),
            4 => format!(
                "Has anyone tried {} {} {}?",
                self.pick(VERBS_ING),
                self.the(topic),
                self.pick(TIMES)
            ),
            5 => format!(
                "The trick is {} {} before {} {}.",
                self.pick(VERBS_ING),
                self.some(topic),
                self.the(topic),
                self.pick(VERBS_INTRANSITIVE)
            ),
            6 => format!("What {}!", self.a(topic)),
            7 => format!(
                "My {} {} {} {}, which says a lot about {}.",
                self.noun(topic),
                self.pick(VERBS_PAST),
                self.the(topic),
                self.pick(TIMES),
                self.some(topic)
            ),
            8 => format!(
                "{} is just {} with {} manners.",
                capital(&self.the(topic)),
                self.a(topic),
                self.adj(topic)
            ),
            9 => format!(
                "If {} {} {}, I'd call it {}.",
                self.the(topic),
                self.pick(VERBS_INTRANSITIVE),
                self.pick(ADVERBS),
                self.a(topic)
            ),
            10 => format!(
                "Somewhere {} {} there is {} that {} {}.",
                self.pick(PREPOSITIONS),
                self.the(topic),
                self.a(topic),
                self.pick(VERBS_PRESENT),
                self.some(topic)
            ),
            11 => format!(
                "I'm not saying {} {} {}, but {} {} {}.",
                self.the(topic),
                self.pick(VERBS_PAST),
                self.the(topic),
                self.the(topic),
                self.pick(VERBS_INTRANSITIVE),
                self.pick(TIMES)
            ),
            12 => format!(
                "Nothing beats {} {} {}.",
                self.some(topic),
                self.pick(PREPOSITIONS),
                self.the(topic)
            ),
            13 => format!(
                "{} {} {} kept its promise to {}.",
                self.pick(OPENERS),
                self.the(topic),
                self.pick(TIMES),
                self.the(topic)
            ),
            14 => format!(
                "Every {} deserves {}, if you ask me.",
                self.noun(topic),
                self.a(topic)
            ),
            _ => format!(
                "Should {} be {} or {}?",
                self.the(topic),
                self.adj(topic),
                self.adj(topic)
            ),
        };
        capital(s.trim())
    }

    /// A few sentences.
    pub fn paragraph(&mut self, topic: Topic, sentences: usize) -> String {
        (0..sentences.max(1))
            .map(|_| self.sentence(topic))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// A topic's title.
    pub fn title(&mut self, topic: Topic) -> String {
        let t = match self.rng.below(10) {
            0 => format!("{} {}", capital(&self.adj(topic)), plural(&self.noun(topic))),
            1 => format!("Anyone else {} {}?", self.pick(VERBS_ING), self.some(topic)),
            2 => format!("The {} thread", self.noun(topic)),
            3 => format!("{} of the week", capital(&self.noun(topic))),
            4 => format!("Help with my {} {}", self.adj(topic), self.noun(topic)),
            5 => format!("{} {}", capital(&self.some(topic)), self.pick(TIMES)),
            6 => format!("Is {} too {}?", self.the(topic), self.adj(topic)),
            7 => format!("Thoughts on {}", self.some(topic)),
            8 => format!("My {} {} {}", self.adj(topic), self.noun(topic), {
                let p = self.pick(PREPOSITIONS);
                format!("{p} {}", self.the(topic))
            }),
            _ => format!("{} and {}", capital(&self.some(topic)), self.some(topic)),
        };
        crate::words::capital(&t)
    }

    /// A short reply that agrees or thanks.
    pub fn nod(&mut self) -> String {
        if self.rng.chance(0.5) {
            self.pick(AGREE)
        } else {
            self.pick(THANKS)
        }
    }

    /// A forum message as Markdown: plain paragraphs mostly, now and then
    /// bold words, a list, or a quote of `quoting`.
    pub fn post(&mut self, topic: Topic, quoting: Option<(&str, &str)>) -> String {
        let mut parts = Vec::new();
        if let Some((who, text)) = quoting {
            let first = text
                .split_inclusive(['.', '!', '?'])
                .next()
                .unwrap_or(text)
                .trim();
            parts.push(format!("> **{who}:** {first}"));
        }
        let short = self.rng.chance(0.25);
        if short {
            let n = self.nod();
            parts.push(format!("{n} {}", self.sentence(topic)));
            return parts.join("\n\n");
        }
        let paras = self.rng.range(1, 3) as usize;
        for i in 0..paras {
            let n = self.rng.range(1, 4) as usize;
            let mut p = self.paragraph(topic, n);
            if i == 0 && self.rng.chance(0.15) {
                let bold = format!("{} {}", self.adj(topic), self.noun(topic));
                p = format!("**{}!** {p}", capital(&bold));
            }
            parts.push(p);
        }
        if self.rng.chance(0.12) {
            let k = self.rng.range(3, 5);
            let lead = format!(
                "{} things I learned about {}:",
                capital(&number(k)),
                self.some(topic)
            );
            let mut list = vec![lead, String::new()];
            for _ in 0..k {
                let item = format!("{} {}", capital(&self.pick(VERBS_ING)), self.the(topic));
                list.push(format!("- {item}"));
            }
            parts.push(list.join("\n"));
        }
        if self.rng.chance(0.1) {
            parts.push(format!("*{}*", self.sentence(topic)));
        }
        parts.join("\n\n")
    }

    /// A line said in a chat room.
    pub fn chat_line(&mut self, topic: Topic) -> String {
        match self.rng.below(9) {
            0 => self.nod(),
            1 => format!("lol, {}", self.sentence(topic).to_lowercase()),
            2 => format!("anyone seen {} {}?", self.the(topic), self.pick(TIMES)),
            3 => format!("{} :)", self.sentence(topic)),
            4 => self.pick(&[
                "brb, kettle",
                "back!",
                "ha!",
                "same",
                "oh nice",
                "hmm",
                "true true",
                "yes!",
            ]),
            _ => self.sentence(topic),
        }
    }

    /// A chat action (`/me`), without the name.
    pub fn chat_action(&mut self, topic: Topic) -> String {
        match self.rng.below(4) {
            0 => format!("waves at {}", self.the(topic)),
            1 => format!(
                "{} {}",
                self.pick(&["pours", "offers", "passes around"]),
                self.a(topic)
            ),
            2 => format!("{} {}", self.pick(VERBS_INTRANSITIVE), self.pick(ADVERBS)),
            _ => format!("is {} {}", self.pick(VERBS_ING), self.some(topic)),
        }
    }
}

fn number(n: i64) -> String {
    match n {
        2 => "two",
        3 => "three",
        4 => "four",
        5 => "five",
        _ => "some",
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plurals_and_articles() {
        assert_eq!(plural("cloud"), "clouds");
        assert_eq!(plural("sky"), "skies");
        assert_eq!(plural("day"), "days");
        assert_eq!(plural("box"), "boxes");
        assert_eq!(plural("fog bank"), "fog banks");
        assert_eq!(article("umbrella"), "an");
        assert_eq!(article("cloud"), "a");
        assert_eq!(capital("hello"), "Hello");
    }

    #[test]
    fn sentences_look_like_sentences() {
        let mut rng = Rng::new(3);
        let mut w = Words { rng: &mut rng };
        for topic in Topic::ALL {
            for _ in 0..200 {
                let s = w.sentence(topic);
                assert!(s.chars().next().is_some_and(char::is_uppercase), "{s}");
                assert!(s.ends_with(['.', '!', '?']), "{s}");
                assert!(!s.contains("  "), "{s}");
                let t = w.title(topic);
                assert!(!t.is_empty() && t.chars().count() <= 100, "{t}");
            }
        }
    }

    #[test]
    fn the_same_seed_writes_the_same_words() {
        let (mut a, mut b) = (Rng::new(11), Rng::new(11));
        let x = Words { rng: &mut a }.paragraph(Topic::Skies, 5);
        let y = Words { rng: &mut b }.paragraph(Topic::Skies, 5);
        assert_eq!(x, y);
    }

    #[test]
    fn topics_have_their_own_words() {
        let mut rng = Rng::new(5);
        let mut w = Words { rng: &mut rng };
        let skies = w.paragraph(Topic::Skies, 60);
        let music = w.paragraph(Topic::Music, 60);
        assert!(
            ["cloud", "sky", "sunset", "horizon"]
                .iter()
                .any(|x| skies.contains(x))
        );
        assert!(
            ["song", "melody", "chorus", "album"]
                .iter()
                .any(|x| music.contains(x))
        );
    }

    #[test]
    fn posts_are_rich_text_that_checks() {
        let mut rng = Rng::new(9);
        let mut w = Words { rng: &mut rng };
        for i in 0..300 {
            let md = w.post(
                Topic::Pixels,
                (i % 3 == 0).then_some(("Nimbus", "A fine day. More words.")),
            );
            let doc = thea_rtext::from_markdown(&md);
            assert!(thea_rtext::check(&doc).is_ok(), "{md}");
            assert!(!thea_rtext::plain(&doc).trim().is_empty());
        }
    }
}
