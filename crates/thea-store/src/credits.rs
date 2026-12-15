//! Credits (accounts.md §6, M6 step 6.3): whole points with no real money
//! (D-14). A balance only ever changes by a row in `credit_ledger`, and a
//! spend never takes a balance below 0, even with two calls at once.

use crate::{Store, StoreError, now};
use sqlx::Row;

/// Where a ledger row came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// A template's starting balance.
    Start,
    /// Given (or taken) by the admin.
    Grant,
    /// A `Purchase` on a screen.
    Purchase,
    /// A file's price.
    File,
    /// An uploader's share of what others paid for their file (D-73).
    Share,
    /// An add-on (game prizes, M7).
    Addon,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Source::Start => "start",
            Source::Grant => "grant",
            Source::Purchase => "purchase",
            Source::File => "file",
            Source::Share => "share",
            Source::Addon => "addon",
        }
    }
}

/// One row of a member's ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerRow {
    pub at: i64,
    pub amount: i64,
    pub kind: String,
    pub reason: String,
    pub related: Option<i64>,
}

impl LedgerRow {
    /// What the row was, for people: "given" and "taken" for the
    /// admin's grants, otherwise the source's name.
    pub fn kind_words(&self) -> &str {
        match (self.kind.as_str(), self.amount < 0) {
            ("grant", false) => "given",
            ("grant", true) => "taken",
            (k, _) => k,
        }
    }
}

/// A file paid for: what it cost and who earned a share.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Paid {
    /// Charged now: the price, and the uploader's share if one was paid.
    Now { price: i64, share: Option<(i64, i64)> },
    /// Paid for on an earlier call: never charged twice.
    Before,
    /// Not enough credits: the balance, unchanged.
    Short { balance: i64 },
}

impl Store {
    /// A member's balance: the sum of their ledger.
    pub async fn balance(&self, user_id: i64) -> Result<i64, StoreError> {
        let n: Option<i64> = sqlx::query_scalar("SELECT SUM(amount) FROM credit_ledger WHERE user_id = ?")
            .bind(user_id)
            .fetch_one(&self.pool)
            .await?;
        Ok(n.unwrap_or(0))
    }

    /// Adds `amount` (below 0 takes away, never past 0); the new balance.
    pub async fn add_credits(
        &self,
        user_id: i64,
        amount: i64,
        source: Source,
        reason: &str,
    ) -> Result<i64, StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let balance: i64 =
            sqlx::query_scalar("SELECT COALESCE(SUM(amount), 0) FROM credit_ledger WHERE user_id = ?")
                .bind(user_id)
                .fetch_one(&mut *tx)
                .await?;
        let amount = amount.max(-balance);
        if amount != 0 {
            insert(&mut tx, user_id, amount, source, reason, None).await?;
        }
        tx.commit().await?;
        Ok(balance + amount)
    }

    /// Spends `price` if the balance covers it; the new balance, or
    /// `None` (and nothing written) if it does not.
    pub async fn spend(
        &self,
        user_id: i64,
        price: i64,
        source: Source,
        reason: &str,
    ) -> Result<Option<i64>, StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let balance: i64 =
            sqlx::query_scalar("SELECT COALESCE(SUM(amount), 0) FROM credit_ledger WHERE user_id = ?")
                .bind(user_id)
                .fetch_one(&mut *tx)
                .await?;
        if balance < price {
            return Ok(None);
        }
        if price > 0 {
            insert(&mut tx, user_id, -price, source, reason, None).await?;
        }
        tx.commit().await?;
        Ok(Some(balance - price))
    }

    /// Whether a member already paid for a file.
    pub async fn paid_for(&self, user_id: i64, file_id: i64) -> Result<bool, StoreError> {
        let n: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM credit_ledger WHERE kind = 'file' AND related = ? AND user_id = ?",
        )
        .bind(file_id)
        .bind(user_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(n > 0)
    }

    /// Charges a member a file's price once ever (Q7), and gives its
    /// uploader `share_percent` of it (D-73), all or nothing.
    pub async fn pay_for_file(
        &self,
        user_id: i64,
        file_id: i64,
        price: i64,
        share_percent: u32,
        reason: &str,
    ) -> Result<Paid, StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let before: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM credit_ledger WHERE kind = 'file' AND related = ? AND user_id = ?",
        )
        .bind(file_id)
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;
        if before > 0 {
            return Ok(Paid::Before);
        }
        let balance: i64 =
            sqlx::query_scalar("SELECT COALESCE(SUM(amount), 0) FROM credit_ledger WHERE user_id = ?")
                .bind(user_id)
                .fetch_one(&mut *tx)
                .await?;
        if balance < price {
            return Ok(Paid::Short { balance });
        }
        insert(&mut tx, user_id, -price, Source::File, reason, Some(file_id)).await?;
        let uploader: Option<i64> = sqlx::query_scalar("SELECT uploaded_by FROM files WHERE id = ?")
            .bind(file_id)
            .fetch_optional(&mut *tx)
            .await?
            .flatten();
        let cut = price.saturating_mul(i64::from(share_percent.min(100))) / 100;
        let share = match uploader {
            Some(u) if u != user_id && cut > 0 => {
                insert(&mut tx, u, cut, Source::Share, reason, Some(file_id)).await?;
                Some((u, cut))
            }
            _ => None,
        };
        tx.commit().await?;
        Ok(Paid::Now { price, share })
    }

    /// A member's ledger, newest first, at most `limit` rows (0: all).
    pub async fn ledger(&self, user_id: i64, limit: i64) -> Result<Vec<LedgerRow>, StoreError> {
        let limit = if limit <= 0 { -1 } else { limit };
        let rows = sqlx::query(
            "SELECT at, amount, kind, reason, related FROM credit_ledger WHERE user_id = ?
             ORDER BY at DESC, id DESC LIMIT ?",
        )
        .bind(user_id)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|r| LedgerRow {
                at: r.get("at"),
                amount: r.get("amount"),
                kind: r.get("kind"),
                reason: r.get("reason"),
                related: r.get("related"),
            })
            .collect())
    }

    /// Sets a template's starting balance, given to accounts made on it.
    pub async fn set_template_start_balance(&self, template_id: i64, credits: i64) -> Result<(), StoreError> {
        if credits < 0 {
            return Err(StoreError::Refused("a starting balance cannot be below 0".into()));
        }
        let done = sqlx::query("UPDATE templates SET start_balance = ? WHERE id = ?")
            .bind(credits)
            .bind(template_id)
            .execute(&self.pool)
            .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::Refused("there is no such template".into()));
        }
        Ok(())
    }

    /// Gives a new account its template's starting balance (once: an
    /// account that has a `start` row gets nothing more).
    pub async fn give_start_balance(&self, user_id: i64) -> Result<i64, StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let (given, start): (i64, Option<i64>) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM credit_ledger WHERE user_id = ?1 AND kind = 'start'),
                    (SELECT t.start_balance FROM users u JOIN templates t ON t.id = u.template_id WHERE u.id = ?1)",
        )
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;
        let start = start.unwrap_or(0);
        if given > 0 || start <= 0 {
            return Ok(0);
        }
        insert(&mut tx, user_id, start, Source::Start, "starting balance", None).await?;
        tx.commit().await?;
        Ok(start)
    }
}

async fn insert(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    user_id: i64,
    amount: i64,
    source: Source,
    reason: &str,
    related: Option<i64>,
) -> Result<(), StoreError> {
    sqlx::query(
        "INSERT INTO credit_ledger (user_id, at, amount, kind, reason, related) VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(user_id)
    .bind(now())
    .bind(amount)
    .bind(source.name())
    .bind(reason)
    .bind(related)
    .execute(&mut **tx)
    .await?;
    Ok(())
}
