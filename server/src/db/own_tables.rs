//! Counts the field constructor of own tables needs (docs/056) before it changes a
//! structure: live records, empty values, records holding an option.

use anyhow::Result;
use rusqlite::{params, Connection};

/// Live records of the collection.
pub fn live(conn: &Connection, table: &str, collection_id: &str) -> Result<i64> {
    Ok(conn.query_row(
        &format!(
            "SELECT COUNT(*) FROM \"{table}\" WHERE collection_id = ?1 AND deleted_at IS NULL"
        ),
        [collection_id],
        |r| r.get(0),
    )?)
}

/// Live records with nothing in `column`.
pub fn missing(conn: &Connection, table: &str, collection_id: &str, column: &str) -> Result<i64> {
    Ok(conn.query_row(
        &format!(
            "SELECT COUNT(*) FROM \"{table}\" WHERE collection_id = ?1 AND deleted_at IS NULL AND \"{column}\" IS NULL"
        ),
        [collection_id],
        |r| r.get(0),
    )?)
}

/// Records, deleted ones too, whose `column` holds the option: a choice column holds its
/// ID, a multiple choice column a JSON list of IDs.
pub fn with_option(
    conn: &Connection,
    table: &str,
    collection_id: &str,
    column: &str,
    option: &str,
    multiple: bool,
) -> Result<i64> {
    let test = if multiple {
        format!("EXISTS (SELECT 1 FROM json_each(\"{column}\") WHERE value = ?2)")
    } else {
        format!("\"{column}\" = ?2")
    };
    Ok(conn.query_row(
        &format!("SELECT COUNT(*) FROM \"{table}\" WHERE collection_id = ?1 AND {test}"),
        params![collection_id, option],
        |r| r.get(0),
    )?)
}
