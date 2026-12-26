//! Sections: the tree of the side panel. `position` orders siblings, 0 first.

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct Section {
    pub id: String,
    #[serde(skip)]
    pub workspace_id: String,
    pub parent_id: Option<String>,
    pub name: String,
    pub position: i64,
    pub revision: i64,
    #[serde(serialize_with = "super::ts::serialize")]
    pub created_at: i64,
    #[serde(serialize_with = "super::ts::option")]
    pub archived_at: Option<i64>,
    /// The template the section was made from, if any.
    pub template_id: Option<String>,
    /// `section`, or `category`: a heading that only holds sections (docs/053).
    pub kind: String,
}

pub const CATEGORY: &str = "category";

impl Section {
    pub fn is_category(&self) -> bool {
        self.kind == CATEGORY
    }
}

const COLS: &str =
    "id, workspace_id, parent_id, name, position, revision, created_at, archived_at, template_id, kind";

fn from_row(r: &Row) -> rusqlite::Result<Section> {
    Ok(Section {
        id: r.get(0)?,
        workspace_id: r.get(1)?,
        parent_id: r.get(2)?,
        name: r.get(3)?,
        position: r.get(4)?,
        revision: r.get(5)?,
        created_at: r.get(6)?,
        archived_at: r.get(7)?,
        template_id: r.get(8)?,
        kind: r.get(9)?,
    })
}

pub fn insert(conn: &Connection, s: &Section) -> Result<()> {
    conn.execute(
        &format!("INSERT INTO sections ({COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)"),
        params![
            s.id,
            s.workspace_id,
            s.parent_id,
            s.name,
            s.position,
            s.revision,
            s.created_at,
            s.archived_at,
            s.template_id,
            s.kind
        ],
    )?;
    Ok(())
}

/// A section of this workspace.
pub fn get(conn: &Connection, workspace_id: &str, id: &str) -> Result<Option<Section>> {
    Ok(conn
        .prepare_cached(&format!(
            "SELECT {COLS} FROM sections WHERE id = ?1 AND workspace_id = ?2"
        ))?
        .query_row(params![id, workspace_id], from_row)
        .optional()?)
}

/// The whole tree, ordered by parent and position.
pub fn list(conn: &Connection, workspace_id: &str) -> Result<Vec<Section>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLS} FROM sections WHERE workspace_id = ?1 ORDER BY parent_id NULLS FIRST, position, id"
    ))?;
    let rows = stmt.query_map([workspace_id], from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn count(conn: &Connection, workspace_id: &str) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM sections WHERE workspace_id = ?1",
        [workspace_id],
        |r| r.get(0),
    )?)
}

/// IDs of the children of `parent` (None: top level) in order.
pub fn sibling_ids(
    conn: &Connection,
    workspace_id: &str,
    parent: Option<&str>,
) -> Result<Vec<String>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id FROM sections WHERE workspace_id = ?1 AND parent_id IS ?2 ORDER BY position, id",
    )?;
    let rows = stmt.query_map(params![workspace_id, parent], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Does the section hold live sections.
pub fn has_live_children(conn: &Connection, id: &str) -> Result<bool> {
    Ok(conn
        .prepare_cached(
            "SELECT 1 FROM sections WHERE parent_id = ?1 AND archived_at IS NULL LIMIT 1",
        )?
        .exists([id])?)
}

/// Parent chain of a section, nearest first; used to refuse moving a section into itself.
pub fn ancestors(conn: &Connection, id: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare_cached(
        "WITH RECURSIVE up(id) AS (
             SELECT parent_id FROM sections WHERE id = ?1
             UNION ALL SELECT s.parent_id FROM sections s JOIN up ON s.id = up.id
         ) SELECT id FROM up WHERE id IS NOT NULL",
    )?;
    let rows = stmt.query_map([id], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Positions 0.. in the given order. Only rows whose position changes are touched.
pub fn set_positions(conn: &Connection, ids: &[String]) -> Result<()> {
    let mut stmt =
        conn.prepare_cached("UPDATE sections SET position = ?2 WHERE id = ?1 AND position != ?2")?;
    for (i, id) in ids.iter().enumerate() {
        stmt.execute(params![id, i as i64])?;
    }
    Ok(())
}

pub fn update(conn: &Connection, id: &str, name: &str, parent_id: Option<&str>) -> Result<()> {
    conn.execute(
        "UPDATE sections SET name = ?2, parent_id = ?3, revision = revision + 1 WHERE id = ?1",
        params![id, name, parent_id],
    )?;
    Ok(())
}

pub fn set_archived(conn: &Connection, id: &str, at: Option<i64>) -> Result<()> {
    conn.execute(
        "UPDATE sections SET archived_at = ?2, revision = revision + 1 WHERE id = ?1",
        params![id, at],
    )?;
    Ok(())
}
