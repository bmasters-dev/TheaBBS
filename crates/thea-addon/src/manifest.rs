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
const RESERVED: [&str; 12] = [
    "len",
    "login",
    "guest",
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
    /// What the sysop and callers read: "Trivia".
    pub title: String,
    pub version: String,
    pub author: String,
    pub about: String,
    /// What it asks to do, beyond what every add-on may.
    pub capabilities: Vec<Capability>,
    /// The component, relative to the add-on's folder.
    pub wasm: String,
    pub settings: Vec<Setting>,
}

/// One setting the sysop can change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setting {
    pub key: String,
    pub kind: SettingKind,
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
    /// Checks a value the sysop typed; gives it back as stored.
    pub fn check(&self, value: &str) -> Result<String, String> {
        let v = value.trim();
        match &self.kind {
            SettingKind::Text => Ok(value.to_string()),
            SettingKind::Number => v
                .parse::<i64>()
                .map(|n| n.to_string())
                .map_err(|_| format!("{}: {v:?} is not a whole number", self.key)),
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
        if raw.version.trim().is_empty() {
            return Err("version is empty".into());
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
            let mut setting = Setting {
                key: key.clone(),
                kind,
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
        let wasm = raw.wasm.unwrap_or_else(|| format!("{}.wasm", raw.name));
        if wasm.contains('/') || wasm.contains('\\') || wasm.starts_with('.') {
            return Err(format!("wasm = {wasm:?}: name a file in the add-on's folder"));
        }
        Ok(Manifest {
            title: raw.title.unwrap_or_else(|| raw.name.clone()),
            name: raw.name,
            version: raw.version,
            author: raw.author,
            about: raw.about,
            capabilities,
            wasm,
            settings,
        })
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
        let bad = [
            "name = \"x\"\nversion = \"1\"\ncapabilities = [\"files.everything\"]",
            "name = \"x\"\nversion = \"1\"\nwasm = \"../x.wasm\"",
            "name = \"x\"\nversion = \"1\"\n[settings.a]\nkind = \"colour\"",
            "name = \"x\"\nversion = \"1\"\n[settings.a]\nkind = \"number\"\ndefault = \"many\"",
            "name = \"x\"\nversion = \"1\"\nsurprise = true",
        ];
        for text in bad {
            assert!(Manifest::parse(text).is_err(), "{text}");
        }
    }
}
