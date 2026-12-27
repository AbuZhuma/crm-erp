//! A whole workspace read out and written back (docs/046). Rows of the structure tables
//! travel as JSON objects of their columns; a row written back may name only columns the
//! table has, so a file cannot reach anything but values.

use std::collections::HashMap;

use anyhow::{bail, Result};
use rusqlite::types::{Value as Sql, ValueRef};
use rusqlite::{params, params_from_iter, Connection};
use serde_json::{Map, Number, Value as Json};

use super::records::{self, Record};
use crate::packages::Schema;

/// A row of a structure table, without its `workspace_id`.
pub type Row = Map<String, Json>;

/// Tables a workspace's structure is kept in, in the order they are written back.
pub const TABLES: &[&str] = &[
    "sections",
    "collections",
    "pages",
    "forms",
    "positions",
    "roles",
    "role_assignments",
    "grants",
    "visibility_rules",
    "rules",
    "files",
];

fn known(table: &str) -> Result<()> {
    if !TABLES.contains(&table) {
        bail!("not a structure table: {table}");
    }
    Ok(())
}

fn to_json(v: ValueRef) -> Json {
    match v {
        ValueRef::Null => Json::Null,
        ValueRef::Integer(n) => Json::from(n),
        ValueRef::Real(x) => Number::from_f64(x).map_or(Json::Null, Json::Number),
        ValueRef::Text(t) => Json::String(String::from_utf8_lossy(t).into_owned()),
        ValueRef::Blob(b) => Json::String(hex::encode(b)),
    }
}

fn to_sql(v: &Json) -> Result<Sql> {
    Ok(match v {
        Json::Null => Sql::Null,
        Json::Bool(b) => Sql::Integer(i64::from(*b)),
        Json::Number(n) => match n.as_i64() {
            Some(i) => Sql::Integer(i),
            None => Sql::Real(n.as_f64().unwrap_or_default()),
        },
        Json::String(s) => Sql::Text(s.clone()),
        Json::Array(_) | Json::Object(_) => bail!("a column value is a list or an object"),
    })
}

/// Every row of `table` in the workspace, oldest first.
pub fn rows(conn: &Connection, table: &str, ws: &str) -> Result<Vec<Row>> {
    known(table)?;
    let mut stmt = conn.prepare(&format!(
        "SELECT * FROM \"{table}\" WHERE workspace_id = ?1 ORDER BY rowid"
    ))?;
    let names: Vec<String> = stmt.column_names().into_iter().map(String::from).collect();
    let rows = stmt.query_map([ws], |r| {
        let mut row = Row::new();
        for (i, name) in names.iter().enumerate() {
            if name != "workspace_id" {
                row.insert(name.clone(), to_json(r.get_ref(i)?));
            }
        }
        Ok(row)
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Column names of each structure table, read once per import.
pub struct Columns(HashMap<&'static str, Vec<String>>);

impl Columns {
    pub fn read(conn: &Connection) -> Result<Self> {
        let mut out = HashMap::new();
        for t in TABLES {
            let mut stmt = conn.prepare(&format!("SELECT name FROM pragma_table_info('{t}')"))?;
            let names = stmt.query_map([], |r| r.get::<_, String>(0))?;
            out.insert(*t, names.collect::<Result<Vec<_>, _>>()?);
        }
        Ok(Columns(out))
    }

    /// Columns of `table` that `row` names but the table does not have.
    pub fn unknown<'r>(&self, table: &str, row: &'r Row) -> Vec<&'r str> {
        let have = self.0.get(table);
        row.keys()
            .map(String::as_str)
            .filter(|k| *k == "workspace_id" || !have.is_some_and(|h| h.iter().any(|c| c == k)))
            .collect()
    }
}

/// Write a row back into the workspace. Its columns are checked by [`Columns::unknown`]
/// first; here they are checked again, so no other name ever reaches the SQL.
pub fn insert_row(
    conn: &Connection,
    columns: &Columns,
    table: &str,
    ws: &str,
    row: &Row,
) -> Result<()> {
    known(table)?;
    if !columns.unknown(table, row).is_empty() {
        bail!("unknown columns in {table}");
    }
    let names: String = row.keys().map(|k| format!(", \"{k}\"")).collect();
    let marks: String = (0..row.len()).map(|i| format!(", ?{}", i + 2)).collect();
    let sql = format!("INSERT INTO \"{table}\" (workspace_id{names}) VALUES (?1{marks})");
    let mut values = vec![Sql::Text(ws.to_string())];
    for v in row.values() {
        values.push(to_sql(v)?);
    }
    conn.prepare_cached(&sql)?
        .execute(params_from_iter(values))?;
    Ok(())
}

/// IDs of every member the workspace ever had, whatever their status.
pub fn member_ids(conn: &Connection, ws: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT id FROM members WHERE workspace_id = ?1 ORDER BY id")?;
    let rows = stmt.query_map([ws], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Every record of a collection, deleted ones too, oldest first, one at a time.
pub fn each_record(
    conn: &Connection,
    schema: &Schema,
    collection_id: &str,
    mut f: impl FnMut(Record) -> Result<()>,
) -> Result<()> {
    let mut stmt = conn.prepare(&format!(
        "{} WHERE collection_id = ?1 ORDER BY id",
        records::select(schema)
    ))?;
    let mut rows = stmt.query([collection_id])?;
    while let Some(r) = rows.next()? {
        f(records::from_row(schema, r)?)?;
    }
    Ok(())
}

/// A record as it comes from a file: its times are kept, the member is who loads it.
pub struct Imported<'a> {
    pub id: &'a str,
    pub workspace_id: &'a str,
    pub collection_id: &'a str,
    pub member_id: &'a str,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    /// One value per column of [`records::columns`], NULL for no value.
    pub values: Vec<Sql>,
    pub extra: String,
}

pub fn insert_record(conn: &Connection, schema: &Schema, r: &Imported) -> Result<()> {
    let cols = records::columns(schema);
    let names: String = cols.iter().map(|c| format!(", \"{c}\"")).collect();
    let marks: String = (0..cols.len()).map(|i| format!(", ?{}", i + 9)).collect();
    let sql = format!(
        "INSERT INTO \"{}\" (id, workspace_id, collection_id, revision, owner_member_id, created_at, created_by, updated_at, updated_by, deleted_at, extra{names})
         VALUES (?1, ?2, ?3, 1, ?4, ?5, ?4, ?6, ?4, ?7, ?8{marks})",
        schema.table
    );
    let head = [
        Sql::Text(r.id.into()),
        Sql::Text(r.workspace_id.into()),
        Sql::Text(r.collection_id.into()),
        Sql::Text(r.member_id.into()),
        Sql::Integer(r.created_at),
        Sql::Integer(r.updated_at),
        r.deleted_at.map_or(Sql::Null, Sql::Integer),
        Sql::Text(r.extra.clone()),
    ];
    conn.prepare_cached(&sql)?
        .execute(params_from_iter(head.iter().chain(r.values.iter())))?;
    conn.prepare_cached(
        "INSERT INTO record_index (id, workspace_id, collection_id) VALUES (?1, ?2, ?3)",
    )?
    .execute(params![r.id, r.workspace_id, r.collection_id])?;
    Ok(())
}

/// Rules of a loaded workspace start reading its journal after `seq`: what came with the
/// file does not set them off.
pub fn start_rules_after(conn: &Connection, ws: &str, seq: i64) -> Result<()> {
    conn.execute(
        "UPDATE rules SET start_seq = ?2 WHERE workspace_id = ?1",
        params![ws, seq],
    )?;
    conn.execute(
        "UPDATE workspaces SET rules_seq = ?2 WHERE id = ?1",
        params![ws, seq],
    )?;
    Ok(())
}

/// Rules installed into a workspace that has a journal start reading it after `seq`;
/// the rules already there go on where they were (docs/072).
pub fn start_rules_from(conn: &Connection, ids: &[String], seq: i64) -> Result<()> {
    let mut stmt = conn.prepare_cached("UPDATE rules SET start_seq = ?2 WHERE id = ?1")?;
    for id in ids {
        stmt.execute(params![id, seq])?;
    }
    Ok(())
}
