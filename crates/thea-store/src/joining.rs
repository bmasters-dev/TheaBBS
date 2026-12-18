//! Approval of new accounts and invitation codes (docs/accounts.md §1).

use crate::{Store, StoreError, now, random};
use sqlx::Row;

/// Letters and digits that cannot be mistaken for each other (no 0/O, 1/I/L).
const ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";

/// An invitation, without its code (only the hash is kept).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invite {
    pub id: i64,
    pub created_by: Option<String>,
    pub created_at: i64,
    pub expires_at: Option<i64>,
    pub uses_left: i64,
}

/// An account waiting for approval, as the admin judges it (the guide
/// test's C6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiter {
    pub username: String,
    pub real_name: Option<String>,
    /// When the account was made, Unix seconds.
    pub joined: i64,
    /// Where they last called from (where they joined, at first).
    pub address: String,
}

/// `abcd efgh-jkmn` → `ABCDEFGHJKMN`: case, spaces and dashes do not count.
fn normalize(code: &str) -> String {
    code.chars()
        .filter(|c| !matches!(c, ' ' | '-'))
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

fn hash(code: &str) -> Vec<u8> {
    blake3::hash(normalize(code).as_bytes()).as_bytes().to_vec()
}

impl Store {
    /// Marks an account as waiting for (or no longer waiting for) approval.
    pub async fn set_awaiting_approval(&self, user_id: i64, waiting: bool) -> Result<(), StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let before = crate::templates::admins(&mut tx).await?;
        sqlx::query("UPDATE users SET awaiting_approval = ? WHERE id = ?")
            .bind(waiting)
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        crate::templates::keep_a_admin(&mut tx, &before).await?;
        crate::templates::bump(&mut tx).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Handles of the accounts waiting for approval, oldest first.
    pub async fn awaiting_approval(&self) -> Result<Vec<String>, StoreError> {
        Ok(sqlx::query_scalar(
            "SELECT username FROM users WHERE awaiting_approval = 1 AND status = 'active' ORDER BY created_at, id",
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// The accounts waiting for approval, oldest first, with what the
    /// admin needs to judge them.
    pub async fn waiters(&self) -> Result<Vec<Waiter>, StoreError> {
        let rows = sqlx::query(
            "SELECT username, real_name, created_at, \
             COALESCE((SELECT address FROM sign_in_attempts a WHERE a.user_id = u.id AND a.ok = 1 \
                       ORDER BY a.at DESC LIMIT 1), '') AS address \
             FROM users u WHERE awaiting_approval = 1 AND status = 'active' ORDER BY created_at, id",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|r| Waiter {
                username: r.get("username"),
                real_name: r.get("real_name"),
                joined: r.get("created_at"),
                address: r.get("address"),
            })
            .collect())
    }

    pub async fn set_real_name(&self, user_id: i64, name: Option<&str>) -> Result<(), StoreError> {
        // Direction marks and invisible characters are taken out (S4).
        let name = name.map(crate::text::plain);
        let name = name.as_deref().map(str::trim).filter(|n| !n.is_empty());
        if name.is_some_and(|n| n.chars().count() > 60 || n.chars().any(char::is_control)) {
            return Err(StoreError::Refused("a real name has up to 60 characters".into()));
        }
        sqlx::query("UPDATE users SET real_name = ? WHERE id = ?")
            .bind(name)
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Makes an invitation code good for `uses` joins (at least 1), for
    /// `days` days (`None`: until used up). The code is shown once.
    pub async fn create_invite(
        &self,
        uses: i64,
        days: Option<i64>,
        by: Option<i64>,
    ) -> Result<String, StoreError> {
        if uses < 1 {
            return Err(StoreError::Refused(
                "an invitation is good for at least one join".into(),
            ));
        }
        if days.is_some_and(|d| !(1..=3650).contains(&d)) {
            return Err(StoreError::Refused(
                "an invitation lasts 1 to 3650 days (or 0 for no end date)".into(),
            ));
        }
        // 16 random bits per letter keeps the modulo bias negligible.
        let bytes = random::<24>()?;
        let raw: String = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| char::from(ALPHABET[usize::from(u16::from_le_bytes(*b)) % ALPHABET.len()]))
            .collect();
        let code = format!("{}-{}-{}", &raw[..4], &raw[4..8], &raw[8..]);
        let created = now();
        sqlx::query("INSERT INTO invites (hash, created_by, created_at, expires_at, uses_left) VALUES (?, ?, ?, ?, ?)")
            .bind(hash(&code))
            .bind(by)
            .bind(created)
            .bind(days.map(|d| created + d * 86_400))
            .bind(uses)
            .execute(&self.pool)
            .await?;
        Ok(code)
    }

    /// Uses up one join of an invitation; false if the code is unknown,
    /// used up or out of date.
    pub async fn use_invite(&self, code: &str) -> Result<bool, StoreError> {
        let n = sqlx::query(
            "UPDATE invites SET uses_left = uses_left - 1
             WHERE hash = ? AND uses_left > 0 AND (expires_at IS NULL OR expires_at > ?)",
        )
        .bind(hash(code))
        .bind(now())
        .execute(&self.pool)
        .await?
        .rows_affected();
        Ok(n == 1)
    }

    /// Invitations that can still be used.
    pub async fn invites(&self) -> Result<Vec<Invite>, StoreError> {
        let rows = sqlx::query(
            "SELECT i.id, u.username, i.created_at, i.expires_at, i.uses_left
             FROM invites i LEFT JOIN users u ON u.id = i.created_by
             WHERE i.uses_left > 0 AND (i.expires_at IS NULL OR i.expires_at > ?)
             ORDER BY i.id",
        )
        .bind(now())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|r| Invite {
                id: r.get("id"),
                created_by: r.get("username"),
                created_at: r.get("created_at"),
                expires_at: r.get("expires_at"),
                uses_left: r.get("uses_left"),
            })
            .collect())
    }

    /// Withdraws an invitation; false if there was none with that number
    /// still usable. The row stays (used up) for the clean-up job, so its
    /// number is not given to the next one.
    pub async fn revoke_invite(&self, id: i64) -> Result<bool, StoreError> {
        Ok(
            sqlx::query("UPDATE invites SET uses_left = 0 WHERE id = ? AND uses_left > 0")
                .bind(id)
                .execute(&self.pool)
                .await?
                .rows_affected()
                == 1,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_ignore_case_spaces_and_dashes() {
        assert_eq!(normalize("abcd efgh-jkmn"), "ABCDEFGHJKMN");
        assert_eq!(hash("ABCD-EFGH-JKMN"), hash("abcd efgh jkmn"));
    }
}
