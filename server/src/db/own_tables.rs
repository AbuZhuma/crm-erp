//! What the field constructor of own tables needs (docs/056) before it changes a
//! structure: live records, empty values, records holding an option; and the values of a
//! field read and written whole for a change of its type.

use anyhow::Result;
use rusqlite::types::Value as Sql;
use rusqlite::{params, params_from_iter, Connection};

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

/// Live records with a text in `column`, and the text: the state of each record that
/// has one (docs/058).
pub fn live_texts(
    conn: &Connection,
    table: &str,
    collection_id: &str,
    column: &str,
) -> Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT id, \"{column}\" FROM \"{table}\"
         WHERE collection_id = ?1 AND deleted_at IS NULL AND typeof(\"{column}\") = 'text'"
    ))?;
    let rows = stmt.query_map([collection_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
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

/// Every record's values in `columns`, deleted records too; records with none are left out.
pub fn values(
    conn: &Connection,
    table: &str,
    collection_id: &str,
    columns: &[String],
) -> Result<Vec<(String, Vec<Sql>)>> {
    let cols: Vec<String> = columns.iter().map(|c| format!("\"{c}\"")).collect();
    let sql = format!(
        "SELECT id, {} FROM \"{table}\" WHERE collection_id = ?1 AND \"{}\" IS NOT NULL",
        cols.join(", "),
        columns[0]
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([collection_id], |r| {
        let mut vals = Vec::with_capacity(columns.len());
        for i in 0..columns.len() {
            vals.push(r.get::<_, Sql>(i + 1)?);
        }
        Ok((r.get::<_, String>(0)?, vals))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Write `columns` of each record; one statement, run once per record in the caller's
/// transaction.
pub fn write_values(
    conn: &Connection,
    table: &str,
    columns: &[String],
    rows: &[(String, Vec<Sql>)],
) -> Result<()> {
    let sets: Vec<String> = columns
        .iter()
        .enumerate()
        .map(|(i, c)| format!("\"{c}\" = ?{}", i + 2))
        .collect();
    let mut stmt = conn.prepare(&format!(
        "UPDATE \"{table}\" SET {} WHERE id = ?1",
        sets.join(", ")
    ))?;
    for (id, vals) in rows {
        let mut all = vec![Sql::Text(id.clone())];
        all.extend(vals.iter().cloned());
        stmt.execute(params_from_iter(all))?;
    }
    Ok(())
}
