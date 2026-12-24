//! Values already used in one field of a table, the most frequent first: an open choice
//! offers them next to its options (docs/027).

use anyhow::Result;
use rusqlite::{params, Connection};

/// How many values a picker is offered at most.
pub const MAX_VALUES: i64 = 200;

/// `owners`: a JSON list of member IDs whose records may be read; `None`: everyone's.
/// `list`: the column holds a JSON list (multiple choice), each item counted.
pub fn used(
    conn: &Connection,
    table: &str,
    column: &str,
    collection: &str,
    owners: Option<&str>,
    list: bool,
) -> Result<Vec<(String, i64)>> {
    let value = if list {
        "j.value"
    } else {
        &format!("t.\"{column}\"")
    };
    let from = if list {
        format!("\"{table}\" t, json_each(t.\"{column}\") j")
    } else {
        format!("\"{table}\" t")
    };
    let sql = format!(
        "SELECT {value} AS v, COUNT(*) AS n FROM {from}
         WHERE t.collection_id = ?1 AND t.deleted_at IS NULL AND t.\"{column}\" IS NOT NULL
           AND (?2 IS NULL OR t.owner_member_id IN (SELECT value FROM json_each(?2)))
         GROUP BY v ORDER BY n DESC, v LIMIT ?3"
    );
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map(params![collection, owners, MAX_VALUES], |r| {
        Ok((r.get(0)?, r.get(1)?))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
