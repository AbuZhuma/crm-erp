//! Who uses the marketplace (docs/072): its directions, the accounts that may publish,
//! each account's collection and what was installed where.

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::fields::I18n;

#[derive(Clone, Debug, Serialize)]
pub struct Category {
    pub id: String,
    pub slug: String,
    pub title: I18n,
    pub position: i64,
    #[serde(serialize_with = "super::ts::option")]
    pub archived_at: Option<i64>,
}

fn title(text: String) -> rusqlite::Result<I18n> {
    serde_json::from_str(&text).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(2, rusqlite::types::Type::Text, Box::new(e))
    })
}

/// Directions in their order; archived ones only when asked for.
pub fn categories(conn: &Connection, archived: bool) -> Result<Vec<Category>> {
    let filter = if archived {
        ""
    } else {
        "WHERE archived_at IS NULL"
    };
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT id, slug, title, position, archived_at FROM market_categories {filter}
         ORDER BY position, slug"
    ))?;
    let rows = stmt.query_map([], |r| {
        Ok(Category {
            id: r.get(0)?,
            slug: r.get(1)?,
            title: title(r.get(2)?)?,
            position: r.get(3)?,
            archived_at: r.get(4)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn category_insert(conn: &Connection, c: &Category, now: i64) -> Result<()> {
    conn.execute(
        "INSERT INTO market_categories (id, slug, title, position, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            c.id,
            c.slug,
            serde_json::to_string(&c.title)?,
            c.position,
            now
        ],
    )?;
    Ok(())
}

pub fn category_update(conn: &Connection, c: &Category) -> Result<()> {
    conn.execute(
        "UPDATE market_categories SET slug = ?2, title = ?3, position = ?4, archived_at = ?5
         WHERE id = ?1",
        params![
            c.id,
            c.slug,
            serde_json::to_string(&c.title)?,
            c.position,
            c.archived_at
        ],
    )?;
    Ok(())
}

pub fn slug_taken(conn: &Connection, slug: &str, other_than: &str) -> Result<bool> {
    Ok(conn
        .prepare_cached("SELECT 1 FROM market_categories WHERE slug = ?1 AND id <> ?2")?
        .query_row(params![slug, other_than], |_| Ok(()))
        .optional()?
        .is_some())
}

#[derive(Debug, Serialize)]
pub struct Publisher {
    pub user_id: String,
    pub username: Option<String>,
    pub granted_by: String,
    #[serde(serialize_with = "super::ts::serialize")]
    pub granted_at: i64,
}

pub fn publishers(conn: &Connection) -> Result<Vec<Publisher>> {
    let mut stmt = conn.prepare_cached(
        "SELECT p.user_id, u.username, p.granted_by, p.granted_at FROM market_publishers p
         LEFT JOIN users u ON u.public_id = p.user_id ORDER BY p.granted_at",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(Publisher {
            user_id: r.get(0)?,
            username: r.get(1)?,
            granted_by: r.get(2)?,
            granted_at: r.get(3)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn is_publisher(conn: &Connection, user_id: &str) -> Result<bool> {
    Ok(conn
        .prepare_cached("SELECT 1 FROM market_publishers WHERE user_id = ?1")?
        .query_row([user_id], |_| Ok(()))
        .optional()?
        .is_some())
}

/// Granted once; granting again changes nothing.
pub fn grant(conn: &Connection, user_id: &str, by: &str, now: i64) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO market_publishers (user_id, granted_by, granted_at)
         VALUES (?1, ?2, ?3)",
        params![user_id, by, now],
    )?;
    Ok(())
}

pub fn revoke(conn: &Connection, user_id: &str) -> Result<bool> {
    Ok(conn.execute(
        "DELETE FROM market_publishers WHERE user_id = ?1",
        [user_id],
    )? > 0)
}

pub fn user_exists(conn: &Connection, user_id: &str) -> Result<bool> {
    Ok(conn
        .prepare_cached("SELECT 1 FROM users WHERE public_id = ?1")?
        .query_row([user_id], |_| Ok(()))
        .optional()?
        .is_some())
}

/// Added once; adding again keeps the first time.
pub fn collect(conn: &Connection, user_id: &str, build_id: &str, now: i64) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO market_collection (user_id, build_id, added_at) VALUES (?1, ?2, ?3)",
        params![user_id, build_id, now],
    )?;
    Ok(())
}

pub fn uncollect(conn: &Connection, user_id: &str, build_id: &str) -> Result<bool> {
    Ok(conn.execute(
        "DELETE FROM market_collection WHERE user_id = ?1 AND build_id = ?2",
        params![user_id, build_id],
    )? > 0)
}

pub fn collected_ids(conn: &Connection, user_id: &str) -> Result<Vec<String>> {
    let mut stmt =
        conn.prepare_cached("SELECT build_id FROM market_collection WHERE user_id = ?1")?;
    let rows = stmt.query_map([user_id], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub struct Install<'a> {
    pub id: &'a str,
    pub build_id: &'a str,
    pub version: i64,
    pub workspace_id: &'a str,
    pub section_id: Option<&'a str>,
    pub installed_by: &'a str,
}

pub fn installed(conn: &Connection, i: &Install, now: i64) -> Result<()> {
    conn.execute(
        "INSERT INTO market_installs (id, build_id, version, workspace_id, section_id,
             installed_by, installed_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            i.id,
            i.build_id,
            i.version,
            i.workspace_id,
            i.section_id,
            i.installed_by,
            now
        ],
    )?;
    Ok(())
}

/// How many times each build was installed.
pub fn install_counts(conn: &Connection) -> Result<std::collections::HashMap<String, i64>> {
    let mut stmt =
        conn.prepare_cached("SELECT build_id, COUNT(*) FROM market_installs GROUP BY build_id")?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}
