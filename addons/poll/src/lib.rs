//! A sample add-on: a poll (M7 step 7.6).
//!
//! The admin sets the question and its answers in the settings. On a
//! screen, `Generated(plugin: "poll", args: "x y width")` makes the
//! voting form for a member who has not voted (a choice and a Vote button
//! that sends the form back here), and the results as bars for everyone
//! else. Screens can use `{poll.question}`, `{poll.votes}`,
//! `{poll.leading}` and `poll.voted` in conditions.
//!
//! What it shows: settings, values, generated items, a form handler and
//! storage, with no capabilities beyond those every add-on has.

use std::cell::RefCell;

thea_addon_sdk::wit_bindgen::generate!({
    inline: "
        package thea:poll;
        world poll {
            include theabbs:addon/base@1.1.0;
            export theabbs:addon/values@1.1.0;
            export theabbs:addon/generator@1.1.0;
            export theabbs:addon/form-handler@1.1.0;
        }
    ",
    path: "../../crates/thea-addon/wit",
    world: "thea:poll/poll",
    runtime_path: "thea_addon_sdk::wit_bindgen::rt",
    generate_all,
});

use exports::theabbs::addon::form_handler::Reply;
use exports::theabbs::addon::{form_handler, generator, lifecycle, values};
use theabbs::addon::types::{Value, Visitor};
use theabbs::addon::{log, storage};

struct Poll {
    question: String,
    answers: Vec<String>,
    /// Names this question and its answers in storage, so a new poll
    /// starts from nothing and an old one comes back with its votes.
    id: String,
}

thread_local! {
    static POLL: RefCell<Poll> = const { RefCell::new(Poll {
        question: String::new(),
        answers: Vec::new(),
        id: String::new(),
    }) };
}

/// FNV-1a, as hex: short and steady from one run to the next.
fn fingerprint(text: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

impl Poll {
    fn count(&self, i: usize) -> i64 {
        storage::get(&format!("{}:{i}", self.id))
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    }

    fn counts(&self) -> Vec<i64> {
        (0..self.answers.len()).map(|i| self.count(i)).collect()
    }

    fn voted(&self, member: i64) -> bool {
        storage::get_member(member, &format!("voted:{}", self.id)).is_some()
    }

    fn leading(&self) -> String {
        let counts = self.counts();
        let top = counts.iter().copied().max().unwrap_or(0);
        if top == 0 {
            return String::new();
        }
        counts
            .iter()
            .position(|&c| c == top)
            .map(|i| self.answers[i].clone())
            .unwrap_or_default()
    }

    /// The form: a choice and a button that sends it here.
    fn form(&self, x: i32, y: i32, w: i32) -> Vec<String> {
        let answers: Vec<String> = self.answers.iter().map(|a| format!("{a:?}")).collect();
        vec![
            text((x, y, w, 40), &self.question, 30, "white"),
            format!(
                "Field(id: \"answer\", rect: ({x}, {}, {}, 52), kind: Choice([{}]), label: \"Your answer\")",
                y + 60,
                (w - 220).max(200),
                answers.join(", ")
            ),
            format!(
                "Button(rect: ({}, {}, 200, 52), style: Raised(caption: \"&Vote\"), actions: [Submit(to: \"poll\")])",
                x + (w - 200).max(220),
                y + 60
            ),
        ]
    }

    /// The results, a bar for each answer.
    fn results(&self, x: i32, y: i32, w: i32, note: &str) -> Vec<String> {
        let counts = self.counts();
        let total: i64 = counts.iter().sum();
        let mut items = vec![text((x, y, w, 40), &self.question, 30, "white")];
        let label_w = w / 3;
        let bar_w = w - label_w - 160;
        for (i, (answer, &n)) in self.answers.iter().zip(&counts).enumerate() {
            let row = y + 60 + 54 * i as i32;
            let filled = if total > 0 {
                (bar_w as i64 * n / total) as i32
            } else {
                0
            };
            let percent = if total > 0 { n * 100 / total } else { 0 };
            items.push(text((x, row, label_w - 10, 40), answer, 24, "white"));
            items.push(format!(
                "Rect(rect: ({}, {}, {bar_w}, 36), pen: Some(Pen(color: \"#5080c0\", width: 1)), fill: Solid(\"#102040\"))",
                x + label_w,
                row + 2
            ));
            if filled > 0 {
                items.push(format!(
                    "Rect(rect: ({}, {}, {filled}, 36), fill: Solid(\"gold\"))",
                    x + label_w,
                    row + 2
                ));
            }
            items.push(text(
                (x + label_w + bar_w + 12, row, 148, 40),
                &format!("{n} ({percent}%)"),
                24,
                "#c0d8ff",
            ));
        }
        let below = y + 70 + 54 * self.answers.len() as i32;
        let votes = if total == 1 {
            "1 vote".to_string()
        } else {
            format!("{total} votes")
        };
        let line = if note.is_empty() {
            votes
        } else {
            format!("{votes}. {note}")
        };
        items.push(text((x, below, w, 36), &line, 22, "#c0d8ff"));
        items
    }
}

fn text(r: (i32, i32, i32, i32), t: &str, size: i32, color: &str) -> String {
    format!(
        "Text(rect: ({}, {}, {}, {}), text: {t:?}, font: Font(face: \"sans\", size: (0, {size}), style: []), color: {color:?}, wrap: true)",
        r.0, r.1, r.2, r.3
    )
}

struct Plugin;

impl lifecycle::Guest for Plugin {
    fn init(settings: Vec<(String, String)>) -> Result<(), String> {
        let setting = |key: &str| {
            settings
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.trim().to_string())
                .unwrap_or_default()
        };
        let question = setting("question");
        let answers: Vec<String> = setting("answers")
            .split('|')
            .map(|a| a.trim().to_string())
            .filter(|a| !a.is_empty())
            .collect();
        if question.is_empty() {
            return Err("the poll has no question".into());
        }
        if !(2..=8).contains(&answers.len()) {
            return Err("a poll has two to eight answers, with | between them".into());
        }
        let id = fingerprint(&format!("{question}\n{}", answers.join("\n")));
        log::info(&format!("the poll is {question:?}"));
        POLL.with(|p| {
            *p.borrow_mut() = Poll {
                question,
                answers,
                id,
            }
        });
        Ok(())
    }

    fn shutdown() {}
}

impl values::Guest for Plugin {
    fn get(visitor: Visitor, name: String) -> Option<Value> {
        POLL.with(|p| {
            let p = p.borrow();
            match name.as_str() {
                "question" => Some(Value::Text(p.question.clone())),
                "voted" => Some(Value::YesNo(visitor.member.is_some_and(|m| p.voted(m.id)))),
                "votes" => Some(Value::Number(p.counts().iter().sum())),
                "leading" => Some(Value::Text(p.leading())),
                _ => None,
            }
        })
    }

    fn call(_visitor: Visitor, name: String, _args: Vec<Value>) -> Result<Value, String> {
        Err(format!("no function {name}"))
    }
}

impl generator::Guest for Plugin {
    fn generate(visitor: Visitor, args: String) -> Result<String, String> {
        let numbers: Vec<i32> = args.split_whitespace().filter_map(|n| n.parse().ok()).collect();
        let (x, y, w) = match numbers[..] {
            [x, y, w] => (x, y, w.max(600)),
            _ => (100, 300, 1000),
        };
        POLL.with(|p| {
            let p = p.borrow();
            let items = match &visitor.member {
                Some(m) if !p.voted(m.id) => p.form(x, y, w),
                Some(_) => p.results(x, y, w, "Thank you for voting."),
                None => p.results(x, y, w, "Members vote."),
            };
            Ok(format!("[{}]", items.join(", ")))
        })
    }
}

impl form_handler::Guest for Plugin {
    fn submit(visitor: Visitor, fields: Vec<(String, String)>) -> Result<Reply, String> {
        let Some(member) = visitor.member else {
            return Err("Sign in as a member to vote.".into());
        };
        POLL.with(|p| {
            let p = p.borrow();
            if p.voted(member.id) {
                return Err("You have voted in this poll already.".into());
            }
            let said = fields
                .iter()
                .find(|(k, _)| k == "answer")
                .map(|(_, v)| v.trim())
                .unwrap_or("");
            // The answer's words, or its number from 1.
            let i = p
                .answers
                .iter()
                .position(|a| a.eq_ignore_ascii_case(said))
                .or_else(|| said.parse::<usize>().ok().and_then(|n| n.checked_sub(1)))
                .filter(|&i| i < p.answers.len())
                .ok_or_else(|| "Pick an answer first.".to_string())?;
            storage::set_member(member.id, &format!("voted:{}", p.id), &i.to_string())?;
            storage::set(&format!("{}:{i}", p.id), &(p.count(i) + 1).to_string())?;
            Ok(Reply::Say("Thank you for voting.".into()))
        })
    }
}

export!(Plugin);
