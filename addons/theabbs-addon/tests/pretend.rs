//! The pretend board, driven as an add-on's own tests drive it: an add-on
//! with every hook, and what the board saw.

#![cfg(all(
    feature = "window",
    feature = "values",
    feature = "generator",
    feature = "form-handler",
    feature = "events",
    feature = "scheduled"
))]

use theabbs_addon::pretend::{Board, Notice};
use theabbs_addon::screen::{Items, Screen};
use theabbs_addon::{
    Addon, Event, Fields, Input, Reply, Session, Settings, Value, Visitor, clock, credits, flags, log, mail,
    members, notify, screens, storage, ui,
};

/// Counts, pays and greets.
struct Toy {
    prize: i64,
    ticks: u32,
    /// Opened with "star": the window shows a picture.
    star: bool,
}

impl Toy {
    fn draw(&self, session: Session, line: &str) {
        let mut s = Screen::new("Toy", 640, 300);
        s.text((20, 20, 600, 40), line, 28, "white")
            .button((20, 100, 200, 56), "&Win", "win")
            .button((240, 100, 200, 56), "&Go", "go");
        if self.star {
            s.picture_button((460, 100, 100, 140), "img/star.png", "star");
        }
        if let Err(e) = ui::show(session, &s) {
            log::warn(&e);
        }
    }
}

impl Addon for Toy {
    fn init(settings: &Settings) -> Result<Toy, String> {
        log::info("toy is ready");
        Ok(Toy {
            prize: settings.number("prize", 1),
            ticks: 0,
            star: false,
        })
    }

    fn open(&mut self, visitor: &Visitor, args: &str) -> Result<(), String> {
        if args == "refuse" {
            return Err("not today".into());
        }
        self.star = args == "star";
        self.draw(visitor.session, &format!("Hello, {}!", visitor.name()));
        Ok(())
    }

    fn input(&mut self, session: Session, input: Input) {
        match input {
            Input::Click(c) if c == "win" => {
                let bob = members::by_username("bob").expect("bob");
                let balance = credits::give(bob.id, self.prize, "won").expect("given");
                flags::set(bob.id, "winner").expect("flag");
                let _ = ui::play_sound(session, "sound/win.ogg");
                self.draw(session, &format!("Balance {balance}"));
            }
            Input::Click(c) if c == "go" => {
                let _ = screens::goto(session, "main");
                ui::close(session);
            }
            Input::Key(k) => self.draw(session, &format!("Key {k}")),
            _ => {}
        }
    }

    fn tick(&mut self, _now: i64) {
        self.ticks += 1;
    }

    fn value(&mut self, _visitor: &Visitor, name: &str) -> Option<Value> {
        (name == "ticks").then(|| Value::Number(i64::from(self.ticks)))
    }

    fn call(&mut self, _visitor: &Visitor, name: &str, args: &[Value]) -> Result<Value, String> {
        match name {
            "shout" => Ok(Value::Text(
                args.iter().map(|a| a.to_string().to_uppercase()).collect(),
            )),
            _ => Err(format!("there is no function {name}")),
        }
    }

    fn generate(&mut self, _visitor: &Visitor, args: &str) -> Result<Items, String> {
        let mut items = Items::new();
        items.button((0, 0, 200, 56), args, "again");
        Ok(items)
    }

    fn submit(&mut self, visitor: &Visitor, fields: &Fields) -> Result<Reply, String> {
        let name = fields.get("name").unwrap_or("");
        if name.is_empty() {
            return Err("Say who you are.".into());
        }
        storage::set_member(visitor.id().expect("member"), "name", name)?;
        Ok(Reply::Goto("thanks".into()))
    }

    fn event(&mut self, event: Event) {
        if let Event::Joined(m) = event {
            mail::send(m.id, "Welcome", "Glad you came.").expect("mail");
            notify::everyone(&format!("{} joined", m.username));
        }
    }

    fn job(&mut self, job: &str) -> Result<String, String> {
        storage::set("last", &clock::now())?;
        log::activity(&format!("{job} ran"));
        Ok("done".into())
    }
}

theabbs_addon::export!(Toy);

#[test]
fn a_window_draws_clicks_and_ticks() {
    let mut board = Board::<Toy>::start(&[("prize", "5")]).expect("starts");
    assert_eq!(board.log(), ["info: toy is ready"]);
    let bob = board.member("Bob");
    let visit = board.visit(&bob);
    assert!(board.open(&visit, "refuse").is_err());
    assert!(!board.is_open(&visit));

    board.open(&visit, "").expect("opens");
    assert!(board.screen(&visit).expect("drawn").contains("Hello, Bob!"));
    board.click(&visit, "win");
    assert!(board.screen(&visit).expect("drawn").contains("Balance 5"));
    assert_eq!(board.credits(&bob), 5);
    assert!(board.has_flag(&bob, "winner"));
    // The tests' add-on has no sound folder: the sound was refused.
    assert!(board.sounds(&visit).is_empty());
    board.key(&visit, "Enter");
    assert!(board.screen(&visit).expect("drawn").contains("Key Enter"));

    board.wait(3);
    assert_eq!(board.value(&visit, "ticks"), Some(Value::Number(3)));
    assert_eq!(
        board.call(&visit, "shout", &[Value::from("hi")]),
        Ok(Value::Text("HI".into()))
    );

    board.click(&visit, "go");
    assert_eq!(board.went_to(&visit).as_deref(), Some("main"));
    assert!(!board.is_open(&visit));
    board.wait(2);
    assert_eq!(
        board.value(&visit, "ticks"),
        Some(Value::Number(3)),
        "no ticks with no window"
    );
}

#[test]
fn pictures_must_be_its_own() {
    let mut board = Board::<Toy>::start(&[]).expect("starts");
    let guest = board.guest();
    board.open(&guest, "star").expect("opens");
    // img/star.png is not in the tests' add-on folder: the screen was
    // refused, and the add-on logged why.
    assert_eq!(board.screen(&guest), None);
    assert!(
        board
            .log()
            .iter()
            .any(|l| l.contains("\"img/star.png\" is not in the add-on's img folder"))
    );
}

#[test]
fn generated_items_forms_events_and_jobs() {
    let mut board = Board::<Toy>::start(&[]).expect("starts");
    let ann = board.member("Ann");
    let visit = board.visit(&ann);
    assert_eq!(
        board.generate(&visit, "Again").expect("items"),
        "[Button(rect: (0, 0, 200, 56), style: Raised(caption: \"Again\"), actions: [Callback(\"again\")])]"
    );
    assert_eq!(
        board.submit(&visit, &[("name", "")]),
        Err("Say who you are.".into())
    );
    assert_eq!(
        board.submit(&visit, &[("name", "Ann B.")]),
        Ok(Reply::Goto("thanks".into()))
    );
    assert_eq!(board.member_note(&ann, "name").as_deref(), Some("\"Ann B.\""));

    board.event(Event::Joined(ann.clone()));
    assert_eq!(board.letters()[0].subject, "Welcome");
    assert_eq!(board.notices(), [Notice::Everyone("Ann joined".into())]);

    board.set_now(1_800_000_000);
    assert_eq!(board.job("tidy"), Ok("done".into()));
    assert_eq!(board.note("last").as_deref(), Some("1800000000"));
    assert_eq!(board.activity(), ["tidy ran"]);
}

#[test]
fn credits_never_go_below_zero() {
    let mut board = Board::<Toy>::start(&[]).expect("starts");
    let bob = board.member("Bob");
    board.set_credits(&bob, 2);
    assert!(credits::give(bob.id, -3, "a fee").is_err());
    assert_eq!(credits::give(bob.id, -2, "a fee"), Ok(0));
    assert!(credits::give(99, 1, "nobody").is_err());
}
