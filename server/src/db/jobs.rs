//! The queue of what must happen at its time (docs/021): scheduled rules, timed steps of
//! processes, retries of rules that found a record held. One job per key.

use anyhow::Result;
use rusqlite::{params, Connection};
use serde_json::Value as Json;

#[derive(Clone, Debug)]
pub struct Job {
    pub id: i64,
    pub workspace_id: String,
    pub kind: String,
    pub key: String,
    pub payload: Json,
    pub attempts: i64,
}

pub struct NewJob<'a> {
    pub workspace_id: &'a str,
    pub kind: &'a str,
    pub key: &'a str,
    pub due_at: i64,
    pub payload: &'a Json,
    pub attempts: i64,
    pub now: i64,
}

/// Put a job in; one with the same key is replaced.
pub fn put(conn: &Connection, j: &NewJob) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO jobs (workspace_id, kind, key, due_at, payload, attempts, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT (key) DO UPDATE SET due_at = excluded.due_at, payload = excluded.payload,
                                         attempts = excluded.attempts, created_at = excluded.created_at",
    )?
    .execute(params![j.workspace_id, j.kind, j.key, j.due_at, j.payload.to_string(), j.attempts, j.now])?;
    Ok(())
}

pub fn remove(conn: &Connection, key: &str) -> Result<()> {
    conn.prepare_cached("DELETE FROM jobs WHERE key = ?1")?
        .execute([key])?;
    Ok(())
}

/// Every job whose key starts so. `prefix` ends with `:`, so the range is exact.
pub fn remove_prefix(conn: &Connection, prefix: &str) -> Result<()> {
    let end = format!("{};", prefix.trim_end_matches(':'));
    conn.prepare_cached("DELETE FROM jobs WHERE key >= ?1 AND key < ?2")?
        .execute([prefix, end.as_str()])?;
    Ok(())
}

/// Timed steps of a process for records of a collection, when it is detached.
pub fn remove_steps(conn: &Connection, collection_id: &str, process: &str) -> Result<()> {
    conn.prepare_cached(
        "DELETE FROM jobs WHERE kind = 'step' AND json_extract(payload, '$.collection') = ?1
                            AND json_extract(payload, '$.process') = ?2",
    )?
    .execute([collection_id, process])?;
    Ok(())
}

/// When the earliest job is due, if any.
pub fn next_due(conn: &Connection) -> Result<Option<i64>> {
    Ok(conn
        .prepare_cached("SELECT MIN(due_at) FROM jobs")?
        .query_row([], |r| r.get(0))?)
}

/// Jobs due by `now`, earliest first.
pub fn due(conn: &Connection, now: i64, limit: i64) -> Result<Vec<Job>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, workspace_id, kind, key, payload, attempts FROM jobs
         WHERE due_at <= ?1 ORDER BY due_at, id LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![now, limit], |r| {
        Ok(Job {
            id: r.get(0)?,
            workspace_id: r.get(1)?,
            kind: r.get(2)?,
            key: r.get(3)?,
            payload: serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or(Json::Null),
            attempts: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Take a job: gone unless it was put again in the meantime (then its key's row differs).
pub fn take(conn: &Connection, id: i64) -> Result<bool> {
    Ok(conn
        .prepare_cached("DELETE FROM jobs WHERE id = ?1")?
        .execute([id])?
        == 1)
}
