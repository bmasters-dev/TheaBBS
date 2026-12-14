//! Permissions (docs/accounts.md §4, data-model.md §3.6): an expression per
//! permission at system, conference or library scope. The store keeps and
//! finds them; the server evaluates them against the caller.

use crate::templates::bump;
use crate::{Store, StoreError};
use sqlx::Row;

/// The eleven area permissions, file ones first (accounts.md §4.1).
pub const AREA_PERMISSIONS: [&str; 11] = [
    "view",
    "download",
    "view_new",
    "download_new",
    "upload",
    "replace",
    "read",
    "write",
    "add_topic",
    "delete_own",
    "delete_any",
];
/// Forum permissions stop at conference scope.
/// Area permissions that are closed until the sysop sets them (D-16, D-53).
pub const CLOSED_BY_DEFAULT: [&str; 4] = ["replace", "delete_any", "view_new", "download_new"];
/// The permissions a library may set.
pub const LIBRARY_PERMISSIONS: [&str; 6] = [
    "view",
    "download",
    "view_new",
    "download_new",
    "upload",
    "replace",
];
pub const FORUM_PERMISSIONS: [&str; 5] = ["read", "write", "add_topic", "delete_own", "delete_any"];
/// The sysop's powers (accounts.md §4.2): system scope only.
pub const ADMIN_POWERS: [&str; 7] = [
    "admin.users",
    "admin.files",
    "admin.forums",
    "admin.screens",
    "admin.settings",
    "admin.chat",
    "admin.monitor",
];

/// Where a permission is set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    System,
    Conference(i64),
    /// A library, with the conference it is in.
    Library {
        id: i64,
        conference: i64,
    },
}

impl Scope {
    fn word(self) -> &'static str {
        match self {
            Scope::System => "system",
            Scope::Conference(_) => "conference",
            Scope::Library { .. } => "library",
        }
    }

    fn id(self) -> Option<i64> {
        match self {
            Scope::System => None,
            Scope::Conference(id) | Scope::Library { id, .. } => Some(id),
        }
    }

    /// This scope and the wider ones, most specific first.
    fn chain(self) -> Vec<Scope> {
        match self {
            Scope::System => vec![Scope::System],
            Scope::Conference(c) => vec![Scope::Conference(c), Scope::System],
            Scope::Library { conference, .. } => {
                vec![self, Scope::Conference(conference), Scope::System]
            }
        }
    }
}

pub fn is_permission(p: &str) -> bool {
    AREA_PERMISSIONS.contains(&p) || ADMIN_POWERS.contains(&p)
}

/// The expression a permission has when no scope sets it (D-16, D-19,
/// D-53): areas open except `replace`, `delete_any` and the two for files
/// waiting for approval; powers for sysops.
pub fn default_expression(p: &str) -> &'static str {
    if ADMIN_POWERS.contains(&p) {
        "sysop"
    } else if CLOSED_BY_DEFAULT.contains(&p) {
        "false"
    } else {
        "true"
    }
}

/// The permissions that also give `p` (accounts.md §4.1, "Implies"):
/// `download` gives `view`, so a caller who may download may view.
pub fn implied_by(p: &str) -> &'static [&'static str] {
    match p {
        "view" => &["download", "view_new", "download_new"],
        "download" | "view_new" => &["download_new"],
        "upload" => &["replace"],
        "read" => &["write", "add_topic"],
        "write" => &["add_topic"],
        _ => &[],
    }
}

/// One stored permission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionRow {
    pub scope: String,
    pub scope_id: Option<i64>,
    pub permission: String,
    pub expression: String,
}

fn check(scope: Scope, p: &str) -> Result<(), StoreError> {
    let refuse = |why: String| Err(StoreError::Refused(why));
    if !is_permission(p) {
        return refuse(format!(
            "{p:?} is not a permission: the area ones are {}, and the powers {}",
            AREA_PERMISSIONS.join(", "),
            ADMIN_POWERS.join(", ")
        ));
    }
    if ADMIN_POWERS.contains(&p) && scope != Scope::System {
        return refuse(format!("{p} is set for the whole board only"));
    }
    if FORUM_PERMISSIONS.contains(&p) && matches!(scope, Scope::Library { .. }) {
        return refuse(format!("{p} is a forum permission: set it for a conference"));
    }
    Ok(())
}

impl Store {
    /// The expression that decides `p` in `scope`: the most specific scope
    /// that sets it, else the default.
    pub async fn permission(&self, scope: Scope, p: &str) -> Result<String, StoreError> {
        for s in scope.chain() {
            let found: Option<String> = sqlx::query_scalar(
                "SELECT expression FROM permissions
                 WHERE scope = ? AND ifnull(scope_id, 0) = ifnull(?, 0) AND permission = ?",
            )
            .bind(s.word())
            .bind(s.id())
            .bind(p)
            .fetch_optional(&self.pool)
            .await?;
            if let Some(e) = found {
                return Ok(e);
            }
        }
        Ok(default_expression(p).to_string())
    }

    /// The expression the most specific scope sets for `p`, or `None` when
    /// no scope sets it (the default then applies).
    pub async fn permission_set(&self, scope: Scope, p: &str) -> Result<Option<String>, StoreError> {
        for s in scope.chain() {
            let found: Option<String> = sqlx::query_scalar(
                "SELECT expression FROM permissions
                 WHERE scope = ? AND ifnull(scope_id, 0) = ifnull(?, 0) AND permission = ?",
            )
            .bind(s.word())
            .bind(s.id())
            .bind(p)
            .fetch_optional(&self.pool)
            .await?;
            if found.is_some() {
                return Ok(found);
            }
        }
        Ok(None)
    }

    /// The expression set for `p` in exactly `scope` (not a wider one), if
    /// any.
    pub async fn permission_here(&self, scope: Scope, p: &str) -> Result<Option<String>, StoreError> {
        Ok(sqlx::query_scalar(
            "SELECT expression FROM permissions
             WHERE scope = ? AND ifnull(scope_id, 0) = ifnull(?, 0) AND permission = ?",
        )
        .bind(scope.word())
        .bind(scope.id())
        .bind(p)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// Every admin power with the expression that decides it.
    pub async fn admin_powers(&self) -> Result<Vec<(String, String)>, StoreError> {
        let mut out = Vec::new();
        for p in ADMIN_POWERS {
            out.push((p.to_string(), self.permission(Scope::System, p).await?));
        }
        Ok(out)
    }

    /// Sets a permission. The expression must already be checked (the
    /// store does not know the expression language).
    pub async fn set_permission(&self, scope: Scope, p: &str, expression: &str) -> Result<(), StoreError> {
        check(scope, p)?;
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "DELETE FROM permissions
             WHERE scope = ? AND ifnull(scope_id, 0) = ifnull(?, 0) AND permission = ?",
        )
        .bind(scope.word())
        .bind(scope.id())
        .bind(p)
        .execute(&mut *tx)
        .await?;
        sqlx::query("INSERT INTO permissions (scope, scope_id, permission, expression) VALUES (?, ?, ?, ?)")
            .bind(scope.word())
            .bind(scope.id())
            .bind(p)
            .bind(expression.trim())
            .execute(&mut *tx)
            .await?;
        bump(&mut tx).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Removes a permission at one scope; a wider one or the default then
    /// decides. False if it was not set there.
    pub async fn clear_permission(&self, scope: Scope, p: &str) -> Result<bool, StoreError> {
        check(scope, p)?;
        let mut tx = self.pool.begin().await?;
        let gone = sqlx::query(
            "DELETE FROM permissions
             WHERE scope = ? AND ifnull(scope_id, 0) = ifnull(?, 0) AND permission = ?",
        )
        .bind(scope.word())
        .bind(scope.id())
        .bind(p)
        .execute(&mut *tx)
        .await?
        .rows_affected()
            > 0;
        bump(&mut tx).await?;
        tx.commit().await?;
        Ok(gone)
    }

    /// Every stored permission, system first.
    pub async fn permissions(&self) -> Result<Vec<PermissionRow>, StoreError> {
        let rows = sqlx::query(
            "SELECT scope, scope_id, permission, expression FROM permissions
             ORDER BY CASE scope WHEN 'system' THEN 0 WHEN 'conference' THEN 1 ELSE 2 END,
                      scope_id, permission",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|r| PermissionRow {
                scope: r.get("scope"),
                scope_id: r.get("scope_id"),
                permission: r.get("permission"),
                expression: r.get("expression"),
            })
            .collect())
    }
}
