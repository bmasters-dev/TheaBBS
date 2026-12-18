//! Flags, templates and allowances (docs/data-model.md §3.2 to §3.4,
//! docs/accounts.md §3).
//!
//! A user's flags are their own (`user_flags`), their template's
//! (`template_flags`) and those defined as granted to all. Every change
//! here bumps [`ACCOUNTS_VERSION`], so a running server, even one in
//! another process from `thea-admin`, shows the change to a member who
//! is online within a second.

use crate::{Store, StoreError};
use sqlx::{Row, Sqlite, Transaction};

/// Setting bumped by every change to flags, templates or allowances.
pub const ACCOUNTS_VERSION: &str = "accounts.version";

pub const RESOURCES: [&str; 6] = [
    "minutes",
    "download_bytes",
    "download_files",
    "stream_bytes",
    "music_bytes",
    "view_files",
];
pub const PERIODS: [&str; 5] = ["visit", "day", "week", "month", "ever"];

/// The period as stored: `call` is what a visit was called before D-83.
pub fn modern_period(period: &str) -> &str {
    if period == "call" { "visit" } else { period }
}
/// Download ratios (D-72), kept as allowances for the period `ever`: a
/// member may download `ratio_bytes` bytes (and `ratio_files` files) for
/// each one of their approved uploads, once past the free start of
/// `ratio_free_bytes` and `ratio_free_files`. Unset is no ratio.
pub const RATIOS: [&str; 4] = [
    "ratio_bytes",
    "ratio_files",
    "ratio_free_bytes",
    "ratio_free_files",
];

/// Expression keywords, which cannot be flags (docs/expressions.md §2).
const KEYWORDS: [&str; 7] = ["and", "or", "not", "in", "true", "false", "blank"];

/// The flag that holds every admin power by default (D-19; `admin`
/// before D-83, still read as this one). Screens may
/// never hand it out: it cannot be everyone's or screen-settable, and a
/// template giving it cannot be applied by screens (D-41).
pub const ADMIN_FLAG: &str = "admin";

fn refuse_admin_flag<T>(why: &str) -> Result<T, StoreError> {
    Err(StoreError::Refused(format!(
        "the {ADMIN_FLAG} flag gives every admin power, so {why}"
    )))
}

/// Checks a flag name and gives it in lower case: ASCII letters, digits and
/// `_`, starting with a letter, up to 32 characters, not a keyword.
pub fn check_flag(name: &str) -> Result<String, StoreError> {
    let mut lower = name.trim().to_ascii_lowercase();
    if lower == "sysop" {
        // The admin flag's name before D-83.
        lower = ADMIN_FLAG.to_string();
    }
    let refuse = |why: &str| Err(StoreError::Refused(format!("{name:?} is not a flag name: {why}")));
    if lower.is_empty() || lower.len() > 32 {
        return refuse("use 1 to 32 characters");
    }
    if !lower.starts_with(|c: char| c.is_ascii_lowercase()) {
        return refuse("start with a letter");
    }
    if !lower
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    {
        return refuse("use letters, digits and _");
    }
    if KEYWORDS.contains(&lower.as_str()) {
        return refuse("that word is part of the condition language");
    }
    Ok(lower)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlagDefinition {
    pub name: String,
    pub description: String,
    pub granted_to_all: bool,
    pub screen_settable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Allowance {
    pub resource: String,
    pub period: String,
    /// `None` is unlimited.
    pub amount: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub start_balance: i64,
    pub screen_applicable: bool,
    pub flags: Vec<String>,
    pub allowances: Vec<Allowance>,
}

/// How a template is applied (docs/data-model.md §3.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Apply {
    /// The user gets exactly the template: their own flags and allowance
    /// overrides are removed.
    Absolute,
    /// The user keeps their template; allowances where the new one is
    /// better are written as overrides, and its flags are added.
    Minimum,
}

/// Whether allowance `a` gives more than `b` (`None` is unlimited).
fn better(a: Option<i64>, b: Option<i64>) -> bool {
    match (a, b) {
        (None, Some(_)) => true,
        (Some(x), Some(y)) => x > y,
        _ => false,
    }
}

pub(crate) async fn bump(tx: &mut Transaction<'_, Sqlite>) -> Result<(), StoreError> {
    sqlx::query(
        "INSERT INTO settings (key, value) VALUES (?, '1')
         ON CONFLICT (key) DO UPDATE SET value = CAST(CAST(value AS INTEGER) + 1 AS TEXT)",
    )
    .bind(ACCOUNTS_VERSION)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// The board's working admins: active accounts, not waiting for approval,
/// holding `admin` themselves or through their template.
pub(crate) async fn admins(tx: &mut Transaction<'_, Sqlite>) -> Result<Vec<i64>, StoreError> {
    Ok(sqlx::query_scalar(
        "SELECT u.id FROM users u WHERE u.status = 'active' AND u.awaiting_approval = 0 AND (
             EXISTS (SELECT 1 FROM user_flags f WHERE f.user_id = u.id AND f.flag = 'admin')
             OR EXISTS (SELECT 1 FROM template_flags tf WHERE tf.template_id = u.template_id AND tf.flag = 'admin'))
         ORDER BY u.id",
    )
    .fetch_all(&mut **tx)
    .await?)
}

/// Refuses a change that leaves a board that had an admin with none (the
/// guide test's A6): `before` is [`admins`] at the start of the change.
pub(crate) async fn keep_a_admin(tx: &mut Transaction<'_, Sqlite>, before: &[i64]) -> Result<(), StoreError> {
    if !before.is_empty() && admins(tx).await?.is_empty() {
        return Err(StoreError::Refused(
            "that would leave the board with no admin: make someone else an admin first".into(),
        ));
    }
    Ok(())
}

fn check_allowance(resource: &str, period: &str) -> Result<(), StoreError> {
    if RATIOS.contains(&resource) {
        if period != "ever" {
            return Err(StoreError::Refused(format!(
                "{resource} is a ratio: set it for the period \"ever\""
            )));
        }
        return Ok(());
    }
    if !RESOURCES.contains(&resource) || !PERIODS.contains(&period) {
        return Err(StoreError::Refused(
            format!(
                "allowances are for {} per {}",
                RESOURCES.join(", "),
                PERIODS.join(", ")
            ) + &format!(", and {} for ever", RATIOS.join(", ")),
        ));
    }
    Ok(())
}

impl Store {
    /// Goes up whenever flags, templates or allowances change.
    pub async fn accounts_version(&self) -> Result<i64, StoreError> {
        Ok(self
            .setting(ACCOUNTS_VERSION)
            .await?
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0))
    }

    /// Puts the accounts version up by hand, for a board setting that
    /// changes what screens show (`locked gray` / `hide`), so open screens
    /// are drawn again (#73).
    pub async fn bump_accounts_version(&self) -> Result<(), StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        bump(&mut tx).await?;
        tx.commit().await?;
        Ok(())
    }

    /// A user's effective flags: their own, their template's, and those
    /// granted to all. Lower case, sorted.
    pub async fn flags_of(&self, user_id: i64) -> Result<Vec<String>, StoreError> {
        Ok(sqlx::query_scalar(
            "SELECT flag FROM user_flags WHERE user_id = ?1
             UNION SELECT tf.flag FROM template_flags tf JOIN users u ON u.template_id = tf.template_id WHERE u.id = ?1
             UNION SELECT name FROM flag_definitions WHERE granted_to_all = 1
             ORDER BY 1",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?)
    }

    /// The flags the user holds themselves, not through their template.
    pub async fn own_flags(&self, user_id: i64) -> Result<Vec<String>, StoreError> {
        Ok(
            sqlx::query_scalar("SELECT flag FROM user_flags WHERE user_id = ? ORDER BY flag")
                .bind(user_id)
                .fetch_all(&self.pool)
                .await?,
        )
    }

    /// Gives a user a flag; false if they already had it themselves.
    pub async fn add_flag(&self, user_id: i64, flag: &str) -> Result<bool, StoreError> {
        let flag = check_flag(flag)?;
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let n = sqlx::query("INSERT OR IGNORE INTO user_flags (user_id, flag) VALUES (?, ?)")
            .bind(user_id)
            .bind(&flag)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        if n > 0 {
            bump(&mut tx).await?;
        }
        tx.commit().await?;
        Ok(n > 0)
    }

    /// Takes a user's own flag away; false if they did not hold it
    /// themselves. A flag from their template stays (data-model.md §3.4).
    pub async fn remove_flag(&self, user_id: i64, flag: &str) -> Result<bool, StoreError> {
        let flag = check_flag(flag)?;
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let before = admins(&mut tx).await?;
        let n = sqlx::query("DELETE FROM user_flags WHERE user_id = ? AND flag = ?")
            .bind(user_id)
            .bind(&flag)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        if n > 0 {
            keep_a_admin(&mut tx, &before).await?;
            bump(&mut tx).await?;
        }
        tx.commit().await?;
        Ok(n > 0)
    }

    /// Adds or changes a flag's definition.
    pub async fn define_flag(&self, d: &FlagDefinition) -> Result<(), StoreError> {
        let name = check_flag(&d.name)?;
        if name == ADMIN_FLAG && d.granted_to_all {
            return refuse_admin_flag("it cannot be given to everyone");
        }
        if name == ADMIN_FLAG && d.screen_settable {
            return refuse_admin_flag("screens may not set it");
        }
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        sqlx::query(
            "INSERT INTO flag_definitions (name, description, granted_to_all, screen_settable) VALUES (?, ?, ?, ?)
             ON CONFLICT (name) DO UPDATE SET description = excluded.description,
                 granted_to_all = excluded.granted_to_all, screen_settable = excluded.screen_settable",
        )
        .bind(&name)
        .bind(&d.description)
        .bind(d.granted_to_all)
        .bind(d.screen_settable)
        .execute(&mut *tx)
        .await?;
        bump(&mut tx).await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn flag_definitions(&self) -> Result<Vec<FlagDefinition>, StoreError> {
        let rows = sqlx::query(
            "SELECT name, description, granted_to_all, screen_settable FROM flag_definitions ORDER BY name",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|r| FlagDefinition {
                name: r.get("name"),
                description: r.get("description"),
                granted_to_all: r.get::<i64, _>("granted_to_all") != 0,
                screen_settable: r.get::<i64, _>("screen_settable") != 0,
            })
            .collect())
    }

    pub async fn flag_definition(&self, name: &str) -> Result<Option<FlagDefinition>, StoreError> {
        let name = name.trim().to_ascii_lowercase();
        Ok(self
            .flag_definitions()
            .await?
            .into_iter()
            .find(|d| d.name == name))
    }

    /// Removes a flag from the board (#62): its definition, and the flag
    /// itself from every member and template. Gives how many members and
    /// templates had it. The admin flag stays.
    pub async fn remove_flag_everywhere(&self, name: &str) -> Result<(u64, u64), StoreError> {
        let name = check_flag(name)?;
        if name == ADMIN_FLAG {
            return refuse_admin_flag("it cannot be removed");
        }
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let defined = sqlx::query("DELETE FROM flag_definitions WHERE name = ?")
            .bind(&name)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        let members = sqlx::query("DELETE FROM user_flags WHERE flag = ?")
            .bind(&name)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        let templates = sqlx::query("DELETE FROM template_flags WHERE flag = ?")
            .bind(&name)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        if defined + members + templates == 0 {
            return Err(StoreError::Refused(format!(
                "no member, template or definition has the flag {name}"
            )));
        }
        bump(&mut tx).await?;
        tx.commit().await?;
        Ok((members, templates))
    }

    /// How many members and templates hold a flag themselves.
    pub async fn flag_holders(&self, name: &str) -> Result<(i64, i64), StoreError> {
        let name = check_flag(name)?;
        Ok(sqlx::query_as(
            "SELECT (SELECT count(*) FROM user_flags WHERE flag = ?1),
                    (SELECT count(*) FROM template_flags WHERE flag = ?1)",
        )
        .bind(&name)
        .fetch_one(&self.pool)
        .await?)
    }

    /// How many members are on a template.
    pub async fn template_members(&self, id: i64) -> Result<i64, StoreError> {
        Ok(
            sqlx::query_scalar("SELECT count(*) FROM users WHERE template_id = ?")
                .bind(id)
                .fetch_one(&self.pool)
                .await?,
        )
    }

    /// Removes a template (#62). Its members keep their own flags and
    /// allowances but lose the template's; refused if that would leave the
    /// board without an admin.
    pub async fn remove_template(&self, id: i64) -> Result<(), StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let before = admins(&mut tx).await?;
        sqlx::query("UPDATE users SET template_id = NULL WHERE template_id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        let done = sqlx::query("DELETE FROM templates WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::Refused("there is no such template".into()));
        }
        keep_a_admin(&mut tx, &before).await?;
        bump(&mut tx).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Makes a template with no flags and unlimited allowances.
    pub async fn create_template(&self, name: &str, description: &str) -> Result<Template, StoreError> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 40 {
            return Err(StoreError::Refused(
                "a template name has 1 to 40 characters".into(),
            ));
        }
        if self.template(name).await?.is_some() {
            return Err(StoreError::Refused(format!(
                "there is already a template called {name:?}"
            )));
        }
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        sqlx::query("INSERT INTO templates (name, description) VALUES (?, ?)")
            .bind(name)
            .bind(description)
            .execute(&mut *tx)
            .await?;
        bump(&mut tx).await?;
        tx.commit().await?;
        self.template(name)
            .await?
            .ok_or_else(|| StoreError::Refused("template vanished".into()))
    }

    /// A template by name (case ignored).
    pub async fn template(&self, name: &str) -> Result<Option<Template>, StoreError> {
        let id: Option<i64> = sqlx::query_scalar("SELECT id FROM templates WHERE lower(name) = lower(?)")
            .bind(name.trim())
            .fetch_optional(&self.pool)
            .await?;
        match id {
            Some(id) => self.template_by_id(id).await,
            None => Ok(None),
        }
    }

    pub async fn template_by_id(&self, id: i64) -> Result<Option<Template>, StoreError> {
        let Some(r) = sqlx::query(
            "SELECT id, name, description, start_balance, screen_applicable FROM templates WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        else {
            return Ok(None);
        };
        let flags = sqlx::query_scalar("SELECT flag FROM template_flags WHERE template_id = ? ORDER BY flag")
            .bind(id)
            .fetch_all(&self.pool)
            .await?;
        let allowances = sqlx::query(
            "SELECT resource, period, amount FROM template_allowances WHERE template_id = ? ORDER BY resource, period",
        )
        .bind(id)
        .fetch_all(&self.pool)
        .await?
        .iter()
        .map(|a| Allowance {
            resource: a.get("resource"),
            period: a.get("period"),
            amount: a.get("amount"),
        })
        .collect();
        Ok(Some(Template {
            id: r.get("id"),
            name: r.get("name"),
            description: r.get("description"),
            start_balance: r.get("start_balance"),
            screen_applicable: r.get::<i64, _>("screen_applicable") != 0,
            flags,
            allowances,
        }))
    }

    pub async fn templates(&self) -> Result<Vec<Template>, StoreError> {
        let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM templates ORDER BY lower(name)")
            .fetch_all(&self.pool)
            .await?;
        let mut out = Vec::new();
        for id in ids {
            out.extend(self.template_by_id(id).await?);
        }
        Ok(out)
    }

    /// Replaces a template's flags.
    pub async fn set_template_flags(&self, id: i64, flags: &[&str]) -> Result<(), StoreError> {
        let flags = flags
            .iter()
            .map(|f| check_flag(f))
            .collect::<Result<Vec<_>, _>>()?;
        if flags.iter().any(|f| f == ADMIN_FLAG)
            && self
                .template_by_id(id)
                .await?
                .is_some_and(|t| t.screen_applicable)
        {
            return refuse_admin_flag("a template screens may apply cannot give it");
        }
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let before = admins(&mut tx).await?;
        sqlx::query("DELETE FROM template_flags WHERE template_id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        for f in flags {
            sqlx::query("INSERT OR IGNORE INTO template_flags (template_id, flag) VALUES (?, ?)")
                .bind(id)
                .bind(f)
                .execute(&mut *tx)
                .await?;
        }
        keep_a_admin(&mut tx, &before).await?;
        bump(&mut tx).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Sets one of a template's allowances (`None` is unlimited).
    pub async fn set_template_allowance(
        &self,
        id: i64,
        resource: &str,
        period: &str,
        amount: Option<i64>,
    ) -> Result<(), StoreError> {
        let period = modern_period(period);
        check_allowance(resource, period)?;
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        sqlx::query(
            "INSERT INTO template_allowances (template_id, resource, period, amount) VALUES (?, ?, ?, ?)
             ON CONFLICT (template_id, resource, period) DO UPDATE SET amount = excluded.amount",
        )
        .bind(id)
        .bind(resource)
        .bind(period)
        .bind(amount)
        .execute(&mut *tx)
        .await?;
        bump(&mut tx).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Whether screens may apply the template with `ApplyTemplate`.
    pub async fn set_template_screen_applicable(&self, id: i64, on: bool) -> Result<(), StoreError> {
        if on
            && self
                .template_by_id(id)
                .await?
                .is_some_and(|t| t.flags.iter().any(|f| f == ADMIN_FLAG))
        {
            return refuse_admin_flag("screens may not apply a template that gives it");
        }
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        sqlx::query("UPDATE templates SET screen_applicable = ? WHERE id = ?")
            .bind(on)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        bump(&mut tx).await?;
        tx.commit().await?;
        Ok(())
    }

    /// A user's effective allowances: their override, else their
    /// template's, else unlimited. Every resource and period is listed.
    pub async fn allowances(&self, user_id: i64) -> Result<Vec<Allowance>, StoreError> {
        let rows = sqlx::query(
            "SELECT 'u' AS src, resource, period, amount FROM user_allowances WHERE user_id = ?1
             UNION ALL
             SELECT 't', ta.resource, ta.period, ta.amount FROM template_allowances ta
                 JOIN users u ON u.template_id = ta.template_id WHERE u.id = ?1",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::new();
        let ratios = RATIOS.iter().map(|r| (*r, &["ever"][..]));
        for (r, periods) in RESOURCES.iter().map(|r| (*r, &PERIODS[..])).chain(ratios) {
            for &p in periods {
                let pick = |src: &str| {
                    rows.iter()
                        .find(|x| {
                            x.get::<String, _>("src") == src
                                && x.get::<String, _>("resource") == r
                                && x.get::<String, _>("period") == p
                        })
                        .map(|x| x.get::<Option<i64>, _>("amount"))
                };
                out.push(Allowance {
                    resource: r.into(),
                    period: p.into(),
                    amount: pick("u").or_else(|| pick("t")).flatten(),
                });
            }
        }
        Ok(out)
    }

    /// Applies a template to a user (docs/data-model.md §3.4).
    pub async fn apply_template(&self, user_id: i64, template_id: i64, how: Apply) -> Result<(), StoreError> {
        let t = self
            .template_by_id(template_id)
            .await?
            .ok_or_else(|| StoreError::Refused("no such template".into()))?;
        let before = self.allowances(user_id).await?;
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let admins_before = admins(&mut tx).await?;
        match how {
            Apply::Absolute => {
                sqlx::query("UPDATE users SET template_id = ? WHERE id = ?")
                    .bind(template_id)
                    .bind(user_id)
                    .execute(&mut *tx)
                    .await?;
                for q in [
                    "DELETE FROM user_flags WHERE user_id = ?",
                    "DELETE FROM user_allowances WHERE user_id = ?",
                ] {
                    sqlx::query(q).bind(user_id).execute(&mut *tx).await?;
                }
            }
            Apply::Minimum => {
                // Every allowance the user has, against the template's: a
                // template with no row for one gives it without limit, which
                // is better than any limit (`new user` has no rows at all).
                for b in &before {
                    let theirs = t
                        .allowances
                        .iter()
                        .find(|a| a.resource == b.resource && a.period == b.period)
                        .and_then(|a| a.amount);
                    if better(theirs, b.amount) {
                        sqlx::query(
                            "INSERT INTO user_allowances (user_id, resource, period, amount) VALUES (?, ?, ?, ?)
                             ON CONFLICT (user_id, resource, period) DO UPDATE SET amount = excluded.amount",
                        )
                        .bind(user_id)
                        .bind(&b.resource)
                        .bind(&b.period)
                        .bind(theirs)
                        .execute(&mut *tx)
                        .await?;
                    }
                }
                for f in &t.flags {
                    sqlx::query("INSERT OR IGNORE INTO user_flags (user_id, flag) VALUES (?, ?)")
                        .bind(user_id)
                        .bind(f)
                        .execute(&mut *tx)
                        .await?;
                }
            }
        }
        keep_a_admin(&mut tx, &admins_before).await?;
        bump(&mut tx).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Sets a custom profile field (`user.field.<key>`); empty removes it.
    pub async fn set_user_field(&self, user_id: i64, key: &str, value: &str) -> Result<(), StoreError> {
        let key = key.trim().to_ascii_lowercase();
        if key.is_empty() || key.len() > 32 || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return Err(StoreError::Refused(format!("{key:?} is not a field name")));
        }
        let q = if value.is_empty() {
            sqlx::query("DELETE FROM user_fields WHERE user_id = ? AND key = ?")
                .bind(user_id)
                .bind(&key)
        } else {
            sqlx::query(
                "INSERT INTO user_fields (user_id, key, value) VALUES (?, ?, ?)
                 ON CONFLICT (user_id, key) DO UPDATE SET value = excluded.value",
            )
            .bind(user_id)
            .bind(&key)
            .bind(value)
        };
        q.execute(&self.pool).await?;
        Ok(())
    }

    pub async fn user_fields(&self, user_id: i64) -> Result<Vec<(String, String)>, StoreError> {
        let rows = sqlx::query("SELECT key, value FROM user_fields WHERE user_id = ? ORDER BY key")
            .bind(user_id)
            .fetch_all(&self.pool)
            .await?;
        Ok(rows.iter().map(|r| (r.get("key"), r.get("value"))).collect())
    }
}
