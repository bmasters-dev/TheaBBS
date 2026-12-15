#![allow(clippy::unwrap_used)]

//! The examples of docs/expressions.md, type errors, round trips and a
//! small fuzz test.

use std::collections::HashMap;
use thea_expr::eval::{days_from_civil, parse_date};
use thea_expr::{Builtin, Env, Expression, Schema, Type, Value, parse};

/// Builtin names plus one add-on function, as the server would offer.
struct WithTrivia;

impl Schema for WithTrivia {
    fn name(&self, name: &str) -> Option<Type> {
        Builtin.name(name)
    }
    fn function(&self, name: &str) -> Option<(Vec<Type>, Type)> {
        (name == "trivia.score").then(|| (vec![Type::Text], Type::Int))
    }
}

#[derive(Default)]
struct Visitor {
    values: HashMap<String, Value>,
    flags: Vec<String>,
}

impl Visitor {
    fn with(mut self, name: &str, v: Value) -> Visitor {
        self.values.insert(name.into(), v);
        self
    }
    fn flag(mut self, f: &str) -> Visitor {
        self.flags.push(f.into());
        self
    }
}

impl Env for Visitor {
    fn value(&self, name: &str) -> Value {
        self.values.get(name).cloned().unwrap_or(Value::Blank)
    }
    fn flag(&self, name: &str) -> bool {
        self.flags.iter().any(|f| f == name)
    }
    fn call(&self, name: &str, args: &[Value]) -> Option<Value> {
        match (name, args) {
            ("trivia.score", [Value::Text(h)]) if h == "Ann" => Some(Value::Int(150)),
            ("trivia.score", [_]) => Some(Value::Int(0)),
            _ => None,
        }
    }
}

fn holds(src: &str, env: &Visitor) -> bool {
    let e = Expression::condition(src, &WithTrivia).unwrap_or_else(|e| panic!("{src}: {e}"));
    let (b, err) = e.holds(env);
    assert_eq!(err, None, "{src}");
    b
}

fn day(y: i64, m: u32, d: u32) -> i64 {
    days_from_civil(y, m, d) * 86_400
}

#[test]
fn section_1_examples() {
    let today = day(2027, 1, 20);
    let ann = Visitor::default()
        .flag("games")
        .with("session.local", Value::Bool(false))
        .with("user.visits", Value::Int(51))
        .with("user.age", Value::Blank)
        .with("date.weekday", Value::Text("sat".into()))
        .with("time.hour", Value::Int(19))
        .with("user.username", Value::Text("ZEPHYR".into()))
        .with("user.balance", Value::Int(500))
        .with("user.expires_at", Value::Time(today + 3 * 86_400))
        .with("date.today", Value::Time(today))
        .with("user.flags", Value::List(vec![Value::Text("VIP".into())]))
        .with("user.left.download_files.day", Value::Int(0));

    assert!(!holds("admin", &ann));
    assert!(holds("admin", &Visitor::default().flag("admin")));
    // The old words still read as the new ones (D-83).
    assert!(holds("sysop", &Visitor::default().flag("admin")));
    assert!(holds("flag.Sysop", &Visitor::default().flag("admin")));
    assert!(holds("user.calls > 50", &ann));
    assert!(holds("flag.games and not session.local", &ann));
    assert!(holds("user.visits > 50 or user.age >= 21", &ann));
    assert!(holds(
        r#"date.weekday in ["sat", "sun"] and time.hour >= 18"#,
        &ann
    ));
    assert!(holds(
        r#"user.username == "Zephyr"                      // text compares ignore case"#,
        &ann
    ));
    assert!(holds("user.balance >= 500", &ann));
    assert!(holds(
        "user.expires_at != blank and user.expires_at < date.today + days(7)",
        &ann
    ));
    assert!(holds(
        r#""vip" in user.flags or user.left.download_files.day > 0"#,
        &ann
    ));
    assert!(holds(
        "trivia.score(user.username) > 100",
        &Visitor::default().with("user.username", Value::Text("Ann".into()))
    ));

    // No expiry: blank, and the `and` stops before comparing it.
    let forever = Visitor::default().with("date.today", Value::Time(today));
    assert!(!holds(
        "user.expires_at != blank and user.expires_at < date.today + days(7)",
        &forever
    ));
}

#[test]
fn section_4_conversions_parse() {
    for src in [
        "games",
        "a and b",
        "a or b",
        "not a",
        "user.visits > 50",
        r#"starts_with(user.real_name, "Fred")"#,
        "user.balance < 1000",
        r#"user.last_visit_at > date("1994-03-15")"#,
        "session.new_member or session.local or session.expired or session.adult",
        "session.out_of_time or session.new_mail or client.current",
        "not (user.visits > 50 and games)",
    ] {
        Expression::condition(src, &Builtin).unwrap_or_else(|e| panic!("{src}: {e}"));
    }
}

#[test]
fn run_time_mistakes_are_false() {
    // An unknown age compared with `>=` cannot be answered: false, reported.
    let e = Expression::condition("user.age >= 21", &Builtin).unwrap();
    let (b, err) = e.holds(&Visitor::default());
    assert!(!b);
    assert!(err.is_some());
    // ...but `not` of a failure is still a failure, never true.
    let e = Expression::condition("not (user.age >= 21)", &Builtin).unwrap();
    assert!(!e.holds(&Visitor::default()).0);
}

#[test]
fn values_and_blank() {
    let c = Visitor::default()
        .with("user.field.town", Value::Text("  ".into()))
        .with("user.flags", Value::List(vec![]));
    assert!(holds("user.field.town == blank", &c));
    assert!(holds("user.flags == blank", &c));
    assert!(holds("user.real_name == blank", &c));
    assert!(holds("len(user.flags) == 0", &c));
    assert!(holds(r#"len("abc") == 3 and lower("ABC") == "abc""#, &c));
    assert!(holds(
        r#"contains("Hello", "ELL") and not starts_with("Hello", "lo")"#,
        &c
    ));
    assert!(holds(r#""x" not in ["a", "b"]"#, &c));
    assert!(holds("hours(2) == minutes(120)", &c));
    assert!(holds(r#"date("2027-01-31") - date("2027-01-30") == days(1)"#, &c));
    assert!(holds("1 + 2 - 3 == 0", &c));
}

#[test]
fn type_errors_are_found_at_load() {
    for (src, why) in [
        ("user.username > 5", "compare text with a number"),
        ("user.visits", "not a condition"),
        ("user.visits + user.username", "add text"),
        ("days(\"x\")", "wrong argument"),
        ("days(1, 2)", "two arguments"),
        ("user.nonsense > 1", "unknown name"),
        ("trivia.score(\"Ann\") > 1", "unknown function without the add-on"),
        ("date(\"2027-02-30\") > time.now", "bad date literal"),
        ("5 in user.flags", "list of text, item a number"),
        ("not user.visits", "not of a number"),
    ] {
        assert!(
            Expression::condition(src, &Builtin).is_err(),
            "{src} should fail: {why}"
        );
    }
}

#[test]
fn syntax_errors_have_positions() {
    let e = parse::parse("user.visits = 5").unwrap_err();
    assert!(e.message.contains("=="), "{e}");
    assert_eq!(e.at, 12);
    let e = parse::parse("a and").unwrap_err();
    assert!(e.at >= 5, "{e}");
    assert!(parse::parse("!a").is_err());
    assert!(parse::parse(&"x".repeat(thea_expr::MAX_LEN + 1)).is_err());
    assert!(parse::parse(&format!("{}a{}", "(".repeat(200), ")".repeat(200))).is_err());
    assert!(parse::parse("and").is_err(), "keyword as flag");
}

#[test]
fn printing_round_trips() {
    for src in [
        "a or b and not c",
        r#"user.username == "Mer\"lin" and x"#,
        "date.weekday in [\"sat\", \"sun\"] or 1 + 2 - 3 >= -4",
        "user.x not in [] and f(1, g())",
        "not not true or blank == false",
    ] {
        let once = parse::parse(src).unwrap_or_else(|e| panic!("{src}: {e}"));
        let printed = once.to_string();
        let twice = parse::parse(&printed).unwrap_or_else(|e| panic!("{printed}: {e}"));
        assert_eq!(printed, twice.to_string(), "{src}");
    }
}

#[test]
fn dates() {
    assert_eq!(parse_date("1970-01-01"), Some(0));
    assert_eq!(parse_date("2000-02-29"), Some(day(2000, 2, 29)));
    assert_eq!(parse_date("1900-02-29"), None);
    assert_eq!(parse_date("2027-13-01"), None);
    assert_eq!(parse_date("2027-1"), None);
    assert_eq!(day(2027, 1, 1), 1_798_761_600);
}

#[test]
fn names_and_flags_are_listed() {
    let e = Expression::condition(
        "games and user.visits > 1 or games and user.visits < 9 and flag.chat",
        &Builtin,
    )
    .unwrap();
    assert_eq!(e.names(), ["user.visits"]);
    assert_eq!(e.flags(), ["games", "chat"]);
}

/// Random input never panics, in the parser, the checker or evaluation.
#[test]
fn fuzz() {
    const BITS: [&str; 32] = [
        "a",
        "user.visits",
        "user.username",
        "(",
        ")",
        "[",
        "]",
        ",",
        ".",
        "==",
        "!=",
        "<",
        "<=",
        ">",
        ">=",
        "+",
        "-",
        "and",
        "or",
        "not",
        "in",
        "blank",
        "true",
        "\"x\"",
        "\"",
        "9223372036854775807",
        "1",
        "days(",
        "len(",
        "date(\"2027-01-01\")",
        "//",
        "=",
    ];
    let mut seed: u64 = 0x5eed;
    let mut next = || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize
    };
    let env = Visitor::default().with("user.visits", Value::Int(i64::MAX));
    for _ in 0..20_000 {
        let n = next() % 12;
        let src: Vec<&str> = (0..n).map(|_| BITS[next() % BITS.len()]).collect();
        let src = src.join(" ");
        if let Ok(e) = Expression::value(&src, &Builtin) {
            let _ = e.eval(&env);
        }
    }
    // Raw bytes too.
    for _ in 0..5_000 {
        let s: String = (0..next() % 20)
            .map(|_| char::from((next() % 128) as u8))
            .collect();
        let _ = parse::parse(&s);
    }
}
