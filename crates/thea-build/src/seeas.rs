//! **See it as** (plan-m10.md 10.8, D-94): who the builder draws the screen
//! for. A viewer is the flags and values conditions are decided with: a
//! visitor, a member of one of the board's templates, a real member, or the
//! admin, from the board's own templates and flags. The rest keeps the
//! builder's sample values (blank, or ticked by hand in Try it).

use thea_screen::resolve::decide;
use thea_screen::samples::Samples;
use thea_screen::types::Action;
use thea_store::User;
use thea_store::permissions::{ADMIN_POWERS, default_expression};
use thea_store::templates::{ADMIN_FLAG, Template};

/// Who the screen is drawn for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Viewer {
    /// As the menu button says it: "a visitor", "Pat".
    pub label: String,
    /// The same in a word or two, for the button: "visitor", "Pat".
    pub short: String,
    /// Flags held, lower case.
    pub flags: Vec<String>,
    /// True-or-false values.
    pub ticks: Vec<(String, bool)>,
    /// Other values, as text.
    pub text: Vec<(String, String)>,
}

/// What the board says about flags and powers, for working out a viewer.
#[derive(Debug, Clone, Default)]
pub struct Board {
    /// Flags every member holds (`granted_to_all`).
    pub for_all: Vec<String>,
    /// The admin powers' expressions the board set; the rest have their
    /// defaults.
    pub powers: Vec<(String, String)>,
    pub templates: Vec<Template>,
    /// The board's name, for `{bbs.name}`.
    pub name: String,
}

fn lower(flags: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut v: Vec<String> = flags.into_iter().map(|f| f.to_lowercase()).collect();
    v.sort();
    v.dedup();
    v
}

impl Viewer {
    /// Nobody in particular: every flag off and every value blank, as the
    /// builder starts.
    pub fn nobody() -> Viewer {
        Viewer {
            label: "nobody in particular".into(),
            short: "nobody".into(),
            flags: Vec::new(),
            ticks: Vec::new(),
            text: Vec::new(),
        }
    }

    /// Someone not signed in as a member: a visitor.
    pub fn visitor() -> Viewer {
        Viewer {
            label: "a visitor".into(),
            short: "visitor".into(),
            flags: Vec::new(),
            ticks: vec![("session.guest".into(), true), ("user.approved".into(), false)],
            text: Vec::new(),
        }
    }

    /// A member with `t`, the board's template, and the flags for all.
    pub fn template(t: &Template, board: &Board) -> Viewer {
        Viewer {
            label: format!("a member ({})", t.name),
            short: t.name.clone(),
            flags: lower(t.flags.iter().chain(&board.for_all).cloned()),
            ticks: vec![("user.approved".into(), true), ("session.guest".into(), false)],
            text: vec![
                ("user.template".into(), t.name.clone()),
                ("user.username".into(), "Ann".into()),
            ],
        }
    }

    /// The real member `u`, with their flags as the board has them.
    pub fn member(u: &User) -> Viewer {
        let mut text = vec![
            ("user.username".to_string(), u.username.clone()),
            ("user.visits".to_string(), u.visits.to_string()),
        ];
        for (k, v) in [
            ("user.template", &u.template),
            ("user.real_name", &u.real_name),
            ("user.language", &u.language),
            ("user.time_zone", &u.time_zone),
        ] {
            if let Some(v) = v {
                text.push((k.to_string(), v.clone()));
            }
        }
        Viewer {
            label: u.username.clone(),
            short: u.username.clone(),
            flags: lower(u.flags.iter().cloned()),
            ticks: vec![
                ("user.approved".into(), u.approved),
                ("user.two_step".into(), u.two_step),
                ("session.guest".into(), false),
            ],
            text,
        }
    }

    /// The admin: the `admin` flag, with the `admin` template's flags if
    /// the board has one.
    pub fn admin(board: &Board) -> Viewer {
        let template = board.templates.iter().find(|t| t.name == ADMIN_FLAG);
        let flags = template
            .map(|t| t.flags.clone())
            .unwrap_or_default()
            .into_iter()
            .chain(board.for_all.iter().cloned())
            .chain([ADMIN_FLAG.to_string()]);
        Viewer {
            label: "the admin".into(),
            short: "admin".into(),
            flags: lower(flags),
            ticks: vec![("user.approved".into(), true), ("session.guest".into(), false)],
            text: vec![
                (
                    "user.template".into(),
                    template.map_or(String::new(), |t| t.name.clone()),
                ),
                ("user.username".into(), "admin".into()),
            ],
        }
    }

    /// Makes `s` this viewer's: what was set before goes, then the flags,
    /// values and the admin powers they give.
    pub fn apply(&self, s: &mut Samples, board: &Board) {
        s.ticks.clear();
        s.text.clear();
        for f in &self.flags {
            s.ticks.insert(f.clone(), true);
        }
        for (k, v) in &self.ticks {
            s.ticks.insert(k.clone(), *v);
        }
        for (k, v) in &self.text {
            s.text.insert(k.clone(), v.clone());
        }
        if !board.name.is_empty() {
            s.text.insert("bbs.name".into(), board.name.clone());
        }
        // The powers last: their expressions may test anything above. A
        // visitor has none, as on the board.
        let guest = s.ticks.get("session.guest").copied().unwrap_or(false);
        for p in ADMIN_POWERS {
            let expr = board
                .powers
                .iter()
                .find(|(name, _)| name == p)
                .map_or(default_expression(p), |(_, e)| e.as_str());
            let may = !guest && decide(expr, s).0;
            s.ticks.insert(format!("user.may.{p}"), may);
        }
    }
}

/// What a button does in Try it, as far as the builder can go.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// Opens another screen (the builder opens it, its draft if it has one).
    Goto(String),
    Back,
    /// The board's home screen.
    Home,
    /// A flag was set or cleared: "set the flag vip".
    Flag(String),
    /// A box with words and OK.
    Message(String),
    /// A question; the answer runs `yes` or `no`, and these end the run.
    Confirm {
        text: String,
        yes: Vec<Action>,
        no: Vec<Action>,
    },
    /// What only the board can do, in words: "would open mail".
    OnBoard(String),
}

impl Outcome {
    /// Whether the run ends with it (the screen goes, or a question waits).
    fn ends(&self) -> bool {
        matches!(
            self,
            Outcome::Goto(_) | Outcome::Back | Outcome::Home | Outcome::Confirm { .. }
        )
    }
}

/// Runs `actions` in order as the terminal would, flags changing `s`;
/// stops after one that leaves the screen or asks.
pub fn run(actions: &[Action], s: &mut Samples) -> Vec<Outcome> {
    let mut out = Vec::new();
    walk(actions, s, &mut out);
    out
}

fn walk(actions: &[Action], s: &mut Samples, out: &mut Vec<Outcome>) -> bool {
    for a in actions {
        let o = match a {
            Action::Goto(name) => Outcome::Goto(thea_screen::names::modern_screen(name).to_string()),
            Action::Back => Outcome::Back,
            Action::Home => Outcome::Home,
            Action::Message(text) => Outcome::Message(text.clone()),
            Action::Confirm { text, yes, no } => Outcome::Confirm {
                text: text.clone(),
                yes: yes.clone(),
                no: no.clone(),
            },
            Action::If {
                when,
                then,
                otherwise,
            } => {
                let branch = if decide(when, s).0 { then } else { otherwise };
                if walk(branch, s, out) {
                    return true;
                }
                continue;
            }
            Action::SetFlag(f) | Action::ClearFlag(f) | Action::ToggleFlag(f) => {
                let v = s.ticks.entry(f.to_lowercase()).or_insert(false);
                *v = match a {
                    Action::SetFlag(_) => true,
                    Action::ClearFlag(_) => false,
                    _ => !*v,
                };
                Outcome::Flag(format!("{} the flag {f}", if *v { "set" } else { "cleared" }))
            }
            other => Outcome::OnBoard(thea_screen::describe::describe(other)),
        };
        let ends = o.ends();
        out.push(o);
        if ends {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn template(name: &str, flags: &[&str]) -> Template {
        Template {
            id: 1,
            name: name.into(),
            description: String::new(),
            start_balance: 0,
            screen_applicable: false,
            flags: flags.iter().map(|f| f.to_string()).collect(),
            allowances: Vec::new(),
        }
    }

    #[test]
    fn viewers_decide_conditions_as_the_board_would() {
        let board = Board {
            for_all: vec!["News".into()],
            powers: vec![("admin.files".into(), "librarian".into())],
            templates: vec![
                template("member", &["games"]),
                template("librarian", &["librarian"]),
            ],
            name: "Castle".into(),
        };
        let mut s = Samples::default();
        let holds = |s: &Samples, when: &str| decide(when, s).0;

        Viewer::template(&board.templates[0], &board).apply(&mut s, &board);
        assert!(holds(&s, "games and news"));
        assert_eq!(s.text.get("bbs.name").map(String::as_str), Some("Castle"));
        assert!(holds(&s, "user.template == \"member\""));
        assert!(!holds(&s, "admin or user.may.admin.files"));

        Viewer::template(&board.templates[1], &board).apply(&mut s, &board);
        assert!(!holds(&s, "games"), "what was set before goes");
        assert!(
            holds(&s, "user.may.admin.files"),
            "the board's own power expression"
        );
        assert!(!holds(&s, "user.may.admin.users"));

        Viewer::admin(&board).apply(&mut s, &board);
        assert!(holds(&s, "admin and user.may.admin.users and news"));
        assert!(
            holds(&s, "user.approved and not session.guest"),
            "the starter's main menu shows Mail and Chat to the admin"
        );

        Viewer::visitor().apply(&mut s, &board);
        assert!(holds(&s, "session.guest and not user.approved"));
        assert!(!holds(&s, "news or user.may.admin.users"));

        Viewer::nobody().apply(&mut s, &board);
        assert!(!holds(&s, "session.guest or news"));
        assert!(holds(&s, "not session.guest"), "unticked is false, not blank");
    }

    #[test]
    fn buttons_run_as_in_the_terminal() {
        let actions = thea_build_actions(
            r#"[ToggleFlag("Vip"), If(when: "vip", then: [Message("Hi")], else: [Mail]), Mail, Goto("main"), Mail]"#,
        );
        let mut s = Samples::default();
        let out = run(&actions, &mut s);
        assert_eq!(
            out,
            [
                Outcome::Flag("set the flag Vip".into()),
                Outcome::Message("Hi".into()),
                Outcome::OnBoard("would open mail".into()),
                Outcome::Goto("main".into()),
            ],
            "stops when it leaves the screen"
        );
        assert!(s.ticks["vip"]);
        let out = run(&actions, &mut s);
        assert_eq!(out[0], Outcome::Flag("cleared the flag Vip".into()));
        assert_eq!(
            out[1],
            Outcome::OnBoard("would open mail".into()),
            "the other branch"
        );
    }

    fn thea_build_actions(text: &str) -> Vec<Action> {
        crate::props::ron_value::<Vec<Action>>(text).unwrap()
    }

    #[test]
    fn a_real_member_is_seen_with_their_own_flags() {
        let u = User {
            id: 7,
            username: "Pat".into(),
            admin: false,
            must_change_password: false,
            visits: 3,
            created_at: 0,
            first_visit_at: None,
            last_visit_at: None,
            expires_at: None,
            real_name: None,
            template: Some("member".into()),
            language: None,
            time_zone: None,
            birth_date: None,
            uploads: 0,
            upload_bytes: 0,
            downloads: 0,
            download_bytes: 0,
            approved: false,
            two_step: false,
            flags: vec!["Games".into()],
        };
        let mut s = Samples::default();
        let v = Viewer::member(&u);
        assert_eq!(v.short, "Pat");
        v.apply(&mut s, &Board::default());
        assert!(decide("games and not user.approved and user.visits == 3", &s).0);
        assert!(decide("user.username == \"Pat\"", &s).0);
    }
}
