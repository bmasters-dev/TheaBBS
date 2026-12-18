//! Members' bookmarks, in categories they make (D-118, data-model.md
//! §3.12). `None` for the member means the starter set the admin keeps,
//! which each new account begins with a copy of.

use crate::{Store, StoreError, now};
use sqlx::{Row, Sqlite, Transaction};

/// The most bookmarks one member keeps.
pub const MAX_MARKS: usize = 500;
/// The most categories one member keeps.
pub const MAX_CATEGORIES: usize = 50;
/// The longest bookmark name, in characters.
pub const MAX_LABEL: usize = 100;
/// The longest category name, in characters.
pub const MAX_CATEGORY: usize = 60;

/// A category, in the member's order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Category {
    pub id: i64,
    pub name: String,
}

/// A bookmark. `category` is `None` in Unsorted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    pub id: i64,
    pub category: Option<i64>,
    pub kind: String,
    pub target: String,
    pub label: String,
}

/// A member's (or the starter set's) categories and bookmarks, each in order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Marks {
    pub categories: Vec<Category>,
    pub marks: Vec<Mark>,
}

fn refused(s: &str) -> StoreError {
    StoreError::Refused(s.into())
}

/// A name cleaned up: trimmed, one line, not empty, not too long.
fn name(text: &str, max: usize, what: &str) -> Result<String, StoreError> {
    let one: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let one = one.trim();
    if one.is_empty() {
        return Err(StoreError::Refused(format!("The {what} needs a name.")));
    }
    if one.chars().count() > max {
        return Err(StoreError::Refused(format!(
            "That {what} name is too long: at most {max} characters."
        )));
    }
    Ok(one.to_string())
}

impl Store {
    /// The member's bookmarks, or the starter set's with `None`.
    pub async fn bookmarks(&self, user: Option<i64>) -> Result<Marks, StoreError> {
        let mut tx = self.pool.begin().await?;
        let marks = read(&mut tx, user).await?;
        tx.commit().await?;
        Ok(marks)
    }

    /// Adds a bookmark at the end of `category` (Unsorted with `None`).
    /// The same place twice is refused.
    pub async fn add_bookmark(
        &self,
        user: Option<i64>,
        category: Option<i64>,
        kind: &str,
        target: &str,
        label: &str,
    ) -> Result<i64, StoreError> {
        let label = name(label, MAX_LABEL, "bookmark")?;
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let have = read(&mut tx, user).await?;
        if have.marks.len() >= MAX_MARKS {
            return Err(StoreError::Refused(format!(
                "You have {MAX_MARKS} bookmarks, the most there can be. Remove one first."
            )));
        }
        if have.marks.iter().any(|m| m.kind == kind && m.target == target) {
            return Err(refused("That is in your bookmarks already."));
        }
        if let Some(c) = category
            && !have.categories.iter().any(|x| x.id == c)
        {
            return Err(refused("That category is not there any more."));
        }
        let order = have.marks.iter().filter(|m| m.category == category).count() as i64;
        let id = sqlx::query(
            "INSERT INTO bookmarks (user_id, category_id, kind, target, label, sort_order, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(user)
        .bind(category)
        .bind(kind)
        .bind(target)
        .bind(&label)
        .bind(order)
        .bind(now())
        .execute(&mut *tx)
        .await?
        .last_insert_rowid();
        tx.commit().await?;
        Ok(id)
    }

    pub async fn rename_bookmark(&self, user: Option<i64>, id: i64, label: &str) -> Result<(), StoreError> {
        let label = name(label, MAX_LABEL, "bookmark")?;
        let done = sqlx::query("UPDATE bookmarks SET label = ? WHERE id = ? AND user_id IS ?")
            .bind(&label)
            .bind(id)
            .bind(user)
            .execute(&self.pool)
            .await?;
        if done.rows_affected() == 0 {
            return Err(refused("That bookmark is not there any more."));
        }
        Ok(())
    }

    pub async fn remove_bookmark(&self, user: Option<i64>, id: i64) -> Result<(), StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        sqlx::query("DELETE FROM bookmarks WHERE id = ? AND user_id IS ?")
            .bind(id)
            .bind(user)
            .execute(&mut *tx)
            .await?;
        renumber_all(&mut tx, user).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Moves a bookmark into `category` (Unsorted with `None`), to be the
    /// `index`th there (past the end: last).
    pub async fn move_bookmark(
        &self,
        user: Option<i64>,
        id: i64,
        category: Option<i64>,
        index: usize,
    ) -> Result<(), StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let have = read(&mut tx, user).await?;
        if !have.marks.iter().any(|m| m.id == id) {
            return Err(refused("That bookmark is not there any more."));
        }
        if let Some(c) = category
            && !have.categories.iter().any(|x| x.id == c)
        {
            return Err(refused("That category is not there any more."));
        }
        let mut ids: Vec<i64> = have
            .marks
            .iter()
            .filter(|m| m.category == category && m.id != id)
            .map(|m| m.id)
            .collect();
        ids.insert(index.min(ids.len()), id);
        for (order, m) in ids.iter().enumerate() {
            sqlx::query("UPDATE bookmarks SET category_id = ?, sort_order = ? WHERE id = ?")
                .bind(category)
                .bind(order as i64)
                .bind(m)
                .execute(&mut *tx)
                .await?;
        }
        renumber_all(&mut tx, user).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Adds a category at the end.
    pub async fn add_category(&self, user: Option<i64>, name_: &str) -> Result<i64, StoreError> {
        let n = name(name_, MAX_CATEGORY, "category")?;
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let have = read(&mut tx, user).await?;
        if have.categories.len() >= MAX_CATEGORIES {
            return Err(StoreError::Refused(format!(
                "You have {MAX_CATEGORIES} categories, the most there can be."
            )));
        }
        if have
            .categories
            .iter()
            .any(|c| c.name.to_lowercase() == n.to_lowercase())
        {
            return Err(refused("There is a category with that name already."));
        }
        let id = sqlx::query("INSERT INTO bookmark_categories (user_id, name, sort_order) VALUES (?, ?, ?)")
            .bind(user)
            .bind(&n)
            .bind(have.categories.len() as i64)
            .execute(&mut *tx)
            .await?
            .last_insert_rowid();
        tx.commit().await?;
        Ok(id)
    }

    pub async fn rename_category(&self, user: Option<i64>, id: i64, name_: &str) -> Result<(), StoreError> {
        let n = name(name_, MAX_CATEGORY, "category")?;
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let have = read(&mut tx, user).await?;
        if !have.categories.iter().any(|c| c.id == id) {
            return Err(refused("That category is not there any more."));
        }
        if have
            .categories
            .iter()
            .any(|c| c.id != id && c.name.to_lowercase() == n.to_lowercase())
        {
            return Err(refused("There is a category with that name already."));
        }
        sqlx::query("UPDATE bookmark_categories SET name = ? WHERE id = ?")
            .bind(&n)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Removes a category; its bookmarks go to the end of Unsorted.
    pub async fn remove_category(&self, user: Option<i64>, id: i64) -> Result<(), StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let have = read(&mut tx, user).await?;
        if !have.categories.iter().any(|c| c.id == id) {
            return Ok(());
        }
        let first = have.marks.iter().filter(|m| m.category.is_none()).count() as i64;
        let moving = have.marks.iter().filter(|m| m.category == Some(id));
        for (order, m) in (first..).zip(moving) {
            sqlx::query("UPDATE bookmarks SET category_id = NULL, sort_order = ? WHERE id = ?")
                .bind(order)
                .bind(m.id)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query("DELETE FROM bookmark_categories WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        renumber_all(&mut tx, user).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Moves a category to be the `index`th (past the end: last).
    pub async fn move_category(&self, user: Option<i64>, id: i64, index: usize) -> Result<(), StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let have = read(&mut tx, user).await?;
        if !have.categories.iter().any(|c| c.id == id) {
            return Err(refused("That category is not there any more."));
        }
        let mut ids: Vec<i64> = have
            .categories
            .iter()
            .map(|c| c.id)
            .filter(|c| *c != id)
            .collect();
        ids.insert(index.min(ids.len()), id);
        for (order, c) in ids.iter().enumerate() {
            sqlx::query("UPDATE bookmark_categories SET sort_order = ? WHERE id = ?")
                .bind(order as i64)
                .bind(c)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Puts a copy of `from`'s bookmarks in place of all of `to`'s: the
    /// starter set made from a member's, or (`None` to start with) put
    /// back as it was.
    pub async fn copy_bookmarks(&self, from: Option<i64>, to: Option<i64>) -> Result<(), StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        copy(&mut tx, from, to).await?;
        tx.commit().await?;
        Ok(())
    }
}

async fn read(tx: &mut Transaction<'_, Sqlite>, user: Option<i64>) -> Result<Marks, StoreError> {
    let categories =
        sqlx::query("SELECT id, name FROM bookmark_categories WHERE user_id IS ? ORDER BY sort_order, id")
            .bind(user)
            .fetch_all(&mut **tx)
            .await?
            .into_iter()
            .map(|r| Category {
                id: r.get("id"),
                name: r.get("name"),
            })
            .collect();
    let marks = sqlx::query(
        "SELECT id, category_id, kind, target, label FROM bookmarks WHERE user_id IS ?
         ORDER BY sort_order, id",
    )
    .bind(user)
    .fetch_all(&mut **tx)
    .await?
    .into_iter()
    .map(|r| Mark {
        id: r.get("id"),
        category: r.get("category_id"),
        kind: r.get("kind"),
        target: r.get("target"),
        label: r.get("label"),
    })
    .collect();
    Ok(Marks { categories, marks })
}

/// Numbers each category's bookmarks 0, 1, 2… in their order.
async fn renumber_all(tx: &mut Transaction<'_, Sqlite>, user: Option<i64>) -> Result<(), StoreError> {
    let have = read(tx, user).await?;
    let mut seen: Vec<(Option<i64>, i64)> = Vec::new();
    for m in &have.marks {
        let order = match seen.iter_mut().find(|(c, _)| *c == m.category) {
            Some((_, n)) => {
                *n += 1;
                *n
            }
            None => {
                seen.push((m.category, 0));
                0
            }
        };
        sqlx::query("UPDATE bookmarks SET sort_order = ? WHERE id = ?")
            .bind(order)
            .bind(m.id)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

/// See [`Store::copy_bookmarks`]; also used when an account is made.
pub(crate) async fn copy(
    tx: &mut Transaction<'_, Sqlite>,
    from: Option<i64>,
    to: Option<i64>,
) -> Result<(), StoreError> {
    if from == to {
        return Ok(());
    }
    let have = read(tx, from).await?;
    sqlx::query("DELETE FROM bookmarks WHERE user_id IS ?")
        .bind(to)
        .execute(&mut **tx)
        .await?;
    sqlx::query("DELETE FROM bookmark_categories WHERE user_id IS ?")
        .bind(to)
        .execute(&mut **tx)
        .await?;
    let mut ids = Vec::new();
    for (order, c) in have.categories.iter().enumerate() {
        let id = sqlx::query("INSERT INTO bookmark_categories (user_id, name, sort_order) VALUES (?, ?, ?)")
            .bind(to)
            .bind(&c.name)
            .bind(order as i64)
            .execute(&mut **tx)
            .await?
            .last_insert_rowid();
        ids.push((c.id, id));
    }
    let at = now();
    for (order, m) in have.marks.iter().enumerate() {
        let category = m
            .category
            .and_then(|c| ids.iter().find(|(old, _)| *old == c).map(|(_, new)| *new));
        sqlx::query(
            "INSERT INTO bookmarks (user_id, category_id, kind, target, label, sort_order, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(to)
        .bind(category)
        .bind(&m.kind)
        .bind(&m.target)
        .bind(&m.label)
        .bind(order as i64)
        .bind(at)
        .execute(&mut **tx)
        .await?;
    }
    renumber_all(tx, to).await
}
