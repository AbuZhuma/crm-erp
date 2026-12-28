//! Running stopwatches (docs/027): one per member and workspace. Rules are in
//! `commands::stopwatch`; this is only the table.

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;
use serde_json::{Map, Value as Json};

#[derive(Clone, Debug, Serialize)]
pub struct Stopwatch {
    pub workspace_id: String,
    pub member_id: String,
    #[serde(skip)]
    pub user_id: String,
    /// The table of sessions the time goes to.
    pub collection_id: String,
    pub task_id: Option<String>,
    pub fields: Map<String, Json>,
    #[serde(serialize_with = "crate::db::ts::serialize")]
    pub started_at: i64,
    /// Paused since then; the time does not run (docs/083).
    #[serde(serialize_with = "crate::db::ts::option")]
    pub paused_at: Option<i64>,
    /// Milliseconds it was paused before, not counted.
    pub paused_ms: i64,
    pub revision: i64,
}

impl Stopwatch {
    /// Milliseconds it has run by `now`, pauses left out.
    pub fn ran_ms(&self, now: i64) -> i64 {
        (self.paused_at.unwrap_or(now) - self.started_at - self.paused_ms).max(0)
    }
}

const COLUMNS: &str = "workspace_id, member_id, user_id, collection_id, task_id, fields, \
     started_at, revision, paused_at, paused_ms";

fn from_row(r: &Row) -> rusqlite::Result<Stopwatch> {
    let fields: String = r.get(5)?;
    Ok(Stopwatch {
        workspace_id: r.get(0)?,
        member_id: r.get(1)?,
        user_id: r.get(2)?,
        collection_id: r.get(3)?,
        task_id: r.get(4)?,
        fields: serde_json::from_str(&fields).unwrap_or_default(),
        started_at: r.get(6)?,
        revision: r.get(7)?,
        paused_at: r.get(8)?,
        paused_ms: r.get(9)?,
    })
}

pub fn get(conn: &Connection, ws: &str, member: &str) -> Result<Option<Stopwatch>> {
    Ok(conn
        .prepare_cached(&format!(
            "SELECT {COLUMNS} FROM stopwatches WHERE workspace_id = ?1 AND member_id = ?2"
        ))?
        .query_row([ws, member], from_row)
        .optional()?)
}

/// A person's stopwatches in every workspace, for the top bar outside a workspace.
pub fn of_user(conn: &Connection, user: &str) -> Result<Vec<Stopwatch>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM stopwatches WHERE user_id = ?1 ORDER BY started_at"
    ))?;
    let rows = stmt.query_map([user], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn insert(conn: &Connection, s: &Stopwatch) -> Result<()> {
    conn.prepare_cached(&format!(
        "INSERT INTO stopwatches ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)"
    ))?
    .execute(params![
        s.workspace_id,
        s.member_id,
        s.user_id,
        s.collection_id,
        s.task_id,
        Json::Object(s.fields.clone()).to_string(),
        s.started_at,
        s.revision,
        s.paused_at,
        s.paused_ms
    ])?;
    Ok(())
}

/// The task, the values and the pause change while it runs; the start stays.
pub fn update(conn: &Connection, s: &Stopwatch) -> Result<()> {
    conn.prepare_cached(
        "UPDATE stopwatches SET collection_id = ?3, task_id = ?4, fields = ?5, revision = ?6,
             paused_at = ?7, paused_ms = ?8
         WHERE workspace_id = ?1 AND member_id = ?2",
    )?
    .execute(params![
        s.workspace_id,
        s.member_id,
        s.collection_id,
        s.task_id,
        Json::Object(s.fields.clone()).to_string(),
        s.revision,
        s.paused_at,
        s.paused_ms
    ])?;
    Ok(())
}

pub fn remove(conn: &Connection, ws: &str, member: &str) -> Result<()> {
    conn.prepare_cached("DELETE FROM stopwatches WHERE workspace_id = ?1 AND member_id = ?2")?
        .execute([ws, member])?;
    Ok(())
}
