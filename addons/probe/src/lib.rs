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

use theabbs_addon::{
    Addon, Member, Settings, Value, Visitor, credits, export, flags, log, mail, members, notify, screens,
};

pub struct Probe;

fn member(who: &str) -> Result<Member, String> {
    let found = match who.strip_prefix('#') {
        Some(id) => members::by_id(id.parse().map_err(|_| "not a number")?),
        None => members::by_username(who),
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
            Ok(flags::has(member(who)?.id, flag).to_string())
        }
        "flag" => {
            let (who, rest) = word(rest);
            let (flag, on) = word(rest);
            let id = member(who)?.id;
            match on {
                "on" => flags::set(id, flag)?,
                "off" => flags::clear(id, flag)?,
                _ => return Err("on or off".into()),
            }
            Ok("done".into())
        }
        "balance" => Ok(credits::balance(member(rest)?.id).to_string()),
        "give" => {
            let (who, rest) = word(rest);
            let (amount, reason) = word(rest);
            let amount = amount.parse().map_err(|_| "not a number")?;
            Ok(credits::give(member(who)?.id, amount, reason)?.to_string())
        }
        "mail" => {
            let (who, rest) = word(rest);
            let (subject, body) = rest.split_once('|').unwrap_or((rest, ""));
            mail::send(member(who)?.id, subject.trim(), body.trim())?;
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
            screens::goto(visitor.session, rest)?;
            Ok("going".into())
        }
        "note" => {
            log::activity(rest);
            Ok("noted".into())
        }
        _ => Err(format!("no command {verb}")),
    }
}

impl Addon for Probe {
    fn init(_settings: &Settings) -> Result<Probe, String> {
        Ok(Probe)
    }

    fn call(&mut self, visitor: &Visitor, name: &str, args: &[Value]) -> Result<Value, String> {
        match (name, args) {
            ("run", [Value::Text(command)]) => run(visitor, command).map(Value::Text),
            _ => Err(format!("no function {name} for those values")),
        }
    }
}

export!(Probe);
