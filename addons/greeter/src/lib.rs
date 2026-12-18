//! A sample add-on: Greeter, the board's welcome (M12).
//!
//! When someone joins, it sends them a welcome letter, gives them a gift
//! of credits, sets their `greeted` flag (a screen can show something to
//! those without it) and tells everyone on the board. When a member signs
//! in after a long time away, it says welcome back.
//!
//! What it shows: an add-on with no window at all, only the `events`
//! hook, and the board calls that need a capability each: mail, credits,
//! flags and notices.

use theabbs_addon::{
    Addon, Event, Member, Settings, clock, credits, export, flags, log, mail, notify, storage,
};

const DAY: i64 = 86_400;

pub struct Greeter {
    bonus: i64,
    subject: String,
    letter: String,
    back_after: i64,
}

impl Greeter {
    fn welcome(&self, m: &Member) {
        if flags::has(m.id, "greeted") {
            return;
        }
        let body = self.letter.replace("{name}", &m.username);
        if let Err(e) = mail::send(m.id, &self.subject, &body) {
            log::warn(&format!("greeter could not write to {}: {e}", m.username));
        }
        if self.bonus > 0
            && let Err(e) = credits::give(m.id, self.bonus, "a welcome gift")
        {
            log::warn(&format!("greeter could not give {} credits: {e}", m.username));
        }
        if let Err(e) = flags::set(m.id, "greeted") {
            log::warn(&format!("greeter could not set the flag for {}: {e}", m.username));
        }
        notify::everyone(&format!("{} just joined the board. Say hello!", m.username));
    }

    /// A sign-in: welcome back after a long time away.
    fn signed_in(&self, m: &Member) {
        let now = clock::now();
        let seen: Option<i64> = storage::get_member(m.id, "seen");
        if let Some(seen) = seen
            && self.back_after > 0
            && now - seen >= self.back_after * DAY
        {
            let days = (now - seen) / DAY;
            notify::member(
                m.id,
                &format!("Welcome back, {}! It has been {days} days.", m.username),
            );
        }
        self.saw(m, now);
    }

    fn saw(&self, m: &Member, now: i64) {
        if let Err(e) = storage::set_member(m.id, "seen", &now) {
            log::warn(&format!("greeter could not note a visit: {e}"));
        }
    }
}

impl Addon for Greeter {
    fn init(settings: &Settings) -> Result<Greeter, String> {
        Ok(Greeter {
            bonus: settings.number("bonus", 25).max(0),
            subject: settings.text("subject", "Welcome aboard"),
            letter: settings.text(
                "letter",
                "Hello {name}, and welcome! Have a look around the forums and files, and say hello in chat.",
            ),
            back_after: settings.number("welcome_back_days", 30).max(0),
        })
    }

    fn event(&mut self, event: Event) {
        match &event {
            Event::Joined(m) => {
                self.welcome(m);
                self.saw(m, clock::now());
            }
            Event::SignIn(m) => self.signed_in(m),
            Event::SignOut(m) => self.saw(m, clock::now()),
            _ => {}
        }
    }
}

export!(Greeter);

#[cfg(test)]
mod tests {
    use super::*;
    use theabbs_addon::pretend::{Board, Notice};

    #[test]
    fn a_new_member_is_welcomed_once() {
        let mut board =
            Board::<Greeter>::start(&[("bonus", "40"), ("letter", "Hi {name}!")]).expect("starts");
        let ann = board.member("Ann");
        board.event(Event::Joined(ann.clone()));
        board.event(Event::Joined(ann.clone()));
        let letters = board.letters();
        assert_eq!(letters.len(), 1);
        assert_eq!(letters[0].body, "Hi Ann!");
        assert_eq!(letters[0].subject, "Welcome aboard");
        assert_eq!(board.credits(&ann), 40);
        assert!(board.has_flag(&ann, "greeted"));
        assert_eq!(
            board.notices(),
            [Notice::Everyone("Ann just joined the board. Say hello!".into())]
        );
    }

    #[test]
    fn a_member_back_after_long_away_is_welcomed_back() {
        let mut board = Board::<Greeter>::start(&[("welcome_back_days", "30")]).expect("starts");
        let bob = board.member("Bob");
        board.event(Event::SignIn(bob.clone()));
        board.event(Event::SignOut(bob.clone()));
        let now = board.now();
        board.set_now(now + 10 * DAY);
        board.event(Event::SignIn(bob.clone()));
        assert!(board.notices().is_empty());
        board.set_now(now + 50 * DAY);
        board.event(Event::SignIn(bob.clone()));
        assert_eq!(
            board.notices(),
            [Notice::Member(
                bob,
                "Welcome back, Bob! It has been 40 days.".into()
            )]
        );
    }
}
