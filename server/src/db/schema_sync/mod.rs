//! Package schemas → real tables, at every start (docs/005).
//!
//! Each schema has a table `d_<package>__<name>` with the common columns and one or more
//! columns per field. `schema_tables` remembers what was built. On start the files are
//! compared with it:
//! - a new schema: the table and its indexes are created;
//! - a new field: its columns are added;
//! - `index` turned on or off: the index is created or dropped;
//! - every table has an index by owner, for lists limited by visibility;
//! - a field removed, its type or target changed, a schema removed: the start stops, as
//!   data would be lost or misread. Such changes need a migration in the package.

use anyhow::{bail, Result};
use rusqlite::{params, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};

use super::now_ms;
use crate::packages::{Registry, Schema};

#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct ColumnSpec {
    name: String,
    sql: String,
    /// Field type ID; the same for every column of a field.
    #[serde(rename = "type")]
    type_id: String,
    target: Option<String>,
}

fn desired_columns(schema: &Schema) -> Vec<ColumnSpec> {
    schema
        .fields
        .iter()
        .flat_map(|f| {
            f.ty.columns().iter().map(move |c| ColumnSpec {
                name: format!("{}{}", f.id(), c.suffix),
                sql: c.sql.to_string(),
                type_id: f.def.type_id.clone(),
                target: f.ty.target().map(str::to_string),
            })
        })
        .collect()
}

fn desired_indexes(schema: &Schema) -> Vec<String> {
    schema
        .fields
        .iter()
        .filter(|f| f.def.index)
        .map(|f| f.id().to_string())
        .collect()
}

/// A column definition. References to a schema get a real foreign key; references to an
/// interface can point into several tables and are checked by the command.
fn column_sql(reg: &Registry, c: &ColumnSpec) -> String {
    let fk = c
        .target
        .as_deref()
        .and_then(|t| reg.schema(t))
        .map(|s| format!(" REFERENCES \"{}\"(id)", s.table))
        .unwrap_or_default();
    format!("\"{}\" {}{fk}", c.name, c.sql)
}

fn index_name(table: &str, field: &str) -> String {
    format!("{table}__i_{field}")
}

/// Indexes serve live records only (`deleted_at IS NULL`); they end with `id`, which is
/// the tie-breaker of every sort, so pages come straight from the index.
fn create_index(tx: &rusqlite::Connection, table: &str, field: &str) -> Result<()> {
    tx.execute_batch(&format!(
        "CREATE INDEX \"{}\" ON \"{table}\"(collection_id, \"{field}\", id) WHERE deleted_at IS NULL",
        index_name(table, field)
    ))?;
    Ok(())
}

/// Lists limited to visible owners (docs/006) read this index, one range per owner.
fn ensure_owner_index(tx: &rusqlite::Connection, table: &str) -> Result<()> {
    tx.execute_batch(&format!(
        "CREATE INDEX IF NOT EXISTS \"{}\" ON \"{table}\"(collection_id, owner_member_id, id) WHERE deleted_at IS NULL",
        super::records::owner_index(table)
    ))?;
    Ok(())
}

fn create_table(
    tx: &rusqlite::Connection,
    reg: &Registry,
    schema: &Schema,
    cols: &[ColumnSpec],
) -> Result<()> {
    let table = &schema.table;
    let fields: Vec<String> = cols
        .iter()
        .map(|c| format!(",\n  {}", column_sql(reg, c)))
        .collect();
    tx.execute_batch(&format!(
        "CREATE TABLE \"{table}\" (
           id TEXT PRIMARY KEY,
           workspace_id TEXT NOT NULL REFERENCES workspaces(id),
           collection_id TEXT NOT NULL REFERENCES collections(id),
           revision INTEGER NOT NULL,
           owner_member_id TEXT NOT NULL REFERENCES members(id),
           created_at INTEGER NOT NULL,
           created_by TEXT NOT NULL REFERENCES members(id),
           updated_at INTEGER NOT NULL,
           updated_by TEXT NOT NULL REFERENCES members(id),
           deleted_at INTEGER,
           extra TEXT NOT NULL DEFAULT '{{}}'{}
         ) STRICT;
         CREATE INDEX \"{table}__list\" ON \"{table}\"(collection_id, id) WHERE deleted_at IS NULL;
         CREATE INDEX \"{table}__deleted\" ON \"{table}\"(collection_id, deleted_at) WHERE deleted_at IS NOT NULL;",
        fields.concat()
    ))?;
    Ok(())
}

pub fn sync(tx: &Transaction, reg: &Registry) -> Result<()> {
    let mut problems = Vec::new();
    for schema in reg.schemas.values() {
        if let Err(e) = sync_schema(tx, reg, schema) {
            problems.push(format!("{}: {e}", schema.id));
        }
    }
    let mut stmt = tx.prepare("SELECT schema_id FROM schema_tables ORDER BY schema_id")?;
    let stored: Vec<String> = stmt
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    // Own tables (docs/056) are made by commands, not by packages.
    let gone = stored
        .iter()
        .filter(|id| !reg.schemas.contains_key(*id) && !crate::packages::own::is_own(id));
    for id in gone {
        problems.push(format!("{id}: the schema is gone from packages, but its table remains; restore it or write a migration"));
    }
    if !problems.is_empty() {
        bail!(
            "schema tables do not match packages:\n  - {}",
            problems.join("\n  - ")
        );
    }
    Ok(())
}

/// The table of an own table (docs/056), made or given its new columns inside the command
/// that changed the structure. `schema` holds removed fields too: their columns stay.
pub fn sync_own(tx: &rusqlite::Connection, reg: &Registry, schema: &Schema) -> Result<()> {
    sync_schema(tx, reg, schema)
}

/// Clear the way for a field of an own table to take a new type (docs/056): its index is
/// dropped and its columns are renamed to `<name>__was<mark>`, so their data stays in the
/// table, out of the way. `schema_tables` forgets them; the next sync adds the new ones.
pub fn set_aside(
    tx: &rusqlite::Connection,
    schema_id: &str,
    table: &str,
    field: &str,
    columns: &[String],
    mark: i64,
) -> Result<()> {
    let (stored_cols, stored_indexes): (String, String) = tx.query_row(
        "SELECT columns, indexes FROM schema_tables WHERE schema_id = ?1",
        [schema_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let mut cols: Vec<ColumnSpec> = serde_json::from_str(&stored_cols)?;
    let mut indexes: Vec<String> = serde_json::from_str(&stored_indexes)?;
    if indexes.iter().any(|f| f == field) {
        tx.execute_batch(&format!(
            "DROP INDEX IF EXISTS \"{}\"",
            index_name(table, field)
        ))?;
        indexes.retain(|f| f != field);
    }
    for c in columns {
        tx.execute_batch(&format!(
            "ALTER TABLE \"{table}\" RENAME COLUMN \"{c}\" TO \"{c}__was{mark}\""
        ))?;
    }
    cols.retain(|c| !columns.contains(&c.name));
    tx.execute(
        "UPDATE schema_tables SET columns = ?2, indexes = ?3 WHERE schema_id = ?1",
        params![
            schema_id,
            serde_json::to_string(&cols)?,
            serde_json::to_string(&indexes)?
        ],
    )?;
    Ok(())
}

fn sync_schema(tx: &rusqlite::Connection, reg: &Registry, schema: &Schema) -> Result<()> {
    let cols = desired_columns(schema);
    let indexes = desired_indexes(schema);
    let stored: Option<(String, String, String)> = tx
        .query_row(
            "SELECT table_name, columns, indexes FROM schema_tables WHERE schema_id = ?1",
            [&schema.id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let table = &schema.table;
    match stored {
        None => {
            create_table(tx, reg, schema, &cols)?;
            for field in &indexes {
                create_index(tx, table, field)?;
            }
            tracing::info!("created table {table}");
        }
        Some((stored_table, stored_cols, stored_indexes)) => {
            if &stored_table != table {
                bail!("table name changed from {stored_table} to {table}");
            }
            let old_cols: Vec<ColumnSpec> = serde_json::from_str(&stored_cols)?;
            let old_indexes: Vec<String> = serde_json::from_str(&stored_indexes)?;
            for old in &old_cols {
                match cols.iter().find(|c| c.name == old.name) {
                    None => bail!(
                        "field column `{}` was removed; write a migration to move or drop its data",
                        old.name
                    ),
                    Some(new) if new != old => bail!(
                        "column `{}` changed from {} {:?} to {} {:?}; write a migration",
                        old.name,
                        old.type_id,
                        old.target,
                        new.type_id,
                        new.target
                    ),
                    Some(_) => {}
                }
            }
            for new in cols
                .iter()
                .filter(|c| !old_cols.iter().any(|o| o.name == c.name))
            {
                tx.execute_batch(&format!(
                    "ALTER TABLE \"{table}\" ADD COLUMN {}",
                    column_sql(reg, new)
                ))?;
                tracing::info!("added column {table}.{}", new.name);
            }
            for field in indexes.iter().filter(|f| !old_indexes.contains(f)) {
                create_index(tx, table, field)?;
            }
            for field in old_indexes.iter().filter(|f| !indexes.contains(f)) {
                tx.execute_batch(&format!("DROP INDEX \"{}\"", index_name(table, field)))?;
            }
        }
    }
    ensure_owner_index(tx, table)?;
    tx.execute(
        "INSERT INTO schema_tables (schema_id, table_name, columns, indexes, synced_at) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(schema_id) DO UPDATE SET columns = excluded.columns, indexes = excluded.indexes, synced_at = excluded.synced_at",
        params![schema.id, table, serde_json::to_string(&cols)?, serde_json::to_string(&indexes)?, now_ms()],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests;
