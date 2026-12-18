//! Lucky Draw: members buy tickets with credits, and each night one ticket
//! is drawn and wins the whole pot (D-120).
//!
//! Every credit paid for a ticket goes into the pot, and the admin can have
//! the board put some into each new pot (`boost`). The draw is the `draw`
//! job: one ticket, picked at random, wins it all. A night with no tickets
//! draws nothing, and the pot waits for the next draw; so does a night the
//! board is closed, as the job runs only while it is open.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::hash::{BuildHasher, RandomState};
use theabbs_addon::screen::{Look, Screen};
use theabbs_addon::{
    Addon, Input, Member, Session, Settings, Value, Visitor, clock, credits, export, log, mail, notify,
    storage, ui,
};

/// The coming draw: its number, its pot, and who holds tickets.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Draw {
    number: i64,
    pot: i64,
    /// Tickets by member number, with the username to name a winner.
    tickets: BTreeMap<i64, (String, i64)>,
}

impl Draw {
    fn sold(&self) -> i64 {
        self.tickets.values().map(|(_, n)| n).sum()
    }

    fn held(&self, member: i64) -> i64 {
        self.tickets.get(&member).map_or(0, |(_, n)| *n)
    }
}

/// The last draw that had a winner.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Last {
    number: i64,
    winner: String,
    prize: i64,
    sold: i64,
    at: i64,
}

pub struct LuckyDraw {
    price: i64,
    most: i64,
    boost: i64,
    /// Each open window: who it is, and a line to show them.
    windows: BTreeMap<Session, (Option<Member>, String)>,
}

fn keep<T: Serialize>(key: &str, value: &T) {
    if let Err(e) = storage::set(key, value) {
        log::warn(&format!("lucky draw could not keep {key}: {e}"));
    }
}

/// A number below `n` (above 0), from the system's random source.
fn random_below(n: i64) -> i64 {
    let r = RandomState::new().hash_one(clock::now());
    (r % n as u64) as i64
}

fn plural(n: i64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

impl LuckyDraw {
    /// The coming draw; the first one starts with the boost in its pot.
    fn draw(&self) -> Draw {
        storage::get("draw").unwrap_or(Draw {
            number: 1,
            pot: self.boost,
            tickets: BTreeMap::new(),
        })
    }

    fn buy(&mut self, session: Session, count: i64) {
        let Some((Some(m), _)) = self.windows.get(&session) else {
            return;
        };
        let m = m.clone();
        let mut d = self.draw();
        let room = self.most - d.held(m.id);
        let count = count.min(room);
        let line = if count <= 0 {
            format!(
                "You hold {} already, the most one member can.",
                plural(self.most, "ticket", "tickets")
            )
        } else if credits::balance(m.id) < count * self.price {
            format!(
                "{} cost {}, and you have {}.",
                plural(count, "ticket", "tickets"),
                plural(count * self.price, "credit", "credits"),
                credits::balance(m.id)
            )
        } else {
            let reason = format!(
                "{} for draw number {}",
                plural(count, "ticket", "tickets"),
                d.number
            );
            match credits::give(m.id, -count * self.price, &reason) {
                Ok(_) => {
                    d.pot += count * self.price;
                    let entry = d.tickets.entry(m.id).or_insert((m.username.clone(), 0));
                    entry.0 = m.username.clone();
                    entry.1 += count;
                    keep("draw", &d);
                    format!("Good luck! You bought {}.", plural(count, "ticket", "tickets"))
                }
                Err(e) => e,
            }
        };
        if let Some((_, said)) = self.windows.get_mut(&session) {
            *said = line;
        }
        // The pot grew for everyone watching it.
        self.draw_all();
    }

    fn screen(&self, session: Session) -> Screen {
        let mut s = Screen::new("Lucky Draw", 640, 480);
        s.background("#202a1c");
        s.text_with(
            (30, 20, 580, 50),
            "Lucky Draw",
            &Look::new(38, "#f0d060").bold().shadow(),
        );
        let d = self.draw();
        s.text(
            (30, 72, 580, 30),
            &format!(
                "Draw number {} · one ticket wins the whole pot · drawn each night",
                d.number
            ),
            18,
            "#b8c8a8",
        );
        s.round_rect((30, 115, 580, 110), 12, "#2f3d28");
        s.text_with(
            (30, 125, 580, 30),
            "In the pot",
            &Look::new(20, "#b8c8a8").center(),
        );
        s.text_with(
            (30, 155, 580, 60),
            &plural(d.pot, "credit", "credits"),
            &Look::new(44, "#f0d060").bold().center(),
        );
        let Some((member, said)) = self.windows.get(&session) else {
            return s;
        };
        let Some(m) = member else {
            s.text(
                (30, 250, 580, 60),
                "Tickets are for members: sign in to buy one.",
                22,
                "white",
            );
            return s;
        };
        let held = d.held(m.id);
        let sold = d.sold();
        let odds = if held > 0 {
            format!(
                "You hold {} of the {} sold.",
                plural(held, "ticket", "tickets"),
                sold
            )
        } else {
            format!(
                "You hold no tickets yet; {} sold so far.",
                plural(sold, "ticket", "tickets")
            )
        };
        s.text((30, 245, 580, 30), &odds, 22, "white");
        s.text(
            (30, 280, 580, 30),
            &format!(
                "A ticket costs {}. You have {}.",
                plural(self.price, "credit", "credits"),
                credits::balance(m.id)
            ),
            18,
            "#b8c8a8",
        );
        if held < self.most {
            s.button((30, 320, 180, 48), "Buy a ticket", "buy1");
            if self.most - held >= 5 {
                s.button((230, 320, 180, 48), "Buy five", "buy5");
            }
        }
        if !said.is_empty() {
            s.text((30, 380, 580, 30), said, 18, "#f0d060");
        }
        if let Some(last) = storage::get::<Last>("last") {
            s.text(
                (30, 430, 580, 30),
                &format!(
                    "Last winner: {}, with {} from draw number {}.",
                    last.winner,
                    plural(last.prize, "credit", "credits"),
                    last.number
                ),
                16,
                "#b8c8a8",
            );
        }
        s
    }

    fn show(&self, session: Session) {
        if let Err(e) = ui::show(session, &self.screen(session)) {
            log::warn(&format!("lucky draw could not draw: {e}"));
        }
    }

    fn draw_all(&self) {
        for session in self.windows.keys() {
            self.show(*session);
        }
    }
}

impl Addon for LuckyDraw {
    fn init(settings: &Settings) -> Result<LuckyDraw, String> {
        Ok(LuckyDraw {
            price: settings.number("price", 10).max(1),
            most: settings.number("most", 10).max(1),
            boost: settings.number("boost", 0).max(0),
            windows: BTreeMap::new(),
        })
    }

    fn open(&mut self, visitor: &Visitor, _args: &str) -> Result<(), String> {
        self.windows
            .insert(visitor.session, (visitor.member.clone(), String::new()));
        self.show(visitor.session);
        Ok(())
    }

    fn input(&mut self, session: Session, input: Input) {
        match input {
            Input::Click(name) if name == "buy1" => self.buy(session, 1),
            Input::Click(name) if name == "buy5" => self.buy(session, 5),
            _ => {}
        }
    }

    fn close(&mut self, session: Session) {
        self.windows.remove(&session);
    }

    fn value(&mut self, visitor: &Visitor, name: &str) -> Option<Value> {
        let d = self.draw();
        let last = storage::get::<Last>("last");
        match name {
            "pot" => Some(Value::Number(d.pot)),
            "tickets" => Some(Value::Number(visitor.id().map_or(0, |m| d.held(m)))),
            "sold" => Some(Value::Number(d.sold())),
            "last_winner" => Some(Value::Text(last.map(|l| l.winner).unwrap_or_default())),
            "last_prize" => Some(Value::Number(last.map_or(0, |l| l.prize))),
            _ => None,
        }
    }

    /// `draw`: one ticket wins the pot, and a new draw begins.
    fn job(&mut self, job: &str) -> Result<String, String> {
        if job != "draw" {
            return Err(format!("no job named {job}"));
        }
        let d = self.draw();
        let sold = d.sold();
        if sold == 0 {
            return Ok(format!(
                "no tickets for draw number {}; the pot of {} waits",
                d.number, d.pot
            ));
        }
        let mut pick = random_below(sold);
        let (winner, name) = d
            .tickets
            .iter()
            .find_map(|(id, (name, n))| {
                if pick < *n {
                    Some((*id, name.clone()))
                } else {
                    pick -= n;
                    None
                }
            })
            .ok_or("no ticket was drawn")?;
        let reason = format!("won draw number {}", d.number);
        credits::give(winner, d.pot, &reason).map_err(|e| format!("could not pay {name} the pot: {e}"))?;
        let prize = plural(d.pot, "credit", "credits");
        // The winner hears of it from the credits, the letter and the
        // notice to everyone: no notice of its own.
        if let Err(e) = mail::send(
            winner,
            "You won the Lucky Draw",
            &format!(
                "Your ticket was drawn from the {sold} in Lucky Draw number {}, and the whole pot of {prize} is yours. It's in your credits already.\n\nCongratulations!",
                d.number
            ),
        ) {
            log::warn(&format!("lucky draw could not write to {name}: {e}"));
        }
        notify::everyone(&format!("{name} won {prize} in the Lucky Draw!"));
        log::activity(&format!(
            "{name} won {prize} in draw number {} ({} sold)",
            d.number,
            plural(sold, "ticket", "tickets")
        ));
        keep(
            "last",
            &Last {
                number: d.number,
                winner: name.clone(),
                prize: d.pot,
                sold,
                at: clock::now(),
            },
        );
        keep(
            "draw",
            &Draw {
                number: d.number + 1,
                pot: self.boost,
                tickets: BTreeMap::new(),
            },
        );
        // A new draw: what the windows said about the last one is old.
        for (_, said) in self.windows.values_mut() {
            said.clear();
        }
        self.draw_all();
        Ok(format!("{name} won {prize}"))
    }
}

export!(LuckyDraw);

#[cfg(test)]
mod tests {
    use super::*;
    use theabbs_addon::pretend::Board;

    #[test]
    fn tickets_go_into_the_pot_and_one_wins_it() {
        let mut board = Board::<LuckyDraw>::start(&[("boost", "5")]).expect("starts");
        let ann = board.member("Ann");
        let bob = board.member("Bob");
        board.set_credits(&ann, 100);
        board.set_credits(&bob, 15);
        let a = board.visit(&ann);
        let b = board.visit(&bob);
        board.open(&a, "").expect("opens");
        board.open(&b, "").expect("opens");
        board.click(&a, "buy5");
        board.click(&b, "buy1");
        assert_eq!(board.credits(&ann), 50);
        assert_eq!(board.credits(&bob), 5);
        // Bob can't pay for a second one.
        board.click(&b, "buy1");
        assert!(board.screen(&b).expect("drawn").contains("you have 5"));
        assert_eq!(board.value(&a, "pot"), Some(Value::Number(65)));
        assert_eq!(board.value(&a, "tickets"), Some(Value::Number(5)));
        assert_eq!(board.value(&b, "sold"), Some(Value::Number(6)));
        // Ann's window saw Bob's ticket raise the pot.
        assert!(board.screen(&a).expect("drawn").contains("65 credits"));

        let said = board.job("draw").expect("draws");
        let won_ann = board.credits(&ann) == 115;
        let won_bob = board.credits(&bob) == 70;
        assert!(won_ann != won_bob, "exactly one wins: {said}");
        let winner = if won_ann { "Ann" } else { "Bob" };
        assert_eq!(said, format!("{winner} won 65 credits"));
        assert_eq!(
            board.value(&a, "last_winner"),
            Some(Value::Text(winner.to_string()))
        );
        assert_eq!(board.value(&a, "last_prize"), Some(Value::Number(65)));
        assert_eq!(board.letters().len(), 1);
        assert_eq!(board.notices().len(), 1, "one notice, to everyone");
        assert!(!board.screen(&a).expect("drawn").contains("Good luck"));
        assert!(board.activity().iter().any(|l| l.contains("draw number 1")));
        // A new draw, with the boost in its pot and no tickets.
        assert_eq!(board.value(&a, "pot"), Some(Value::Number(5)));
        assert_eq!(board.value(&a, "tickets"), Some(Value::Number(0)));
        assert!(board.screen(&a).expect("drawn").contains("Draw number 2"));
    }

    #[test]
    fn no_tickets_means_the_pot_waits() {
        let mut board = Board::<LuckyDraw>::start(&[("boost", "20")]).expect("starts");
        let said = board.job("draw").expect("runs");
        assert!(said.contains("waits"), "{said}");
        let ann = board.member("Ann");
        let a = board.visit(&ann);
        assert_eq!(board.value(&a, "pot"), Some(Value::Number(20)));
        assert_eq!(board.value(&a, "last_winner"), Some(Value::Text(String::new())));
    }

    #[test]
    fn a_member_holds_at_most_the_limit() {
        let mut board = Board::<LuckyDraw>::start(&[("most", "3"), ("price", "1")]).expect("starts");
        let ann = board.member("Ann");
        board.set_credits(&ann, 100);
        let a = board.visit(&ann);
        board.open(&a, "").expect("opens");
        board.click(&a, "buy1");
        board.click(&a, "buy1");
        board.click(&a, "buy1");
        // The third was the last: the buttons are gone.
        assert_eq!(board.value(&a, "tickets"), Some(Value::Number(3)));
        assert_eq!(board.credits(&ann), 97);
        assert!(!board.screen(&a).expect("drawn").contains("Buy a ticket"));
    }

    #[test]
    fn every_ticket_can_win() {
        // Many draws between two holders: both win some.
        let mut wins = [0; 2];
        for _ in 0..60 {
            let mut board = Board::<LuckyDraw>::start(&[("price", "1")]).expect("starts");
            let ann = board.member("Ann");
            let bob = board.member("Bob");
            board.set_credits(&ann, 10);
            board.set_credits(&bob, 10);
            for m in [&ann, &bob] {
                let v = board.visit(m);
                board.open(&v, "").expect("opens");
                board.click(&v, "buy1");
            }
            board.job("draw").expect("draws");
            wins[usize::from(board.credits(&bob) > 9)] += 1;
        }
        assert!(wins[0] > 5 && wins[1] > 5, "{wins:?}");
    }

    #[test]
    fn guests_are_asked_to_sign_in() {
        let mut board = Board::<LuckyDraw>::start(&[]).expect("starts");
        let g = board.guest();
        board.open(&g, "").expect("opens");
        assert!(board.screen(&g).expect("drawn").contains("sign in"));
    }
}
