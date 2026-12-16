//! `addon.toml`: what an add-on is and what it asks for (`addons.md` §5).

use crate::capability::Capability;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

/// The file every add-on has.
pub const MANIFEST: &str = "addon.toml";

/// Names an add-on may not take: the first names of expressions, the
/// keywords, the built-in functions, and the built-in form handlers and
/// generators (`Submit(to: ...)` and `Generated(plugin: ...)` share the
/// add-ons' names).
const RESERVED: [&str; 14] = [
    "len",
    "sign_in",
    "login",
    "guest",
    "new_member",
    "newuser",
    "totp_setup",
    "totp_qr",
    "change_password",
    "profile",
    "forget_computers",
    "forget_this_computer",
    "addon",
    "addons",
];

/// An add-on's manifest, read and checked.
#[derive(Debug, Clone, PartialEq)]
pub struct Manifest {
    /// Lower-case, `[a-z][a-z0-9_]*`: how screens and expressions name it.
    pub name: String,
    /// What the admin and members read: "Trivia".
    pub title: String,
    pub version: String,
    pub author: String,
    pub about: String,
    /// What it asks to do, beyond what every add-on may.
    pub capabilities: Vec<Capability>,
    /// The component, relative to the add-on's folder.
    pub wasm: String,
    pub settings: Vec<Setting>,
    /// Values screens may use: `{trivia.score}` (M7 step 7.3).
    pub values: Vec<Declared>,
    /// Functions expressions may call: `trivia.rank(user.username)`.
    pub functions: Vec<Function>,
    /// Scheduled jobs, on the board's timetable (M7 step 7.4).
    pub jobs: Vec<JobDecl>,
    /// The members' flags it sets and clears (`users.flags`): only these,
    /// and never `admin`. The admin reads them before granting.
    pub flags: Vec<String>,
}

/// A scheduled job an add-on declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobDecl {
    /// The part after the add-on's name: `weekly` in `trivia.weekly`.
    pub name: String,
    pub title: String,
    pub about: String,
    /// Its first timetable, as the admin writes one: "weekly on Sunday
    /// at 04:00". The board checks it when the add-on is installed.
    pub when: String,
}

/// The kind of a value an add-on gives screens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueKind {
    Text,
    Number,
    YesNo,
}

impl ValueKind {
    fn parse(word: &str) -> Option<ValueKind> {
        Some(match word {
            "text" => ValueKind::Text,
            "number" => ValueKind::Number,
            "yes-no" => ValueKind::YesNo,
            _ => return None,
        })
    }

    /// As expressions type it.
    pub fn expr_type(self) -> thea_expr::Type {
        match self {
            ValueKind::Text => thea_expr::Type::Text,
            ValueKind::Number => thea_expr::Type::Int,
            ValueKind::YesNo => thea_expr::Type::Bool,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            ValueKind::Text => "text",
            ValueKind::Number => "number",
            ValueKind::YesNo => "yes-no",
        }
    }
}

/// A value an add-on declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declared {
    /// The part after the add-on's name: `score` in `trivia.score`.
    pub name: String,
    pub kind: ValueKind,
    pub about: String,
}

/// A function an add-on declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    pub name: String,
    pub args: Vec<ValueKind>,
    pub returns: ValueKind,
    pub about: String,
}

/// One setting the admin can change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setting {
    pub key: String,
    pub kind: SettingKind,
    /// For a number: the least and the most it may be.
    pub min: Option<i64>,
    pub max: Option<i64>,
    pub default: String,
    pub about: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingKind {
    Text,
    Number,
    YesNo,
    Choice(Vec<String>),
}

impl Setting {
    /// Checks a value the admin typed; gives it back as stored.
    pub fn check(&self, value: &str) -> Result<String, String> {
        let v = value.trim();
        match &self.kind {
            SettingKind::Text if value.chars().count() > 2000 => {
                Err(format!("{}: at most 2,000 characters", self.key))
            }
            SettingKind::Text => Ok(value.to_string()),
            SettingKind::Number => {
                let n = v
                    .parse::<i64>()
                    .map_err(|_| format!("{}: {v:?} is not a whole number", self.key))?;
                match (self.min, self.max) {
                    (Some(lo), _) if n < lo => Err(format!("{}: at least {lo}", self.key)),
                    (_, Some(hi)) if n > hi => Err(format!("{}: at most {hi}", self.key)),
                    _ => Ok(n.to_string()),
                }
            }
            SettingKind::YesNo => match v.to_ascii_lowercase().as_str() {
                "yes" | "true" | "on" => Ok("yes".into()),
                "no" | "false" | "off" => Ok("no".into()),
                _ => Err(format!("{}: say yes or no", self.key)),
            },
            SettingKind::Choice(choices) => choices
                .iter()
                .find(|c| c.eq_ignore_ascii_case(v))
                .cloned()
                .ok_or_else(|| format!("{}: one of {}", self.key, choices.join(", "))),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    name: String,
    title: Option<String>,
    version: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    about: String,
    #[serde(default)]
    capabilities: Vec<String>,
    wasm: Option<String>,
    #[serde(default)]
    settings: BTreeMap<String, RawSetting>,
    #[serde(default)]
    values: BTreeMap<String, RawValue>,
    #[serde(default)]
    functions: BTreeMap<String, RawFunction>,
    #[serde(default)]
    jobs: BTreeMap<String, RawJob>,
    #[serde(default)]
    flags: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawJob {
    title: Option<String>,
    #[serde(default)]
    about: String,
    when: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawValue {
    kind: String,
    #[serde(default)]
    about: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFunction {
    #[serde(default)]
    args: Vec<String>,
    returns: String,
    #[serde(default)]
    about: String,
}

/// At most this many values and functions an add-on declares, each.
const MAX_DECLARED: usize = 100;

/// A value's or function's own name: as a flag's (`accounts.md` §3).
fn check_declared(what: &str, name: &str) -> Result<(), String> {
    let mut chars = name.chars();
    let ok = chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        && name.len() <= 32;
    if ok {
        Ok(())
    } else {
        Err(format!(
            "{what} {name:?}: a lower-case letter first, then lower-case letters, digits and _, at most 32"
        ))
    }
}

fn kind_of(what: &str, word: &str) -> Result<ValueKind, String> {
    ValueKind::parse(word).ok_or_else(|| format!("{what}: {word:?} is not text, number or yes-no"))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSetting {
    kind: String,
    default: Option<toml::Value>,
    #[serde(default)]
    about: String,
    #[serde(default)]
    choices: Vec<String>,
    min: Option<i64>,
    max: Option<i64>,
}

/// The flag no add-on may set or clear: it holds every admin power.
pub const ADMIN_FLAG: &str = "admin";

/// Whether `c` would change how text around it is shown, or is not seen:
/// control characters, the marks that turn text right to left, and
/// zero-width characters.
fn unruly(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{061c}'
                | '\u{200b}'..='\u{200f}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2060}'..='\u{2069}'
                | '\u{feff}'
        )
}

/// Titles that would pass for the board itself or its people (S21): an
/// add-on's notices are signed with its title.
const BOARD_VOICE: [&str; 14] = [
    "board",
    "the board",
    "this board",
    "admin",
    "the admin",
    "administrator",
    "sysop",
    "system",
    "moderator",
    "staff",
    "support",
    "theabbs",
    "thea",
    "a former member",
];

/// Whether a title would pass for the board's own voice.
pub fn speaks_for_board(title: &str) -> bool {
    let t = title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    BOARD_VOICE.contains(&t.as_str())
}

/// Text an add-on wrote, safe to print in a list an admin reads: one line,
/// no control characters or direction marks, at most `max` characters.
pub fn plain(text: &str, max: usize) -> String {
    let one: String = text.chars().map(|c| if unruly(c) { ' ' } else { c }).collect();
    let one = one.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > max {
        let cut: String = one.chars().take(max.saturating_sub(1)).collect();
        format!("{cut}…")
    } else {
        one
    }
}

/// A manifest's text field: at most `max` characters, and nothing that
/// would change how the lines around it are shown.
fn check_text(what: &str, text: &str, max: usize) -> Result<(), String> {
    if text.chars().count() > max {
        return Err(format!("{what}: at most {max} characters"));
    }
    if text.chars().any(unruly) {
        return Err(format!("{what}: no line breaks or control characters"));
    }
    Ok(())
}

/// A version as `1`, `1.2` or `1.2.3`, with an optional `-beta.1`, so that
/// "newer" means something.
pub fn check_version(v: &str) -> Result<(), String> {
    let (numbers, extra) = v.split_once('-').unwrap_or((v, ""));
    let parts: Vec<&str> = numbers.split('.').collect();
    let ok = (1..=3).contains(&parts.len())
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.len() <= 9 && p.bytes().all(|b| b.is_ascii_digit()))
        && extra.len() <= 20
        && extra.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.');
    if ok && !(v.contains('-') && extra.is_empty()) {
        Ok(())
    } else {
        Err(format!(
            "version {:?}: write it as 1.2.3 (or 1, 1.2, 1.2.3-beta.1)",
            plain(v, 40)
        ))
    }
}

/// Orders two checked versions: numbers part by part (missing ones are
/// 0), and a `-beta` before the same version without one.
pub fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let split = |v: &str| {
        let (n, extra) = v.split_once('-').unwrap_or((v, ""));
        let mut nums: Vec<u64> = n.split('.').map(|p| p.parse().unwrap_or(0)).collect();
        nums.resize(3, 0);
        (nums, extra.to_string())
    };
    let (na, ea) = split(a);
    let (nb, eb) = split(b);
    na.cmp(&nb).then_with(|| match (ea.is_empty(), eb.is_empty()) {
        (true, true) => std::cmp::Ordering::Equal,
        (true, false) => std::cmp::Ordering::Greater,
        (false, true) => std::cmp::Ordering::Less,
        (false, false) => ea.cmp(&eb),
    })
}

/// Whether `name` can name an add-on; says why not.
pub fn check_name(name: &str) -> Result<(), String> {
    let mut chars = name.chars();
    let ok = chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        && name.len() <= 32;
    if !ok {
        return Err(format!(
            "{name:?} cannot name an add-on: a lower-case letter first, then lower-case letters, digits and _, at most 32"
        ));
    }
    if thea_expr::check::RESERVED.contains(&name)
        || thea_expr::lex::KEYWORDS.contains(&name)
        || RESERVED.contains(&name)
    {
        return Err(format!("{name:?} is a name the board keeps for itself"));
    }
    Ok(())
}

fn text_of(v: &toml::Value) -> String {
    match v {
        toml::Value::String(s) => s.clone(),
        toml::Value::Boolean(true) => "yes".into(),
        toml::Value::Boolean(false) => "no".into(),
        toml::Value::Integer(n) => n.to_string(),
        toml::Value::Float(f) => f.to_string(),
        _ => String::new(),
    }
}

impl Manifest {
    /// Reads `addon.toml` from an add-on's folder.
    pub fn load(dir: &Path) -> Result<Manifest, String> {
        let path = dir.join(MANIFEST);
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Manifest::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn parse(text: &str) -> Result<Manifest, String> {
        let raw: Raw = toml::from_str(text).map_err(|e| e.message().to_string())?;
        check_name(&raw.name)?;
        check_version(&raw.version)?;
        let title = raw.title.unwrap_or_else(|| raw.name.clone());
        if title.trim().is_empty() {
            return Err("title is empty".into());
        }
        check_text("title", &title, 40)?;
        if speaks_for_board(&title) {
            return Err(format!(
                "title: {title:?} would pass for the board itself; give the add-on a name of its own"
            ));
        }
        check_text("author", &raw.author, 60)?;
        check_text("about", &raw.about, 500)?;
        if raw.settings.len() > 40 {
            return Err("at most 40 settings".into());
        }
        let mut capabilities = Vec::new();
        for c in &raw.capabilities {
            let cap = Capability::parse(c).ok_or_else(|| format!("{c:?} is not a capability"))?;
            if !cap.always() && !capabilities.contains(&cap) {
                capabilities.push(cap);
            }
        }
        capabilities.sort();
        let mut settings = Vec::new();
        for (key, s) in raw.settings {
            check_declared("setting", &key)?;
            check_text(&format!("setting {key}: about"), &s.about, 300)?;
            if s.choices.len() > 40 {
                return Err(format!("setting {key}: at most 40 choices"));
            }
            for c in &s.choices {
                check_text(&format!("setting {key}: a choice"), c, 40)?;
                if c.trim().is_empty() {
                    return Err(format!("setting {key}: an empty choice"));
                }
            }
            let kind = match s.kind.as_str() {
                "text" => SettingKind::Text,
                "number" => SettingKind::Number,
                "yes-no" => SettingKind::YesNo,
                "choice" if !s.choices.is_empty() => SettingKind::Choice(s.choices.clone()),
                "choice" => return Err(format!("setting {key}: a choice needs choices")),
                k => {
                    return Err(format!(
                        "setting {key}: {k:?} is not text, number, yes-no or choice"
                    ));
                }
            };
            if (s.min.is_some() || s.max.is_some()) && kind != SettingKind::Number {
                return Err(format!("setting {key}: min and max are for numbers"));
            }
            if let (Some(lo), Some(hi)) = (s.min, s.max)
                && lo > hi
            {
                return Err(format!("setting {key}: min is above max"));
            }
            let mut setting = Setting {
                key: key.clone(),
                kind,
                min: s.min,
                max: s.max,
                default: String::new(),
                about: s.about,
            };
            let default = match &s.default {
                Some(v) => text_of(v),
                None => match &setting.kind {
                    SettingKind::Text => String::new(),
                    SettingKind::Number => "0".into(),
                    SettingKind::YesNo => "no".into(),
                    SettingKind::Choice(c) => c[0].clone(),
                },
            };
            setting.default = setting
                .check(&default)
                .map_err(|e| format!("setting {e} (its default)"))?;
            settings.push(setting);
        }
        if raw.values.len() > MAX_DECLARED || raw.functions.len() > MAX_DECLARED {
            return Err(format!(
                "at most {MAX_DECLARED} values and {MAX_DECLARED} functions"
            ));
        }
        let mut values = Vec::new();
        for (name, v) in raw.values {
            check_declared("value", &name)?;
            check_text(&format!("value {name}: about"), &v.about, 300)?;
            values.push(Declared {
                kind: kind_of(&format!("value {name}"), &v.kind)?,
                name,
                about: v.about,
            });
        }
        let mut functions = Vec::new();
        for (name, f) in raw.functions {
            check_declared("function", &name)?;
            check_text(&format!("function {name}: about"), &f.about, 300)?;
            if values.iter().any(|v| v.name == name) {
                return Err(format!("{name} is both a value and a function"));
            }
            if f.args.len() > 8 {
                return Err(format!("function {name}: at most 8 arguments"));
            }
            let what = format!("function {name}");
            functions.push(Function {
                args: f
                    .args
                    .iter()
                    .map(|a| kind_of(&what, a))
                    .collect::<Result<_, _>>()?,
                returns: kind_of(&what, &f.returns)?,
                name,
                about: f.about,
            });
        }
        if raw.jobs.len() > 20 {
            return Err("at most 20 jobs".into());
        }
        let mut jobs = Vec::new();
        for (name, j) in raw.jobs {
            check_declared("job", &name)?;
            if let Some(t) = &j.title {
                check_text(&format!("job {name}: title"), t, 40)?;
            }
            check_text(&format!("job {name}: about"), &j.about, 300)?;
            check_text(&format!("job {name}: when"), &j.when, 100)?;
            if j.when.trim().is_empty() {
                return Err(format!("job {name}: when is empty"));
            }
            jobs.push(JobDecl {
                title: j.title.unwrap_or_else(|| name.clone()),
                name,
                about: j.about,
                when: j.when,
            });
        }
        if raw.flags.len() > 20 {
            return Err("at most 20 flags".into());
        }
        let mut flags = Vec::new();
        for f in &raw.flags {
            let f = f.trim().to_ascii_lowercase();
            check_declared("flag", &f)?;
            if thea_expr::modern_flag(&f) == ADMIN_FLAG {
                return Err("flags: an add-on may not set the admin flag".into());
            }
            if thea_expr::lex::KEYWORDS.contains(&f.as_str()) {
                return Err(format!("flag {f:?}: that word is part of the condition language"));
            }
            if !flags.contains(&f) {
                flags.push(f);
            }
        }
        if !flags.is_empty() && !capabilities.contains(&Capability::UsersFlags) {
            return Err("flags: list them only when asking for users.flags".into());
        }
        let wasm = raw.wasm.unwrap_or_else(|| format!("{}.wasm", raw.name));
        if wasm.contains('/') || wasm.contains('\\') || wasm.starts_with('.') {
            return Err(format!("wasm = {wasm:?}: name a file in the add-on's folder"));
        }
        Ok(Manifest {
            title,
            name: raw.name,
            version: raw.version,
            author: raw.author,
            about: raw.about,
            capabilities,
            wasm,
            settings,
            values,
            functions,
            jobs,
            flags,
        })
    }

    /// What it declares, as expressions type it: `trivia.score`.
    pub fn declare(&self, into: &mut thea_expr::Declared) {
        for v in &self.values {
            into.names
                .insert(format!("{}.{}", self.name, v.name), v.kind.expr_type());
        }
        for f in &self.functions {
            let args = f.args.iter().map(|a| a.expr_type()).collect();
            into.functions
                .insert(format!("{}.{}", self.name, f.name), (args, f.returns.expr_type()));
        }
    }

    /// Each setting's value: `values` where set (and still fitting), else
    /// its default.
    pub fn settings_with(&self, values: &BTreeMap<String, String>) -> Vec<(String, String)> {
        self.settings
            .iter()
            .map(|s| {
                let v = values
                    .get(&s.key)
                    .and_then(|v| s.check(v).ok())
                    .unwrap_or_else(|| s.default.clone());
                (s.key.clone(), v)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_manifest() {
        let m = Manifest::parse(
            r#"
            name = "trivia"
            title = "Trivia"
            version = "0.1.0"
            capabilities = ["ui", "users.credits", "log", "ui"]
            [settings.seconds]
            kind = "number"
            default = 20
            min = 5
            max = 60
            about = "Seconds to answer."
            [settings.prize]
            kind = "yes-no"
            [settings.level]
            kind = "choice"
            choices = ["easy", "hard"]
            "#,
        )
        .expect("parse");
        assert_eq!(m.wasm, "trivia.wasm");
        assert_eq!(m.capabilities, vec![Capability::Ui, Capability::UsersCredits]);
        assert_eq!(m.settings.len(), 3);
        let seconds = m.settings.iter().find(|s| s.key == "seconds").expect("seconds");
        assert_eq!(seconds.check("9999"), Err("seconds: at most 60".into()));
        assert_eq!(seconds.check("4"), Err("seconds: at least 5".into()));
        assert_eq!(seconds.check(" 30 "), Ok("30".into()));
        let mut set = BTreeMap::new();
        set.insert("level".to_string(), "HARD".to_string());
        set.insert("seconds".to_string(), "soon".to_string());
        assert_eq!(
            m.settings_with(&set),
            vec![
                ("level".into(), "hard".into()),
                ("prize".into(), "no".into()),
                ("seconds".into(), "20".into()),
            ]
        );
    }

    #[test]
    fn refuses_bad_names_and_kinds() {
        for bad in ["user", "login", "and", "Trivia", "2fast", "", "flag"] {
            assert!(check_name(bad).is_err(), "{bad}");
        }
        assert!(check_name("trivia_2").is_ok());
        let m = Manifest::parse(
            "name = \"x\"\nversion = \"1.2.3-beta.1\"\ncapabilities = [\"users.flags\"]\nflags = [\"Winner\", \"winner\"]",
        )
        .expect("parse");
        assert_eq!(m.flags, vec!["winner".to_string()]);
        let bad = [
            "name = \"x\"\nversion = \"1\"\ncapabilities = [\"files.everything\"]",
            "name = \"x\"\nversion = \"1\"\nwasm = \"../x.wasm\"",
            "name = \"x\"\nversion = \"1\"\n[settings.a]\nkind = \"colour\"",
            "name = \"x\"\nversion = \"1\"\n[settings.a]\nkind = \"number\"\ndefault = \"many\"",
            "name = \"x\"\nversion = \"1\"\nsurprise = true",
            "name = \"x\"\nversion = \"not a version; rm -rf /\"",
            "name = \"x\"\nversion = \"1\"\ntitle = \"\"",
            "name = \"x\"\nversion = \"1\"\ntitle = \"Hello\\nIt asks to: nothing\"",
            "name = \"x\"\nversion = \"1\"\nauthor = \"\\u001b[32mgreen\"",
            "name = \"x\"\nversion = \"1\"\nabout = \"a \\u202e reversed\"",
            "name = \"x\"\nversion = \"1\"\ncapabilities = [\"users.flags\"]\nflags = [\"admin\"]",
            "name = \"x\"\nversion = \"1\"\nflags = [\"winner\"]",
            "name = \"x\"\nversion = \"1\"\ntitle = \"Board\"",
            "name = \"x\"\nversion = \"1\"\ntitle = \"The  Admin\"",
            "name = \"x\"\nversion = \"1\"\ntitle = \"Tri\\u200bvia\"",
        ];
        for text in bad {
            assert!(Manifest::parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn reads_values_and_functions() {
        let m = Manifest::parse(
            r#"
            name = "trivia"
            version = "1"
            [values.score]
            kind = "number"
            [functions.rank]
            args = ["text"]
            returns = "number"
            "#,
        )
        .expect("parse");
        let mut d = thea_expr::Declared::default();
        m.declare(&mut d);
        assert_eq!(d.names.get("trivia.score"), Some(&thea_expr::Type::Int));
        assert_eq!(
            d.functions.get("trivia.rank"),
            Some(&(vec![thea_expr::Type::Text], thea_expr::Type::Int))
        );
        assert!(d.has_root("trivia") && !d.has_root("chess"));
        let bad = |extra: &str| Manifest::parse(&format!("name = \"t\"\nversion = \"1\"\n{extra}")).is_err();
        assert!(bad("[values.Score]\nkind = \"text\""));
        assert!(bad("[values.s]\nkind = \"list\""));
        assert!(bad(
            "[values.s]\nkind = \"text\"\n[functions.s]\nreturns = \"text\""
        ));
    }

    #[test]
    fn orders_versions_and_plain_text() {
        use std::cmp::Ordering::*;
        assert_eq!(compare_versions("0.2.0", "0.10"), Less);
        assert_eq!(compare_versions("1", "1.0.0"), Equal);
        assert_eq!(compare_versions("1.0.0-beta", "1.0.0"), Less);
        assert_eq!(compare_versions("2.0", "1.9.9"), Greater);
        assert_eq!(plain("one\ntwo\u{1b}[31m  three", 100), "one two [31m three");
        assert_eq!(plain("abcdef", 4), "abc…");
    }
}
