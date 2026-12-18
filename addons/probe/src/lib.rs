//! Uses every capability, one command at a time, through one function:
//! `probe.run("give Bob 5 a prize")`. The board's tests use it to see
//! that each capability reaches the board, and is refused where it should
//! be. Commands:
//!
//! - `who <username>`, `who #<id>`
//! - `has <username> <flag>`, `flag <username> <flag> on|off`
//! - `balance <username>`, `give <username> <amount> <reason>`
//! - `mail <username> <subject> | <body>`
//! - `tell me <text>`, `tell <username> <text>`, `tell all <text>`
//! - `go <screen>` (the visitor), `note <text>` (the activity log)

thea_addon_sdk::wit_bindgen::generate!({
    inline: "
        package thea:probe;
        world probe {
            include theabbs:addon/base@1.1.0;
            import theabbs:addon/ui@1.1.0;
            import theabbs:addon/users-read@1.1.0;
            import theabbs:addon/users-flags@1.1.0;
            import theabbs:addon/users-credits@1.1.0;
            import theabbs:addon/mail-send@1.1.0;
            import theabbs:addon/notify@1.1.0;
            import theabbs:addon/screens-navigate@1.1.0;
            export theabbs:addon/values@1.1.0;
        }
    ",
    path: "../../crates/thea-addon/wit",
    world: "thea:probe/probe",
    runtime_path: "thea_addon_sdk::wit_bindgen::rt",
    generate_all,
});

use exports::theabbs::addon::{lifecycle, values};
use theabbs::addon::types::{Member, Value, Visitor};
use theabbs::addon::{log, mail_send, notify, screens_navigate, users_credits, users_flags, users_read};

struct Probe;

fn member(who: &str) -> Result<Member, String> {
    let found = match who.strip_prefix('#') {
        Some(id) => users_read::by_id(id.parse().map_err(|_| "not a number")?),
        None => users_read::by_username(who),
    };
    found.ok_or_else(|| format!("no member {who}"))
}

/// The first word, and the rest.
fn word(s: &str) -> (&str, &str) {
    let s = s.trim();
    s.split_once(' ').map_or((s, ""), |(a, b)| (a, b.trim()))
}

fn run(visitor: &Visitor, command: &str) -> Result<String, String> {
    let (verb, rest) = word(command);
    match verb {
        "who" => {
            let m = member(rest)?;
            Ok(format!("{} #{} admin={}", m.username, m.id, m.admin))
        }
        "has" => {
            let (who, flag) = word(rest);
            Ok(users_flags::has(member(who)?.id, flag).to_string())
        }
        "flag" => {
            let (who, rest) = word(rest);
            let (flag, on) = word(rest);
            let id = member(who)?.id;
            match on {
                "on" => users_flags::set(id, flag)?,
                "off" => users_flags::clear(id, flag)?,
                _ => return Err("on or off".into()),
            }
            Ok("done".into())
        }
        "balance" => Ok(users_credits::balance(member(rest)?.id).to_string()),
        "give" => {
            let (who, rest) = word(rest);
            let (amount, reason) = word(rest);
            let amount = amount.parse().map_err(|_| "not a number")?;
            Ok(users_credits::give(member(who)?.id, amount, reason)?.to_string())
        }
        "mail" => {
            let (who, rest) = word(rest);
            let (subject, body) = rest.split_once('|').unwrap_or((rest, ""));
            mail_send::send(member(who)?.id, subject.trim(), body.trim())?;
            Ok("sent".into())
        }
        "tell" => {
            let (who, text) = word(rest);
            match who {
                "me" => notify::visitor(visitor.session, text),
                "all" => notify::everyone(text),
                _ => notify::member(member(who)?.id, text),
            }
            Ok("told".into())
        }
        "go" => {
            screens_navigate::goto(visitor.session, rest)?;
            Ok("going".into())
        }
        "note" => {
            log::activity(rest);
            Ok("noted".into())
        }
        _ => Err(format!("no command {verb}")),
    }
}

impl values::Guest for Probe {
    fn get(_visitor: Visitor, _name: String) -> Option<Value> {
        None
    }

    fn call(visitor: Visitor, name: String, args: Vec<Value>) -> Result<Value, String> {
        match (name.as_str(), args.as_slice()) {
            ("run", [Value::Text(command)]) => run(&visitor, command).map(Value::Text),
            _ => Err(format!("no function {name} for those values")),
        }
    }
}

impl lifecycle::Guest for Probe {
    fn init(_settings: Vec<(String, String)>) -> Result<(), String> {
        Ok(())
    }

    fn shutdown() {}
}

export!(Probe);
