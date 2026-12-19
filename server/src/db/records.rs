//! Records of schema tables. SQL is built from the schema: field columns follow the
//! common ones in schema order. Queries are cached per text by the connection, and the
//! text depends only on the schema and the shape of a list query, so the cache stays hot.

use anyhow::Result;
use rusqlite::types::Value as Sql;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};
use serde::Serialize;
use serde_json::{Map, Value as Json};

use crate::packages::Schema;

#[derive(Clone, Debug, Serialize)]
pub struct Record {
    pub id: String,
    pub collection_id: String,
    pub revision: i64,
    /// Member the record belongs to: who sees it follows from them (docs/006).
    pub owner: String,
    #[serde(serialize_with = "super::ts::serialize")]
    pub created_at: i64,
    pub created_by: String,
    #[serde(serialize_with = "super::ts::serialize")]
    pub updated_at: i64,
    pub updated_by: String,
    #[serde(serialize_with = "super::ts::option")]
    pub deleted_at: Option<i64>,
    /// Values of schema fields, every field present (`null`: no value).
    pub fields: Map<String, Json>,
    /// Values of the collection's user fields.
    pub extra: Map<String, Json>,
}

const HEAD: &str = "id, collection_id, revision, owner_member_id, created_at, created_by, updated_at, updated_by, deleted_at, extra";
const HEAD_LEN: usize = 10;

/// All field column names of a schema, in storage order.
pub fn columns(schema: &Schema) -> Vec<String> {
    schema
        .fields
        .iter()
        .flat_map(|f| f.column_names())
        .collect()
}

/// The index of live records by owner, made by schema sync for every table.
pub fn owner_index(table: &str) -> String {
    format!("{table}__owner")
}

pub(super) fn select(schema: &Schema) -> String {
    let cols: String = columns(schema)
        .iter()
        .map(|c| format!(", \"{c}\""))
        .collect();
    format!("SELECT {HEAD}{cols} FROM \"{}\"", schema.table)
}

pub(super) fn from_row(schema: &Schema, r: &Row) -> rusqlite::Result<Record> {
    let extra: String = r.get(9)?;
    let mut fields = Map::new();
    let mut at = HEAD_LEN;
    for f in &schema.fields {
        let n = f.ty.columns().len();
        let values = (at..at + n)
            .map(|i| r.get::<_, Sql>(i))
            .collect::<Result<Vec<_>, _>>()?;
        fields.insert(f.id().to_string(), f.value_of(&values));
        at += n;
    }
    Ok(Record {
        id: r.get(0)?,
        collection_id: r.get(1)?,
        revision: r.get(2)?,
        owner: r.get(3)?,
        created_at: r.get(4)?,
        created_by: r.get(5)?,
        updated_at: r.get(6)?,
        updated_by: r.get(7)?,
        deleted_at: r.get(8)?,
        fields,
        extra: serde_json::from_str(&extra).unwrap_or_default(),
    })
}

/// Where a record lives: (workspace, collection).
pub fn locate(conn: &Connection, id: &str) -> Result<Option<(String, String)>> {
    Ok(conn
        .prepare_cached("SELECT workspace_id, collection_id FROM record_index WHERE id = ?1")?
        .query_row([id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?)
}

pub fn get(conn: &Connection, schema: &Schema, id: &str) -> Result<Option<Record>> {
    Ok(conn
        .prepare_cached(&format!("{} WHERE id = ?1", select(schema)))?
        .query_row([id], |r| from_row(schema, r))
        .optional()?)
}

/// `Some(deleted_at)` if the record exists in this table.
pub fn deleted_at(conn: &Connection, table: &str, id: &str) -> Result<Option<Option<i64>>> {
    Ok(conn
        .prepare_cached(&format!("SELECT deleted_at FROM \"{table}\" WHERE id = ?1"))?
        .query_row([id], |r| r.get(0))
        .optional()?)
}

pub struct NewRecord<'a> {
    pub id: &'a str,
    pub workspace_id: &'a str,
    pub collection_id: &'a str,
    pub member_id: &'a str,
    pub now: i64,
    /// One value per column of [`columns`], NULL for no value.
    pub values: Vec<Sql>,
    pub extra: String,
}

pub fn insert(conn: &Connection, schema: &Schema, r: &NewRecord) -> Result<()> {
    let cols = columns(schema);
    let names: String = cols.iter().map(|c| format!(", \"{c}\"")).collect();
    let marks: String = (0..cols.len()).map(|i| format!(", ?{}", i + 7)).collect();
    let sql = format!(
        "INSERT INTO \"{}\" (id, workspace_id, collection_id, revision, owner_member_id, created_at, created_by, updated_at, updated_by, extra{names})
         VALUES (?1, ?2, ?3, 1, ?4, ?5, ?4, ?5, ?4, ?6{marks})",
        schema.table
    );
    let head = [
        Sql::Text(r.id.into()),
        Sql::Text(r.workspace_id.into()),
        Sql::Text(r.collection_id.into()),
        Sql::Text(r.member_id.into()),
        Sql::Integer(r.now),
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

pub struct Update<'a> {
    pub id: &'a str,
    pub revision: i64,
    pub member_id: &'a str,
    pub now: i64,
    pub sets: Vec<(String, Sql)>,
    pub extra: Option<String>,
}

/// `false` if the record's revision is no longer `revision`.
pub fn update(conn: &Connection, schema: &Schema, u: &Update) -> Result<bool> {
    let mut sql = format!(
        "UPDATE \"{}\" SET revision = revision + 1, updated_at = ?3, updated_by = ?4",
        schema.table
    );
    let mut values = vec![
        Sql::Text(u.id.into()),
        Sql::Integer(u.revision),
        Sql::Integer(u.now),
        Sql::Text(u.member_id.into()),
    ];
    if let Some(extra) = &u.extra {
        values.push(Sql::Text(extra.clone()));
        sql += &format!(", extra = ?{}", values.len());
    }
    for (col, v) in &u.sets {
        values.push(v.clone());
        sql += &format!(", \"{col}\" = ?{}", values.len());
    }
    sql += " WHERE id = ?1 AND revision = ?2";
    Ok(conn
        .prepare_cached(&sql)?
        .execute(params_from_iter(values))?
        == 1)
}

/// Records of a collection, deleted ones too, whose `column` is empty: ID and revision.
pub fn without_value(
    conn: &Connection,
    schema: &Schema,
    collection_id: &str,
    column: &str,
) -> Result<Vec<(String, i64)>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT id, revision FROM \"{}\" WHERE collection_id = ?1 AND \"{column}\" IS NULL ORDER BY id",
        schema.table
    ))?;
    let rows = stmt.query_map([collection_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Delete (`Some(now)`) or restore (`None`). `false` on a revision mismatch.
pub fn set_deleted(
    conn: &Connection,
    schema: &Schema,
    id: &str,
    revision: i64,
    at: Option<i64>,
    member_id: &str,
    now: i64,
) -> Result<bool> {
    let n = conn
        .prepare_cached(&format!(
            "UPDATE \"{}\" SET deleted_at = ?3, revision = revision + 1, updated_at = ?4, updated_by = ?5 WHERE id = ?1 AND revision = ?2",
            schema.table
        ))?
        .execute(params![id, revision, at, now, member_id])?;
    Ok(n == 1)
}

/// How many records of a collection have a value in user field `field`.
pub fn count_extra(
    conn: &Connection,
    schema: &Schema,
    collection_id: &str,
    field: &str,
) -> Result<i64> {
    Ok(conn.query_row(
        &format!(
            "SELECT COUNT(*) FROM \"{}\" WHERE collection_id = ?1 AND json_extract(extra, ?2) IS NOT NULL",
            schema.table
        ),
        params![collection_id, format!("$.{field}")],
        |r| r.get(0),
    )?)
}

/// How many live records of a collection have no value in user field `field`.
pub fn count_missing_extra(
    conn: &Connection,
    schema: &Schema,
    collection_id: &str,
    field: &str,
) -> Result<i64> {
    Ok(conn.query_row(
        &format!(
            "SELECT COUNT(*) FROM \"{}\" WHERE collection_id = ?1 AND deleted_at IS NULL AND json_extract(extra, ?2) IS NULL",
            schema.table
        ),
        params![collection_id, format!("$.{field}")],
        |r| r.get(0),
    )?)
}

/// Give a record to another member. `false` on a revision mismatch.
pub fn set_owner(
    conn: &Connection,
    schema: &Schema,
    id: &str,
    revision: i64,
    owner: &str,
    member_id: &str,
    now: i64,
) -> Result<bool> {
    let n = conn
        .prepare_cached(&format!(
            "UPDATE \"{}\" SET owner_member_id = ?3, revision = revision + 1, updated_at = ?4, updated_by = ?5 WHERE id = ?1 AND revision = ?2",
            schema.table
        ))?
        .execute(params![id, revision, owner, now, member_id])?;
    Ok(n == 1)
}

/// Give every record of `from` in a workspace to `to`, in one table; how many.
pub fn reassign_all(
    conn: &Connection,
    table: &str,
    workspace_id: &str,
    from: &str,
    to: &str,
    member_id: &str,
    now: i64,
) -> Result<usize> {
    Ok(conn.execute(
        &format!(
            "UPDATE \"{table}\" SET owner_member_id = ?3, revision = revision + 1, updated_at = ?4, updated_by = ?5
             WHERE workspace_id = ?1 AND owner_member_id = ?2"
        ),
        params![workspace_id, from, to, now, member_id],
    )?)
}

/// Owners of records, by ID, for filtering the journal; missing IDs are left out.
pub fn owners(conn: &Connection, table: &str, ids: &[&str]) -> Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT id, owner_member_id FROM \"{table}\" WHERE id IN (SELECT value FROM json_each(?1))"
    ))?;
    let rows = stmt.query_map([serde_json::to_string(ids)?], |r| {
        Ok((r.get(0)?, r.get(1)?))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Records by ID, deleted ones too, in no particular order; missing IDs are left out.
pub fn by_ids(conn: &Connection, schema: &Schema, ids: &[&str]) -> Result<Vec<Record>> {
    let mut stmt = conn.prepare_cached(&format!(
        "{} WHERE id IN (SELECT value FROM json_each(?1))",
        select(schema)
    ))?;
    let rows = stmt.query_map([serde_json::to_string(ids)?], |r| from_row(schema, r))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Where records of a workspace live: (record, collection); others are left out.
pub fn locate_many(
    conn: &Connection,
    workspace_id: &str,
    ids: &[&str],
) -> Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, collection_id FROM record_index
         WHERE workspace_id = ?1 AND id IN (SELECT value FROM json_each(?2))",
    )?;
    let rows = stmt.query_map(params![workspace_id, serde_json::to_string(ids)?], |r| {
        Ok((r.get(0)?, r.get(1)?))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}
