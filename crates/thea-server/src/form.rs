//! Checking a submitted form against the screen on display.
//!
//! The terminal checks fields too, for the member's sake; the server checks
//! again because it trusts nothing the terminal sends (protocol.md §1).

use std::collections::BTreeMap;
use thea_proto::msg::FieldValue;
use thea_screen::resolve::{Control, RItem, Resolution};
use thea_screen::types::FieldKind;

/// A submitted form, by field id.
#[derive(Debug, Default, Clone)]
pub struct Form {
    pub text: BTreeMap<String, String>,
    pub on: BTreeMap<String, bool>,
    /// Ids of password fields, which are never sent back.
    pub secret: Vec<String>,
}

impl Form {
    pub fn get(&self, id: &str) -> &str {
        self.text.get(id).map(String::as_str).unwrap_or("")
    }

    pub fn is_on(&self, id: &str) -> bool {
        self.on.get(id).copied().unwrap_or(false)
    }

    /// The values to fill in again when the screen comes back, by field id:
    /// everything except passwords.
    pub fn kept(&self) -> BTreeMap<String, FieldValue> {
        let mut out = BTreeMap::new();
        for (id, v) in &self.text {
            if !self.secret.contains(id) {
                out.insert(id.clone(), FieldValue::Text(v.clone()));
            }
        }
        for (id, on) in &self.on {
            out.insert(id.clone(), FieldValue::On(*on));
        }
        out
    }
}

/// What went wrong with a form.
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The message was not something this terminal could have sent:
    /// ignored and logged.
    Hostile(String),
    /// A field breaks its own rules: the member is told.
    Field(String),
}

/// Checks `fields` against the screen's field controls and makes a [`Form`].
pub fn check(res: &Resolution, fields: &[(u32, FieldValue)]) -> Result<Form, Refusal> {
    let mut by_control: BTreeMap<u32, &FieldValue> = BTreeMap::new();
    for (c, v) in fields {
        if by_control.insert(*c, v).is_some() {
            return Err(Refusal::Hostile(format!("field {c} sent twice")));
        }
    }
    let mut form = Form::default();
    for item in &res.screen.items {
        let RItem::Field {
            control,
            kind,
            label,
            required,
            pattern,
            hint,
            ..
        } = item
        else {
            continue;
        };
        let Some(Control::Field { id, .. }) = res.controls.get(*control as usize) else {
            return Err(Refusal::Hostile(format!("control {control} is not a field")));
        };
        let name = if label.trim().is_empty() {
            id.as_str()
        } else {
            label.as_str()
        };
        let value = by_control.remove(control);
        match (kind, value) {
            (FieldKind::Check, None) => {
                form.on.insert(id.clone(), false);
            }
            (FieldKind::Check, Some(FieldValue::On(on))) => {
                if *required && !on {
                    return Err(Refusal::Field(format!("Please tick \u{201c}{name}\u{201d}.")));
                }
                form.on.insert(id.clone(), *on);
            }
            (FieldKind::Check, Some(_)) | (_, Some(FieldValue::On(_))) => {
                return Err(Refusal::Hostile(format!("field {id} sent as the wrong kind")));
            }
            (kind, v) => {
                let text = match v {
                    // Member text loses direction marks and invisible
                    // characters (S4); a password is taken as typed.
                    Some(FieldValue::Text(t)) if *kind == FieldKind::Password => t.clone(),
                    Some(FieldValue::Text(t)) => thea_store::text::plain(t),
                    _ => String::new(),
                };
                if text.chars().any(|c| c.is_control() && c != '\n' && c != '\t') {
                    return Err(Refusal::Hostile(format!("field {id} has control characters")));
                }
                let len = text.chars().count();
                let blank = text.trim().is_empty();
                if *required && blank {
                    return Err(Refusal::Field(fill_in(name)));
                }
                match kind {
                    FieldKind::Text { max } | FieldKind::MultiLine { max } if len > *max as usize => {
                        return Err(Refusal::Hostile(format!("field {id} is longer than {max}")));
                    }
                    FieldKind::Text { .. } if text.contains('\n') => {
                        return Err(Refusal::Hostile(format!("field {id} has a line break")));
                    }
                    FieldKind::Password if len > 1024 => {
                        return Err(Refusal::Hostile(format!("field {id} is too long")));
                    }
                    FieldKind::Number { min, max } if !blank => match text.trim().parse::<i64>() {
                        Ok(n) if (*min..=*max).contains(&n) => {}
                        _ => {
                            return Err(Refusal::Field(format!(
                                "\u{201c}{name}\u{201d} is a number from {min} to {max}."
                            )));
                        }
                    },
                    FieldKind::Choice(options) if !blank && !options.contains(&text) => {
                        return Err(Refusal::Hostile(format!("field {id} is not one of its choices")));
                    }
                    FieldKind::Password => form.secret.push(id.clone()),
                    _ => {}
                }
                if let Some(p) = pattern
                    && !blank
                    && !whole_match(p, &text)
                {
                    let why = if hint.trim().is_empty() {
                        format!("\u{201c}{name}\u{201d} is not in the right form.")
                    } else {
                        hint.clone()
                    };
                    return Err(Refusal::Field(why));
                }
                form.text.insert(id.clone(), text);
            }
        }
    }
    if let Some(c) = by_control.keys().next() {
        return Err(Refusal::Hostile(format!(
            "control {c} is not a field on this screen"
        )));
    }
    Ok(form)
}

/// The checker has already made sure the pattern compiles (D-32); one that
/// does not here matches nothing.
fn whole_match(pattern: &str, text: &str) -> bool {
    regex::Regex::new(&format!("^(?:{pattern})$")).is_ok_and(|r| r.is_match(text))
}

/// "Please fill in …" for a field named `name`. A name such as "Your
/// username" (a placeholder, as on the sign-in screen) reads as words of
/// the sentence (T15); any other is quoted.
fn fill_in(name: &str) -> String {
    match name.strip_prefix("Your ").or_else(|| name.strip_prefix("your ")) {
        Some(rest) if !rest.trim().is_empty() => {
            format!("Please fill in your {}.", rest.trim_end_matches('.'))
        }
        _ => format!("Please fill in \u{201c}{name}\u{201d}."),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use std::path::Path;
    use std::sync::Arc;
    use thea_screen::package::Package;
    use thea_screen::resolve::{NoLibrary, resolve};

    fn screen() -> Resolution {
        let src = r#"Screen(format: 1, background: Solid("black"), items: [
            Field(id: "name", rect: (0, 0, 9, 9), kind: Text(max: 5), label: "Name", required: true),
            Field(id: "age", rect: (0, 0, 9, 9), kind: Number(min: 1, max: 120)),
            Field(id: "pw", rect: (0, 0, 9, 9), kind: Password),
            Field(id: "ok", rect: (0, 0, 9, 9), kind: Check),
            Field(id: "zip", rect: (0, 0, 9, 9), kind: Text(max: 9), pattern: Some("[0-9]{5}"), hint: "Five digits."),
        ])"#;
        let pkg = Arc::new(Package::from_source(Path::new("t.screen"), src).unwrap());
        resolve("t", &pkg, &crate::facts::Table::default(), &NoLibrary)
    }

    fn t(s: &str) -> FieldValue {
        FieldValue::Text(s.into())
    }

    #[test]
    fn fill_in_reads_as_a_sentence() {
        assert_eq!(fill_in("Your username"), "Please fill in your username.");
        assert_eq!(fill_in("Username"), "Please fill in \u{201c}Username\u{201d}.");
    }

    #[test]
    fn good_forms_pass_and_passwords_are_not_kept() {
        let r = screen();
        let f = check(
            &r,
            &[
                (0, t("Ann")),
                (1, t("42")),
                (2, t("secret")),
                (3, FieldValue::On(true)),
                (4, t("12345")),
            ],
        )
        .unwrap();
        assert_eq!(f.get("pw"), "secret");
        assert!(f.is_on("ok"));
        let kept = f.kept();
        assert_eq!(kept.get("name"), Some(&t("Ann")));
        assert!(!kept.contains_key("pw"));
        // Optional fields may be left out.
        check(&r, &[(0, t("Ann"))]).unwrap();
    }

    #[test]
    fn visitor_mistakes_are_explained() {
        let r = screen();
        let field = |fields: &[(u32, FieldValue)]| match check(&r, fields) {
            Err(Refusal::Field(why)) => why,
            other => panic!("{other:?}"),
        };
        assert!(field(&[(0, t("  "))]).contains("Name"));
        assert!(field(&[(0, t("Ann")), (1, t("200"))]).contains("1 to 120"));
        assert_eq!(field(&[(0, t("Ann")), (4, t("1234"))]), "Five digits.");
    }

    #[test]
    fn impossible_messages_are_hostile() {
        let r = screen();
        for fields in [
            vec![(0, t("toolong"))],
            vec![(0, t("Ann")), (0, t("Bob"))],
            vec![(0, FieldValue::On(true))],
            vec![(0, t("Ann")), (3, t("yes"))],
            vec![(0, t("Ann")), (99, t("x"))],
            vec![(0, t("A\u{0}n"))],
            vec![(0, t("A\nn"))],
        ] {
            assert!(
                matches!(check(&r, &fields), Err(Refusal::Hostile(_))),
                "{fields:?}"
            );
        }
    }
}
