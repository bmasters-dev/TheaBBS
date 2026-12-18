//! Profile fields the admin defines (accounts.md §2a): each has a kind,
//! and says whether other members see and search it or only the admin.
//! Values live in `user_fields`, checked here by [`check_value`], which
//! the board, the configuration app and the admin tool all use.

use crate::{Store, StoreError};
use sqlx::Row;

/// The longest text value, and the longest label, help line and choice.
pub const MAX_TEXT: usize = 100;
/// The longest paragraph.
pub const MAX_PARAGRAPH: usize = 1000;
pub const MAX_LABEL: usize = 40;
pub const MAX_HELP: usize = 120;
pub const MAX_CHOICES: usize = 30;
/// The most fields a board may define.
pub const MAX_FIELDS: usize = 40;

/// What a field holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// One line.
    Text,
    /// Several lines.
    Paragraph,
    Number,
    Date,
    YesNo,
    Choice,
}

impl Kind {
    pub const ALL: [Kind; 6] = [
        Kind::Text,
        Kind::Paragraph,
        Kind::Number,
        Kind::Date,
        Kind::YesNo,
        Kind::Choice,
    ];

    /// The stored name, also typed in `thea-admin`.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Text => "text",
            Kind::Paragraph => "paragraph",
            Kind::Number => "number",
            Kind::Date => "date",
            Kind::YesNo => "yes_no",
            Kind::Choice => "choice",
        }
    }

    /// "a date", for the admin.
    pub fn words(self) -> &'static str {
        match self {
            Kind::Text => "a line of text",
            Kind::Paragraph => "a paragraph",
            Kind::Number => "a number",
            Kind::Date => "a date",
            Kind::YesNo => "yes or no",
            Kind::Choice => "a choice from a list",
        }
    }

    pub fn from_name(n: &str) -> Option<Kind> {
        let n = n.trim().to_ascii_lowercase().replace('-', "_");
        Kind::ALL.into_iter().find(|k| k.name() == n)
    }
}

/// Who besides the member sees and searches a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShownTo {
    /// Every member: shown with them in Search, and searched.
    Members,
    /// The admins only (members holding `admin.users`).
    Admins,
}

impl ShownTo {
    pub fn name(self) -> &'static str {
        match self {
            ShownTo::Members => "members",
            ShownTo::Admins => "admins",
        }
    }

    pub fn from_name(n: &str) -> Option<ShownTo> {
        match n.trim().to_ascii_lowercase().as_str() {
            "members" => Some(ShownTo::Members),
            // `admin` is the word before D-83.
            "admins" | "admin" | "sysop" | "sysops" => Some(ShownTo::Admins),
            _ => None,
        }
    }
}

/// One field's definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileField {
    /// Lower case letters, digits and `_`: `user.field.<key>` on screens.
    pub key: String,
    pub label: String,
    pub kind: Kind,
    /// For a choice, in order.
    pub choices: Vec<String>,
    /// A line under the field, for the member.
    pub help: String,
    pub shown_to: ShownTo,
}

/// Whether `key` may name a field.
pub fn valid_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 32
        && key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        && key.as_bytes()[0].is_ascii_lowercase()
}

/// Checks a definition; says what is wrong in plain words.
pub fn check_field(f: &ProfileField) -> Result<(), String> {
    if !valid_key(&f.key) {
        return Err(format!(
            "{:?} cannot name a field: use lower case letters, digits and _, starting with a letter, at most 32.",
            f.key
        ));
    }
    let label = f.label.trim();
    if label.is_empty() || label.chars().count() > MAX_LABEL {
        return Err(format!("A field's name is 1 to {MAX_LABEL} characters."));
    }
    if f.help.chars().count() > MAX_HELP {
        return Err(format!("The help line is at most {MAX_HELP} characters."));
    }
    if [&f.label, &f.help]
        .iter()
        .any(|s| s.chars().any(char::is_control))
    {
        return Err("One line each, please.".into());
    }
    if f.kind == Kind::Choice {
        if f.choices.is_empty() {
            return Err("A choice field needs at least one choice.".into());
        }
        if f.choices.len() > MAX_CHOICES {
            return Err(format!("At most {MAX_CHOICES} choices."));
        }
        for c in &f.choices {
            if c.trim().is_empty() || c.chars().count() > MAX_LABEL || c.chars().any(char::is_control) {
                return Err(format!("Each choice is one line of 1 to {MAX_LABEL} characters."));
            }
        }
        let mut seen: Vec<String> = f.choices.iter().map(|c| c.trim().to_lowercase()).collect();
        seen.sort();
        seen.dedup();
        if seen.len() != f.choices.len() {
            return Err("Each choice only once, please.".into());
        }
    }
    Ok(())
}

fn days_in(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        _ => 28,
    }
}

/// A value as typed for `f`, made tidy for storing: `Ok("")` clears it.
/// The refusal names the field.
pub fn check_value(f: &ProfileField, value: &str) -> Result<String, String> {
    // Direction marks and invisible characters are taken out (S4).
    let v = crate::text::plain(value);
    let v = v.trim();
    if v.is_empty() {
        return Ok(String::new());
    }
    let name = &f.label;
    if f.kind == Kind::Paragraph {
        let v = v.replace("\r\n", "\n");
        if v.chars().any(|c| c.is_control() && c != '\n') {
            return Err(format!("{name}: plain text, please."));
        }
        if v.chars().count() > MAX_PARAGRAPH {
            return Err(format!("{name}: at most {MAX_PARAGRAPH} characters."));
        }
        return Ok(v);
    }
    if v.chars().any(char::is_control) {
        return Err(format!("{name}: one line, please."));
    }
    match f.kind {
        Kind::Text | Kind::Paragraph => {
            if v.chars().count() > MAX_TEXT {
                return Err(format!("{name}: at most {MAX_TEXT} characters."));
            }
            Ok(v.to_string())
        }
        Kind::Number => {
            let digits = v.strip_prefix('-').unwrap_or(v);
            let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
            let ok = !whole.is_empty()
                && whole.bytes().all(|b| b.is_ascii_digit())
                && part.bytes().all(|b| b.is_ascii_digit())
                && !(digits.contains('.') && part.is_empty())
                && v.len() <= 20;
            if ok {
                Ok(v.to_string())
            } else {
                Err(format!("{name}: a number, like 42 or 2.5."))
            }
        }
        Kind::Date => {
            let bad = || format!("{name}: a date as year-month-day, like 1984-03-14.");
            let parts: Vec<&str> = v.split('-').collect();
            let [y, m, d] = parts.as_slice() else {
                return Err(bad());
            };
            let (Ok(y), Ok(m), Ok(d)) = (y.parse::<i64>(), m.parse::<i64>(), d.parse::<i64>()) else {
                return Err(bad());
            };
            if !(1..=9999).contains(&y) || !(1..=12).contains(&m) || d < 1 {
                return Err(bad());
            }
            // Written right, but no such day (T20).
            if d > days_in(y, m) {
                return Err(format!(
                    "{name}: there is no {y:04}-{m:02}-{d:02}; that month has {} days.",
                    days_in(y, m)
                ));
            }
            Ok(format!("{y:04}-{m:02}-{d:02}"))
        }
        Kind::YesNo => match v.to_ascii_lowercase().as_str() {
            "yes" | "y" | "true" | "on" => Ok("yes".into()),
            "no" | "n" | "false" | "off" => Ok("no".into()),
            _ => Err(format!("{name}: yes or no.")),
        },
        Kind::Choice => f
            .choices
            .iter()
            .find(|c| c.eq_ignore_ascii_case(v))
            .cloned()
            .ok_or_else(|| format!("{name}: one of {}.", f.choices.join(", "))),
    }
}

fn field(r: &sqlx::sqlite::SqliteRow) -> ProfileField {
    ProfileField {
        key: r.get("key"),
        label: r.get("label"),
        kind: Kind::from_name(&r.get::<String, _>("kind")).unwrap_or(Kind::Text),
        choices: r
            .get::<String, _>("choices")
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(str::to_string)
            .collect(),
        help: r.get("help"),
        shown_to: ShownTo::from_name(&r.get::<String, _>("shown_to")).unwrap_or(ShownTo::Admins),
    }
}

fn refused(s: String) -> StoreError {
    StoreError::Refused(s)
}

impl Store {
    /// The board's fields, in the order members see them.
    /// What a member wrote about themselves, a line each: "Where: …",
    /// "About: …", then each field answered, by its name. For an admin
    /// judging a report, in either program (the guide test's C6).
    pub async fn profile_words(&self, user_id: i64) -> Result<String, StoreError> {
        let (location, about) = self.profile(user_id).await?;
        let values = self.user_fields(user_id).await?;
        let mut words = Vec::new();
        if !location.is_empty() {
            words.push(format!("Where: {location}"));
        }
        if !about.is_empty() {
            words.push(format!("About: {about}"));
        }
        for f in self.profile_fields().await? {
            if let Some((_, v)) = values.iter().find(|(k, _)| *k == f.key) {
                words.push(format!("{}: {v}", f.label));
            }
        }
        Ok(words.join("\n"))
    }

    pub async fn profile_fields(&self) -> Result<Vec<ProfileField>, StoreError> {
        let rows = sqlx::query("SELECT * FROM profile_fields ORDER BY position, key")
            .fetch_all(&self.pool)
            .await?;
        Ok(rows.iter().map(field).collect())
    }

    /// Adds a field at the end.
    pub async fn add_profile_field(&self, f: &ProfileField) -> Result<(), StoreError> {
        check_field(f).map_err(refused)?;
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let (n, last): (i64, Option<i64>) =
            sqlx::query_as("SELECT count(*), max(position) FROM profile_fields")
                .fetch_one(&mut *tx)
                .await?;
        if usize::try_from(n).unwrap_or(0) >= MAX_FIELDS {
            return Err(refused(format!(
                "A board has at most {MAX_FIELDS} profile fields."
            )));
        }
        let r = sqlx::query(
            "INSERT INTO profile_fields (key, label, kind, choices, help, shown_to, position)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&f.key)
        .bind(f.label.trim())
        .bind(f.kind.name())
        .bind(f.choices.join("\n"))
        .bind(f.help.trim())
        .bind(f.shown_to.name())
        .bind(last.unwrap_or(0) + 1)
        .execute(&mut *tx)
        .await;
        match r {
            Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
                return Err(refused(format!("There is a field called {} already.", f.key)));
            }
            r => {
                r?;
            }
        }
        tx.commit().await?;
        Ok(())
    }

    /// Changes a field's definition (not its key). Each member's answer
    /// is checked again: one that still fits is kept (made tidy the new
    /// way), one that no longer does, such as words where a number is now
    /// asked for or a choice taken off the list, is cleared, so nobody is
    /// left with an answer the board refuses. Says how many were cleared.
    pub async fn update_profile_field(&self, f: &ProfileField) -> Result<u64, StoreError> {
        check_field(f).map_err(refused)?;
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let r = sqlx::query(
            "UPDATE profile_fields SET label = ?, kind = ?, choices = ?, help = ?, shown_to = ? WHERE key = ?",
        )
        .bind(f.label.trim())
        .bind(f.kind.name())
        .bind(f.choices.join("\n"))
        .bind(f.help.trim())
        .bind(f.shown_to.name())
        .bind(&f.key)
        .execute(&mut *tx)
        .await?;
        if r.rows_affected() == 0 {
            return Err(refused(format!("There is no field called {}.", f.key)));
        }
        let answers: Vec<(i64, String)> =
            sqlx::query_as("SELECT user_id, value FROM user_fields WHERE key = ?")
                .bind(&f.key)
                .fetch_all(&mut *tx)
                .await?;
        let (mut cleared, mut changed) = (0, false);
        for (user, value) in answers {
            match check_value(f, &value) {
                Ok(v) if v == value => {}
                Ok(v) if !v.is_empty() => {
                    changed = true;
                    sqlx::query("UPDATE user_fields SET value = ? WHERE user_id = ? AND key = ?")
                        .bind(v)
                        .bind(user)
                        .bind(&f.key)
                        .execute(&mut *tx)
                        .await?;
                }
                _ => {
                    sqlx::query("DELETE FROM user_fields WHERE user_id = ? AND key = ?")
                        .bind(user)
                        .bind(&f.key)
                        .execute(&mut *tx)
                        .await?;
                    cleared += 1;
                }
            }
        }
        if changed || cleared > 0 {
            // Open screens and windows show members' answers again.
            crate::templates::bump(&mut tx).await?;
        }
        tx.commit().await?;
        Ok(cleared)
    }

    /// How many members' answers would no longer fit `f`, the field as it
    /// would be changed: the answers [`Store::update_profile_field`] clears.
    pub async fn unfit_answers(&self, f: &ProfileField) -> Result<u64, StoreError> {
        let answers: Vec<(String,)> = sqlx::query_as("SELECT value FROM user_fields WHERE key = ?")
            .bind(&f.key)
            .fetch_all(&self.pool)
            .await?;
        Ok(answers
            .iter()
            .filter(|(v,)| !matches!(check_value(f, v), Ok(v) if !v.is_empty()))
            .count() as u64)
    }

    /// Removes a field and every member's value for it; says how many
    /// values went.
    pub async fn remove_profile_field(&self, key: &str) -> Result<u64, StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let r = sqlx::query("DELETE FROM profile_fields WHERE key = ?")
            .bind(key)
            .execute(&mut *tx)
            .await?;
        if r.rows_affected() == 0 {
            return Err(refused(format!("There is no field called {key}.")));
        }
        let values = sqlx::query("DELETE FROM user_fields WHERE key = ?")
            .bind(key)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        tx.commit().await?;
        Ok(values)
    }

    /// Moves a field one place up or down the list.
    pub async fn move_profile_field(&self, key: &str, up: bool) -> Result<(), StoreError> {
        let fields = self.profile_fields().await?;
        let Some(i) = fields.iter().position(|f| f.key == key) else {
            return Err(refused(format!("There is no field called {key}.")));
        };
        let j = if up {
            i.checked_sub(1)
        } else {
            Some(i + 1).filter(|j| *j < fields.len())
        };
        let Some(j) = j else { return Ok(()) };
        let mut order: Vec<&str> = fields.iter().map(|f| f.key.as_str()).collect();
        order.swap(i, j);
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        for (n, k) in order.iter().enumerate() {
            sqlx::query("UPDATE profile_fields SET position = ? WHERE key = ?")
                .bind(i64::try_from(n).unwrap_or(0) + 1)
                .bind(k)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Sets a member's values for the board's fields, all or nothing:
    /// each checked against its field. Keys the board does not define are
    /// refused; a field left out keeps its value.
    pub async fn set_profile_values(
        &self,
        user_id: i64,
        values: &[(String, String)],
    ) -> Result<(), StoreError> {
        let fields = self.profile_fields().await?;
        let mut tidy = Vec::new();
        for (k, v) in values {
            let f = fields
                .iter()
                .find(|f| &f.key == k)
                .ok_or_else(|| refused(format!("This board has no field called {k}.")))?;
            tidy.push((k.clone(), check_value(f, v).map_err(refused)?));
        }
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        for (k, v) in tidy {
            if v.is_empty() {
                sqlx::query("DELETE FROM user_fields WHERE user_id = ? AND key = ?")
                    .bind(user_id)
                    .bind(&k)
                    .execute(&mut *tx)
                    .await?;
            } else {
                sqlx::query(
                    "INSERT INTO user_fields (user_id, key, value) VALUES (?, ?, ?)
                     ON CONFLICT (user_id, key) DO UPDATE SET value = excluded.value",
                )
                .bind(user_id)
                .bind(&k)
                .bind(&v)
                .execute(&mut *tx)
                .await?;
            }
        }
        tx.commit().await?;
        Ok(())
    }

    /// Every member's values for these keys: (user id, key, value).
    pub async fn field_values(&self, keys: &[String]) -> Result<Vec<(i64, String, String)>, StoreError> {
        if keys.is_empty() {
            return Ok(Vec::new());
        }
        let list: Vec<String> = keys.iter().map(|k| format!("\"{k}\"")).collect();
        Ok(sqlx::query_as(
            "SELECT user_id, key, value FROM user_fields WHERE key IN (SELECT value FROM json_each(?))",
        )
        .bind(format!("[{}]", list.join(",")))
        .fetch_all(&self.pool)
        .await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(kind: Kind) -> ProfileField {
        ProfileField {
            key: "x".into(),
            label: "Thing".into(),
            kind,
            choices: vec!["Amiga".into(), "Atari ST".into()],
            help: String::new(),
            shown_to: ShownTo::Members,
        }
    }

    #[test]
    fn values_are_checked_by_kind() {
        assert_eq!(check_value(&f(Kind::Text), "  hi  "), Ok("hi".into()));
        assert!(check_value(&f(Kind::Text), &"x".repeat(101)).is_err());
        assert_eq!(check_value(&f(Kind::Number), "2400"), Ok("2400".into()));
        assert_eq!(check_value(&f(Kind::Number), "-2.5"), Ok("-2.5".into()));
        for bad in ["2.", ".5", "1e3", "12a", "--1"] {
            assert!(check_value(&f(Kind::Number), bad).is_err(), "{bad}");
        }
        assert_eq!(check_value(&f(Kind::Date), "1984-3-4"), Ok("1984-03-04".into()));
        assert_eq!(check_value(&f(Kind::Date), "2000-02-29"), Ok("2000-02-29".into()));
        for bad in ["1900-02-29", "2026-13-01", "2026-04-31", "March 4", "2026/01/01"] {
            assert!(check_value(&f(Kind::Date), bad).is_err(), "{bad}");
        }
        // A date written right but not on the calendar says so, not the format.
        let e = check_value(&f(Kind::Date), "1990-02-30").expect_err("no such day");
        assert!(
            e.contains("there is no 1990-02-30; that month has 28 days"),
            "{e}"
        );
        assert_eq!(check_value(&f(Kind::YesNo), "Y"), Ok("yes".into()));
        assert!(check_value(&f(Kind::YesNo), "maybe").is_err());
        assert_eq!(check_value(&f(Kind::Choice), "amiga"), Ok("Amiga".into()));
        assert!(check_value(&f(Kind::Choice), "C64").is_err());
        assert_eq!(check_value(&f(Kind::Number), " "), Ok(String::new()));
        assert_eq!(
            check_value(&f(Kind::Paragraph), "one\r\ntwo\n"),
            Ok("one\ntwo".into())
        );
        assert!(check_value(&f(Kind::Text), "one\ntwo").is_err());
        assert!(check_value(&f(Kind::Paragraph), "bell\u{7}").is_err());
    }

    #[test]
    fn definitions_are_checked() {
        assert!(check_field(&f(Kind::Choice)).is_ok());
        let mut bad = f(Kind::Choice);
        bad.choices = vec!["A".into(), "a".into()];
        assert!(check_field(&bad).is_err());
        bad.choices.clear();
        assert!(check_field(&bad).is_err());
        let mut key = f(Kind::Text);
        for k in ["", "Pet", "1st", "a b", "pet-name"] {
            key.key = k.into();
            assert!(check_field(&key).is_err(), "{k}");
        }
        assert_eq!(Kind::from_name("yes-no"), Some(Kind::YesNo));
    }
}
