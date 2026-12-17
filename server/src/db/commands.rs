//! Answers to commands by idempotency key: a repeated command gets the first answer back
//! instead of running again. Kept for [`KEEP_DAYS`].

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};

pub const KEEP_DAYS: i64 = 7;

pub struct Stored {
    pub request_hash: String,
    pub status: u16,
    pub response: String,
}

pub fn find(conn: &Connection, user_id: &str, command_id: &str) -> Result<Option<Stored>> {
    Ok(conn
        .prepare_cached("SELECT request_hash, status, response FROM commands WHERE user_id = ?1 AND command_id = ?2")?
        .query_row(params![user_id, command_id], |r| {
            Ok(Stored {
                request_hash: r.get(0)?,
                status: r.get::<_, i64>(1)? as u16,
                response: r.get(2)?,
            })
        })
        .optional()?)
}

pub fn save(
    conn: &Connection,
    user_id: &str,
    command_id: &str,
    s: &Stored,
    now: i64,
) -> Result<()> {
    conn.prepare_cached("DELETE FROM commands WHERE at < ?1")?
        .execute([now - KEEP_DAYS * 24 * 3600 * 1000])?;
    conn.prepare_cached(
        "INSERT INTO commands (user_id, command_id, request_hash, status, response, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?
    .execute(params![user_id, command_id, s.request_hash, i64::from(s.status), s.response, now])?;
    Ok(())
}
