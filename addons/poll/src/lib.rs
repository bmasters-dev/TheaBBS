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

use theabbs_addon::screen::{Items, Look};
use theabbs_addon::{Addon, Fields, Reply, Settings, Value, Visitor, export, log, storage};

pub struct Poll {
    question: String,
    answers: Vec<String>,
    /// Names this question and its answers in storage, so a new poll
    /// starts from nothing and an old one comes back with its votes.
    id: String,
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

/// A rectangle from signed sizes, as the layout works them out.
fn at(x: i32, y: i32, w: i32, h: i32) -> (i32, i32, u32, u32) {
    (x, y, w.max(0) as u32, h.max(0) as u32)
}

impl Poll {
    fn count(&self, i: usize) -> i64 {
        storage::get(&format!("{}:{i}", self.id)).unwrap_or(0)
    }

    fn counts(&self) -> Vec<i64> {
        (0..self.answers.len()).map(|i| self.count(i)).collect()
    }

    fn voted(&self, member: i64) -> bool {
        storage::get_member::<serde_json::Value>(member, &format!("voted:{}", self.id)).is_some()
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
    fn form(&self, x: i32, y: i32, w: i32) -> Items {
        let answers: Vec<String> = self
            .answers
            .iter()
            .map(|a| theabbs_addon::screen::quote(a))
            .collect();
        let mut items = Items::new();
        items
            .text(at(x, y, w, 40), &self.question, 30, "white")
            .raw(format!(
                "Field(id: \"answer\", rect: ({x}, {}, {}, 52), kind: Choice([{}]), label: \"Your answer\")",
                y + 60,
                (w - 220).max(200),
                answers.join(", ")
            ))
            .raw(format!(
                "Button(rect: ({}, {}, 200, 52), style: Raised(caption: \"&Vote\"), actions: [Submit(to: \"poll\")])",
                x + (w - 200).max(220),
                y + 60
            ));
        items
    }

    /// The results, a bar for each answer.
    fn results(&self, x: i32, y: i32, w: i32, note: &str) -> Items {
        let counts = self.counts();
        let total: i64 = counts.iter().sum();
        let mut items = Items::new();
        items.text(at(x, y, w, 40), &self.question, 30, "white");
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
            items.text(at(x, row, label_w - 10, 40), answer, 24, "white");
            items.raw(format!(
                "Rect(rect: ({}, {}, {bar_w}, 36), pen: Some(Pen(color: \"#5080c0\", width: 1)), fill: Solid(\"#102040\"))",
                x + label_w,
                row + 2
            ));
            if filled > 0 {
                items.rect(at(x + label_w, row + 2, filled, 36), "gold");
            }
            items.text_with(
                at(x + label_w + bar_w + 12, row, 148, 40),
                &format!("{n} ({percent}%)"),
                &Look::new(24, "#c0d8ff"),
            );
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
        items.text(at(x, below, w, 36), &line, 22, "#c0d8ff");
        items
    }
}

impl Addon for Poll {
    fn init(settings: &Settings) -> Result<Poll, String> {
        let question = settings.text("question", "").trim().to_string();
        let answers: Vec<String> = settings
            .text("answers", "")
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
        Ok(Poll {
            question,
            answers,
            id,
        })
    }

    fn value(&mut self, visitor: &Visitor, name: &str) -> Option<Value> {
        match name {
            "question" => Some(Value::Text(self.question.clone())),
            "voted" => Some(Value::YesNo(visitor.id().is_some_and(|m| self.voted(m)))),
            "votes" => Some(Value::Number(self.counts().iter().sum())),
            "leading" => Some(Value::Text(self.leading())),
            _ => None,
        }
    }

    fn generate(&mut self, visitor: &Visitor, args: &str) -> Result<Items, String> {
        let numbers: Vec<i32> = args.split_whitespace().filter_map(|n| n.parse().ok()).collect();
        let (x, y, w) = match numbers[..] {
            [x, y, w] => (x, y, w.max(600)),
            _ => (100, 300, 1000),
        };
        Ok(match visitor.id() {
            Some(m) if !self.voted(m) => self.form(x, y, w),
            Some(_) => self.results(x, y, w, "Thank you for voting."),
            None => self.results(x, y, w, "Members vote."),
        })
    }

    fn submit(&mut self, visitor: &Visitor, fields: &Fields) -> Result<Reply, String> {
        let Some(member) = visitor.id() else {
            return Err("Sign in as a member to vote.".into());
        };
        if self.voted(member) {
            return Err("You have voted in this poll already.".into());
        }
        let said = fields.get("answer").unwrap_or("").trim();
        // The answer's words, or its number from 1.
        let i = self
            .answers
            .iter()
            .position(|a| a.eq_ignore_ascii_case(said))
            .or_else(|| said.parse::<usize>().ok().and_then(|n| n.checked_sub(1)))
            .filter(|&i| i < self.answers.len())
            .ok_or_else(|| "Pick an answer first.".to_string())?;
        storage::set_member(member, &format!("voted:{}", self.id), &i)?;
        storage::set(&format!("{}:{i}", self.id), &(self.count(i) + 1))?;
        Ok(Reply::Say("Thank you for voting.".into()))
    }
}

export!(Poll);

#[cfg(test)]
mod tests {
    use super::*;
    use theabbs_addon::pretend::Board;

    #[test]
    fn counts_each_members_vote_once() {
        let settings = [("question", "Tea or coffee?"), ("answers", "Tea | Coffee")];
        let mut board = Board::<Poll>::start(&settings).expect("starts");
        let ann = board.member("Ann");
        let visit = board.visit(&ann);
        assert!(
            board
                .generate(&visit, "0 0 800")
                .expect("form")
                .contains("Choice([\"Tea\", \"Coffee\"])")
        );
        assert_eq!(
            board.submit(&visit, &[("answer", "coffee")]),
            Ok(Reply::Say("Thank you for voting.".into()))
        );
        assert!(board.submit(&visit, &[("answer", "tea")]).is_err());
        assert_eq!(board.value(&visit, "leading"), Some(Value::Text("Coffee".into())));
        assert!(
            board
                .generate(&visit, "0 0 800")
                .expect("results")
                .contains("1 vote. Thank you for voting.")
        );
        assert!(Board::<Poll>::start(&[("question", "Alone?"), ("answers", "Yes")]).is_err());
    }
}
