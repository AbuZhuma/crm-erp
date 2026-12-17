//! Workspaces. Each keeps its own journal counter (`last_seq`).

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    /// Public ID of the user who created it.
    #[serde(rename = "owner")]
    pub owner_user_id: String,
    pub revision: i64,
    pub last_seq: i64,
    #[serde(serialize_with = "super::ts::serialize")]
    pub created_at: i64,
    #[serde(serialize_with = "super::ts::option")]
    pub archived_at: Option<i64>,
    /// Raised by every change of access; see `db::access::bump`.
    #[serde(skip)]
    pub access_version: i64,
}

const COLS: &str =
    "w.id, w.name, w.owner_user_id, w.revision, w.last_seq, w.created_at, w.archived_at, w.access_version";

fn from_row(r: &Row) -> rusqlite::Result<Workspace> {
    Ok(Workspace {
        id: r.get(0)?,
        name: r.get(1)?,
        owner_user_id: r.get(2)?,
        revision: r.get(3)?,
        last_seq: r.get(4)?,
        created_at: r.get(5)?,
        archived_at: r.get(6)?,
        access_version: r.get(7)?,
    })
}

pub fn insert(conn: &Connection, w: &Workspace) -> Result<()> {
    conn.execute(
        "INSERT INTO workspaces (id, name, owner_user_id, revision, last_seq, created_at, archived_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![w.id, w.name, w.owner_user_id, w.revision, w.last_seq, w.created_at, w.archived_at],
    )?;
    Ok(())
}

pub fn get(conn: &Connection, id: &str) -> Result<Option<Workspace>> {
    Ok(conn
        .prepare_cached(&format!("SELECT {COLS} FROM workspaces w WHERE w.id = ?1"))?
        .query_row([id], from_row)
        .optional()?)
}

/// A workspace and the caller's member ID in it, if the caller is a member.
pub fn with_member(
    conn: &Connection,
    id: &str,
    user_id: &str,
) -> Result<Option<(Workspace, String)>> {
    Ok(conn
        .prepare_cached(&format!(
            "SELECT {COLS}, m.id FROM workspaces w
             JOIN members m ON m.workspace_id = w.id AND m.user_id = ?2 AND m.status = 'active'
             WHERE w.id = ?1"
        ))?
        .query_row(params![id, user_id], |r| Ok((from_row(r)?, r.get(8)?)))
        .optional()?)
}

/// Workspaces the user is an active member of, oldest first.
pub fn list_for_user(conn: &Connection, user_id: &str) -> Result<Vec<Workspace>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLS} FROM workspaces w
         JOIN members m ON m.workspace_id = w.id AND m.user_id = ?1 AND m.status = 'active'
         ORDER BY w.id"
    ))?;
    let rows = stmt.query_map([user_id], from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Workspaces the user owns and has not archived: the limit counts these.
pub fn count_active_owned(conn: &Connection, user_id: &str) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM workspaces WHERE owner_user_id = ?1 AND archived_at IS NULL",
        [user_id],
        |r| r.get(0),
    )?)
}

pub fn rename(conn: &Connection, id: &str, name: &str) -> Result<()> {
    conn.execute(
        "UPDATE workspaces SET name = ?2, revision = revision + 1 WHERE id = ?1",
        params![id, name],
    )?;
    Ok(())
}

/// Hand the workspace to another user.
pub fn set_owner(conn: &Connection, id: &str, user_id: &str) -> Result<()> {
    conn.execute(
        "UPDATE workspaces SET owner_user_id = ?2, revision = revision + 1 WHERE id = ?1",
        params![id, user_id],
    )?;
    Ok(())
}

pub fn set_archived(conn: &Connection, id: &str, at: Option<i64>) -> Result<()> {
    conn.execute(
        "UPDATE workspaces SET archived_at = ?2, revision = revision + 1 WHERE id = ?1",
        params![id, at],
    )?;
    Ok(())
}

/// The next journal number. Writes are serialized and run in one transaction with the
/// journal row, so numbers have no gaps.
pub fn next_seq(conn: &Connection, id: &str) -> Result<i64> {
    Ok(conn
        .prepare_cached(
            "UPDATE workspaces SET last_seq = last_seq + 1 WHERE id = ?1 RETURNING last_seq",
        )?
        .query_row([id], |r| r.get(0))?)
}
