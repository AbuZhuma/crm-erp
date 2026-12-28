//! Builds of the marketplace and their versions (docs/072). A build's draft content is
//! kept in the build; each publication copies it into a version, and installs read the
//! last version. Lists leave the content out: it may be large.

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;
use serde_json::Value as Json;

use crate::fields::I18n;

#[derive(Clone, Debug, Serialize)]
pub struct Build {
    pub id: String,
    pub kind: String,
    pub category_id: Option<String>,
    pub title: I18n,
    pub description: I18n,
    pub format: i64,
    pub preview: Json,
    /// `None`: a build of the system.
    pub author_user_id: Option<String>,
    pub author_name: Option<String>,
    pub status: String,
    pub version: i64,
    #[serde(serialize_with = "super::ts::serialize")]
    pub created_at: i64,
    #[serde(serialize_with = "super::ts::serialize")]
    pub updated_at: i64,
    #[serde(serialize_with = "super::ts::option")]
    pub published_at: Option<i64>,
    #[serde(serialize_with = "super::ts::option")]
    pub archived_at: Option<i64>,
}

/// A build's new draft: what it is and what it holds.
pub struct Draft<'a> {
    pub kind: &'a str,
    pub category_id: Option<&'a str>,
    pub title: &'a I18n,
    pub description: &'a I18n,
    pub content: &'a str,
    pub format: i64,
    pub preview: &'a str,
}

#[derive(Debug, Serialize)]
pub struct Version {
    pub version: i64,
    pub created_by: String,
    #[serde(serialize_with = "super::ts::serialize")]
    pub created_at: i64,
}

const COLS: &str = "b.id, b.kind, b.category_id, b.title, b.description, b.format, b.preview,
     b.author_user_id, u.username, b.status, b.version, b.created_at, b.updated_at,
     b.published_at, b.archived_at";

const FROM: &str = "FROM market_builds b LEFT JOIN users u ON u.public_id = b.author_user_id";

fn json<T: serde::de::DeserializeOwned>(i: usize, text: &str) -> rusqlite::Result<T> {
    serde_json::from_str(text).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(e))
    })
}

fn from_row(r: &Row) -> rusqlite::Result<Build> {
    Ok(Build {
        id: r.get(0)?,
        kind: r.get(1)?,
        category_id: r.get(2)?,
        title: json(3, &r.get::<_, String>(3)?)?,
        description: json(4, &r.get::<_, String>(4)?)?,
        format: r.get(5)?,
        preview: json(6, &r.get::<_, String>(6)?)?,
        author_user_id: r.get(7)?,
        author_name: r.get(8)?,
        status: r.get(9)?,
        version: r.get(10)?,
        created_at: r.get(11)?,
        updated_at: r.get(12)?,
        published_at: r.get(13)?,
        archived_at: r.get(14)?,
    })
}

fn many(conn: &Connection, filter: &str, arg: Option<&str>) -> Result<Vec<Build>> {
    let sql = format!("SELECT {COLS} {FROM} WHERE b.archived_at IS NULL {filter} ORDER BY b.published_at DESC, b.created_at DESC");
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = match arg {
        Some(a) => stmt
            .query_map([a], from_row)?
            .collect::<Result<Vec<_>, _>>()?,
        None => stmt
            .query_map([], from_row)?
            .collect::<Result<Vec<_>, _>>()?,
    };
    Ok(rows)
}

/// Builds anyone signed in sees.
pub fn published(conn: &Connection) -> Result<Vec<Build>> {
    many(conn, "AND b.status = 'published'", None)
}

/// Builds of one author, drafts and hidden ones too.
pub fn by_author(conn: &Connection, user_id: &str) -> Result<Vec<Build>> {
    many(conn, "AND b.author_user_id = ?1", Some(user_id))
}

/// Every build that is not deleted: what an administrator sees.
pub fn all(conn: &Connection) -> Result<Vec<Build>> {
    many(conn, "", None)
}

pub fn get(conn: &Connection, id: &str) -> Result<Option<Build>> {
    let sql = format!("SELECT {COLS} {FROM} WHERE b.id = ?1 AND b.archived_at IS NULL");
    Ok(conn
        .prepare_cached(&sql)?
        .query_row([id], from_row)
        .optional()?)
}

/// The builds in an account's collection, newest added first; deleted ones are gone.
pub fn collected(conn: &Connection, user_id: &str) -> Result<Vec<(Build, i64)>> {
    let sql = format!(
        "SELECT {COLS}, c.added_at {FROM} JOIN market_collection c ON c.build_id = b.id
         WHERE c.user_id = ?1 AND b.archived_at IS NULL ORDER BY c.added_at DESC"
    );
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map([user_id], |r| Ok((from_row(r)?, r.get(15)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// A published version's content.
pub fn version_content(conn: &Connection, id: &str, version: i64) -> Result<Option<String>> {
    Ok(conn
        .prepare_cached(
            "SELECT content FROM market_build_versions WHERE build_id = ?1 AND version = ?2",
        )?
        .query_row(params![id, version], |r| r.get(0))
        .optional()?)
}

/// The draft differs from the last published version (or nothing is published yet).
pub fn draft_is_new(conn: &Connection, id: &str) -> Result<bool> {
    let same: Option<bool> = conn
        .prepare_cached(
            "SELECT b.content = v.content FROM market_builds b
             JOIN market_build_versions v ON v.build_id = b.id AND v.version = b.version
             WHERE b.id = ?1",
        )?
        .query_row([id], |r| r.get(0))
        .optional()?;
    Ok(!same.unwrap_or(false))
}

pub fn versions(conn: &Connection, id: &str) -> Result<Vec<Version>> {
    let mut stmt = conn.prepare_cached(
        "SELECT version, created_by, created_at FROM market_build_versions
         WHERE build_id = ?1 ORDER BY version DESC",
    )?;
    let rows = stmt.query_map([id], |r| {
        Ok(Version {
            version: r.get(0)?,
            created_by: r.get(1)?,
            created_at: r.get(2)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn insert(conn: &Connection, id: &str, author: &str, d: &Draft, now: i64) -> Result<()> {
    conn.execute(
        "INSERT INTO market_builds (id, kind, category_id, title, description, content, format,
             preview, author_user_id, status, version, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'draft', 0, ?10, ?10)",
        params![
            id,
            d.kind,
            d.category_id,
            serde_json::to_string(d.title)?,
            serde_json::to_string(d.description)?,
            d.content,
            d.format,
            d.preview,
            author,
            now
        ],
    )?;
    Ok(())
}

/// The build becomes the system's: no author.
pub fn make_system(conn: &Connection, id: &str) -> Result<()> {
    conn.execute(
        "UPDATE market_builds SET author_user_id = NULL WHERE id = ?1",
        [id],
    )?;
    Ok(())
}

pub fn set_about(
    conn: &Connection,
    id: &str,
    category_id: Option<&str>,
    title: &I18n,
    description: &I18n,
    now: i64,
) -> Result<()> {
    conn.execute(
        "UPDATE market_builds SET category_id = ?2, title = ?3, description = ?4, updated_at = ?5
         WHERE id = ?1",
        params![
            id,
            category_id,
            serde_json::to_string(title)?,
            serde_json::to_string(description)?,
            now
        ],
    )?;
    Ok(())
}

pub fn set_content(
    conn: &Connection,
    id: &str,
    content: &str,
    format: i64,
    preview: &str,
    now: i64,
) -> Result<()> {
    conn.execute(
        "UPDATE market_builds SET content = ?2, format = ?3, preview = ?4, updated_at = ?5
         WHERE id = ?1",
        params![id, content, format, preview, now],
    )?;
    Ok(())
}

/// The draft as the next version, and the build published.
pub fn publish(conn: &Connection, id: &str, by: &str, now: i64) -> Result<i64> {
    let version: i64 = conn.query_row(
        "SELECT version + 1 FROM market_builds WHERE id = ?1",
        [id],
        |r| r.get(0),
    )?;
    conn.execute(
        "INSERT INTO market_build_versions (build_id, version, content, preview, created_by, created_at)
         SELECT id, ?2, content, preview, ?3, ?4 FROM market_builds WHERE id = ?1",
        params![id, version, by, now],
    )?;
    conn.execute(
        "UPDATE market_builds SET version = ?2, status = 'published', published_at = ?3,
             updated_at = ?3 WHERE id = ?1",
        params![id, version, now],
    )?;
    Ok(version)
}

pub fn set_status(conn: &Connection, id: &str, status: &str, now: i64) -> Result<()> {
    conn.execute(
        "UPDATE market_builds SET status = ?2, updated_at = ?3 WHERE id = ?1",
        params![id, status, now],
    )?;
    Ok(())
}

/// Deleted: out of every list and collection; installs and versions stay as history.
pub fn archive(conn: &Connection, id: &str, now: i64) -> Result<()> {
    conn.execute(
        "UPDATE market_builds SET archived_at = ?2, updated_at = ?2 WHERE id = ?1",
        params![id, now],
    )?;
    conn.execute("DELETE FROM market_collection WHERE build_id = ?1", [id])?;
    Ok(())
}

/// The draft's content.
pub fn draft_content(conn: &Connection, id: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT content FROM market_builds WHERE id = ?1",
            [id],
            |r| r.get(0),
        )
        .optional()?)
}

/// A data package belongs to one section build (docs/079): the link is made again.
pub fn set_part_of(conn: &Connection, part: &str, owner: Option<&str>) -> Result<()> {
    conn.execute("DELETE FROM market_build_parts WHERE part_id = ?1", [part])?;
    if let Some(owner) = owner {
        conn.execute(
            "INSERT INTO market_build_parts (build_id, part_id, position)
             SELECT ?1, ?2, COUNT(*) FROM market_build_parts WHERE build_id = ?1",
            params![owner, part],
        )?;
    }
    Ok(())
}

/// The data packages of a section build, in their order.
pub fn parts(conn: &Connection, owner: &str) -> Result<Vec<String>> {
    let mut st = conn.prepare(
        "SELECT part_id FROM market_build_parts WHERE build_id = ?1 ORDER BY position, part_id",
    )?;
    let rows = st.query_map([owner], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
