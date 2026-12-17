//! Roles made in a workspace: a name and a set of permission atoms. Roles from packages
//! are not stored; they come from the registry.

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct Role {
    pub id: String,
    pub name: String,
    pub permissions: Vec<String>,
    pub revision: i64,
    #[serde(serialize_with = "super::ts::serialize")]
    pub created_at: i64,
    #[serde(serialize_with = "super::ts::option")]
    pub archived_at: Option<i64>,
}

const COLS: &str = "id, name, permissions, revision, created_at, archived_at";

fn from_row(r: &Row) -> rusqlite::Result<Role> {
    let permissions: String = r.get(2)?;
    Ok(Role {
        id: r.get(0)?,
        name: r.get(1)?,
        permissions: serde_json::from_str(&permissions).unwrap_or_default(),
        revision: r.get(3)?,
        created_at: r.get(4)?,
        archived_at: r.get(5)?,
    })
}

pub fn insert(
    conn: &Connection,
    id: &str,
    workspace_id: &str,
    name: &str,
    permissions: &[String],
    at: i64,
) -> Result<()> {
    conn.execute(
        "INSERT INTO roles (id, workspace_id, name, permissions, revision, created_at) VALUES (?1, ?2, ?3, ?4, 1, ?5)",
        params![id, workspace_id, name, serde_json::to_string(permissions)?, at],
    )?;
    Ok(())
}

pub fn get(conn: &Connection, workspace_id: &str, id: &str) -> Result<Option<Role>> {
    Ok(conn
        .prepare_cached(&format!(
            "SELECT {COLS} FROM roles WHERE id = ?1 AND workspace_id = ?2"
        ))?
        .query_row(params![id, workspace_id], from_row)
        .optional()?)
}

pub fn list(conn: &Connection, workspace_id: &str) -> Result<Vec<Role>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLS} FROM roles WHERE workspace_id = ?1 ORDER BY id"
    ))?;
    let rows = stmt.query_map([workspace_id], from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn count(conn: &Connection, workspace_id: &str) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM roles WHERE workspace_id = ?1",
        [workspace_id],
        |r| r.get(0),
    )?)
}

pub fn update(conn: &Connection, id: &str, name: &str, permissions: &[String]) -> Result<()> {
    conn.execute(
        "UPDATE roles SET name = ?2, permissions = ?3, revision = revision + 1 WHERE id = ?1",
        params![id, name, serde_json::to_string(permissions)?],
    )?;
    Ok(())
}

pub fn set_archived(conn: &Connection, id: &str, at: Option<i64>) -> Result<()> {
    conn.execute(
        "UPDATE roles SET archived_at = ?2, revision = revision + 1 WHERE id = ?1",
        params![id, at],
    )?;
    Ok(())
}
