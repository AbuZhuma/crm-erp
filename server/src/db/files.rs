//! Uploaded files (docs/034): what is known about each, and where it is attached.

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension, Row};

pub struct FileRow {
    pub id: String,
    pub workspace_id: String,
    pub name: String,
    pub type_: String,
    pub size: i64,
    pub sha256: String,
    pub uploaded_by: String,
    pub created_at: i64,
    pub record_id: Option<String>,
    pub field: Option<String>,
    pub deleted_at: Option<i64>,
}

const COLS: &str = "id, workspace_id, name, type, size, sha256, uploaded_by, created_at, record_id, field, deleted_at";

fn from_row(r: &Row) -> rusqlite::Result<FileRow> {
    Ok(FileRow {
        id: r.get(0)?,
        workspace_id: r.get(1)?,
        name: r.get(2)?,
        type_: r.get(3)?,
        size: r.get(4)?,
        sha256: r.get(5)?,
        uploaded_by: r.get(6)?,
        created_at: r.get(7)?,
        record_id: r.get(8)?,
        field: r.get(9)?,
        deleted_at: r.get(10)?,
    })
}

pub fn insert(conn: &Connection, f: &FileRow) -> Result<()> {
    conn.execute(
        "INSERT INTO files (id, workspace_id, name, type, size, sha256, uploaded_by, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            f.id,
            f.workspace_id,
            f.name,
            f.type_,
            f.size,
            f.sha256,
            f.uploaded_by,
            f.created_at
        ],
    )?;
    Ok(())
}

pub fn get(conn: &Connection, id: &str) -> Result<Option<FileRow>> {
    Ok(conn
        .prepare_cached(&format!("SELECT {COLS} FROM files WHERE id = ?1"))?
        .query_row([id], from_row)
        .optional()?)
}

/// Bytes the workspace keeps, deleted files too: they stay on disk for the history.
pub fn used_bytes(conn: &Connection, ws: &str) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COALESCE(SUM(size), 0) FROM files WHERE workspace_id = ?1",
        [ws],
        |r| r.get(0),
    )?)
}

/// Attach to a record's field, or bring back one removed from it.
pub fn attach(
    conn: &Connection,
    id: &str,
    collection: &str,
    record: &str,
    field: &str,
) -> Result<()> {
    conn.execute(
        "UPDATE files SET collection_id = ?2, record_id = ?3, field = ?4, deleted_at = NULL WHERE id = ?1",
        params![id, collection, record, field],
    )?;
    Ok(())
}

pub fn mark_deleted(conn: &Connection, id: &str, now: i64) -> Result<()> {
    conn.execute(
        "UPDATE files SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, now],
    )?;
    Ok(())
}

/// Uploads never attached and older than `before`: removed here, `(workspace, id)` back,
/// so their bytes can go from disk once this commits.
pub fn take_stale(conn: &Connection, before: i64) -> Result<Vec<(String, String)>> {
    let stale = conn
        .prepare_cached(
            "SELECT workspace_id, id FROM files WHERE record_id IS NULL AND created_at < ?1",
        )?
        .query_map([before], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<Vec<(String, String)>>>()?;
    conn.execute(
        "DELETE FROM files WHERE record_id IS NULL AND created_at < ?1",
        [before],
    )?;
    Ok(stale)
}
