//! Positions: the tree of the hierarchy. Members hold positions (`member_positions`).

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct Position {
    pub id: String,
    pub parent_id: Option<String>,
    pub name: String,
    /// Members on this position.
    pub members: Vec<String>,
    pub revision: i64,
    #[serde(serialize_with = "super::ts::serialize")]
    pub created_at: i64,
    #[serde(serialize_with = "super::ts::option")]
    pub archived_at: Option<i64>,
}

const COLS: &str = "p.id, p.parent_id, p.name, p.revision, p.created_at, p.archived_at,
     (SELECT json_group_array(mp.member_id) FROM member_positions mp WHERE mp.position_id = p.id)";

fn from_row(r: &Row) -> rusqlite::Result<Position> {
    let members: String = r.get(6)?;
    let mut members: Vec<String> = serde_json::from_str(&members).unwrap_or_default();
    members.sort();
    Ok(Position {
        id: r.get(0)?,
        parent_id: r.get(1)?,
        name: r.get(2)?,
        revision: r.get(3)?,
        created_at: r.get(4)?,
        archived_at: r.get(5)?,
        members,
    })
}

pub fn insert(
    conn: &Connection,
    id: &str,
    workspace_id: &str,
    parent: Option<&str>,
    name: &str,
    at: i64,
) -> Result<()> {
    conn.execute(
        "INSERT INTO positions (id, workspace_id, parent_id, name, revision, created_at) VALUES (?1, ?2, ?3, ?4, 1, ?5)",
        params![id, workspace_id, parent, name, at],
    )?;
    Ok(())
}

pub fn get(conn: &Connection, workspace_id: &str, id: &str) -> Result<Option<Position>> {
    Ok(conn
        .prepare_cached(&format!(
            "SELECT {COLS} FROM positions p WHERE p.id = ?1 AND p.workspace_id = ?2"
        ))?
        .query_row(params![id, workspace_id], from_row)
        .optional()?)
}

pub fn list(conn: &Connection, workspace_id: &str) -> Result<Vec<Position>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLS} FROM positions p WHERE p.workspace_id = ?1 ORDER BY p.parent_id NULLS FIRST, p.name, p.id"
    ))?;
    let rows = stmt.query_map([workspace_id], from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn count(conn: &Connection, workspace_id: &str) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM positions WHERE workspace_id = ?1",
        [workspace_id],
        |r| r.get(0),
    )?)
}

/// Live positions directly under `id`.
pub fn live_children(conn: &Connection, id: &str) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM positions WHERE parent_id = ?1 AND archived_at IS NULL",
        [id],
        |r| r.get(0),
    )?)
}

/// Parent chain, nearest first; used to refuse moving a position under itself.
pub fn ancestors(conn: &Connection, id: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare_cached(
        "WITH RECURSIVE up(id) AS (
             SELECT parent_id FROM positions WHERE id = ?1
             UNION ALL SELECT p.parent_id FROM positions p JOIN up ON p.id = up.id
         ) SELECT id FROM up WHERE id IS NOT NULL",
    )?;
    let rows = stmt.query_map([id], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn update(conn: &Connection, id: &str, name: &str, parent: Option<&str>) -> Result<()> {
    conn.execute(
        "UPDATE positions SET name = ?2, parent_id = ?3, revision = revision + 1 WHERE id = ?1",
        params![id, name, parent],
    )?;
    Ok(())
}

pub fn set_archived(conn: &Connection, id: &str, at: Option<i64>) -> Result<()> {
    conn.execute(
        "UPDATE positions SET archived_at = ?2, revision = revision + 1 WHERE id = ?1",
        params![id, at],
    )?;
    Ok(())
}
