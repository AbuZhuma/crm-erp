//! Collections: a schema placed in a section. Also keeps the collection's user fields.

use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use crate::fields::FieldDef;

#[derive(Clone, Debug, Serialize)]
pub struct Collection {
    pub id: String,
    #[serde(skip)]
    pub workspace_id: String,
    pub section_id: String,
    #[serde(rename = "schema")]
    pub schema_id: String,
    pub name: String,
    pub position: i64,
    /// User fields; their values are in each record's `extra`.
    pub fields: Vec<FieldDef>,
    /// Processes leading its records (docs/021).
    pub processes: Vec<Attached>,
    /// Actions whose buttons it has (docs/023).
    pub actions: Vec<AttachedAction>,
    pub revision: i64,
    #[serde(serialize_with = "super::ts::serialize")]
    pub created_at: i64,
    #[serde(serialize_with = "super::ts::option")]
    pub archived_at: Option<i64>,
}

/// A process attached to a collection. Who attached it acts for its timed steps; when,
/// the journal tells.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Attached {
    pub process: String,
    /// Member ID.
    pub by: String,
}

/// An action attached to a collection: who attached it, and the collections its own
/// targets are bound to (`self` is the collection itself).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct AttachedAction {
    pub action: String,
    /// Member ID.
    pub by: String,
    #[serde(default)]
    pub targets: std::collections::BTreeMap<String, String>,
}

const COLS: &str = "id, workspace_id, section_id, schema_id, name, position, fields, revision, created_at, archived_at, processes, actions";

/// User fields are stored as the JSON the API shows; read back with the same strict parser.
pub fn parse_fields(json: &str) -> Result<Vec<FieldDef>> {
    let list: Vec<Json> = serde_json::from_str(json)?;
    list.into_iter()
        .map(|v| match v {
            Json::Object(map) => FieldDef::from_json(map, false).map_err(anyhow::Error::msg),
            _ => anyhow::bail!("user field is not an object"),
        })
        .collect()
}

type Raw = (Collection, String, String, String);

fn from_row(r: &Row) -> rusqlite::Result<Raw> {
    Ok((
        Collection {
            id: r.get(0)?,
            workspace_id: r.get(1)?,
            section_id: r.get(2)?,
            schema_id: r.get(3)?,
            name: r.get(4)?,
            position: r.get(5)?,
            fields: Vec::new(),
            processes: Vec::new(),
            actions: Vec::new(),
            revision: r.get(7)?,
            created_at: r.get(8)?,
            archived_at: r.get(9)?,
        },
        r.get(6)?,
        r.get(10)?,
        r.get(11)?,
    ))
}

fn finish((mut c, fields, processes, actions): Raw) -> Result<Collection> {
    c.fields =
        parse_fields(&fields).with_context(|| format!("user fields of collection {}", c.id))?;
    c.processes = serde_json::from_str(&processes)
        .with_context(|| format!("processes of collection {}", c.id))?;
    c.actions = serde_json::from_str(&actions)
        .with_context(|| format!("actions of collection {}", c.id))?;
    Ok(c)
}

pub fn insert(conn: &Connection, c: &Collection) -> Result<()> {
    conn.execute(
        &format!(
            "INSERT INTO collections ({COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)"
        ),
        params![
            c.id,
            c.workspace_id,
            c.section_id,
            c.schema_id,
            c.name,
            c.position,
            serde_json::to_string(&c.fields)?,
            c.revision,
            c.created_at,
            c.archived_at,
            serde_json::to_string(&c.processes)?,
            serde_json::to_string(&c.actions)?
        ],
    )?;
    Ok(())
}

pub fn get(conn: &Connection, workspace_id: &str, id: &str) -> Result<Option<Collection>> {
    conn.prepare_cached(&format!(
        "SELECT {COLS} FROM collections WHERE id = ?1 AND workspace_id = ?2"
    ))?
    .query_row(params![id, workspace_id], from_row)
    .optional()?
    .map(finish)
    .transpose()
}

pub fn list(conn: &Connection, workspace_id: &str) -> Result<Vec<Collection>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLS} FROM collections WHERE workspace_id = ?1 ORDER BY section_id, position, id"
    ))?;
    let rows = stmt
        .query_map([workspace_id], from_row)?
        .collect::<Result<Vec<_>, _>>()?;
    rows.into_iter().map(finish).collect()
}

pub fn count(conn: &Connection, workspace_id: &str) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM collections WHERE workspace_id = ?1",
        [workspace_id],
        |r| r.get(0),
    )?)
}

pub fn ids_in_section(conn: &Connection, section_id: &str) -> Result<Vec<String>> {
    let mut stmt = conn
        .prepare_cached("SELECT id FROM collections WHERE section_id = ?1 ORDER BY position, id")?;
    let rows = stmt.query_map([section_id], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn set_positions(conn: &Connection, ids: &[String]) -> Result<()> {
    let mut stmt = conn
        .prepare_cached("UPDATE collections SET position = ?2 WHERE id = ?1 AND position != ?2")?;
    for (i, id) in ids.iter().enumerate() {
        stmt.execute(params![id, i as i64])?;
    }
    Ok(())
}

pub fn update(conn: &Connection, id: &str, name: &str, section_id: &str) -> Result<()> {
    conn.execute(
        "UPDATE collections SET name = ?2, section_id = ?3, revision = revision + 1 WHERE id = ?1",
        params![id, name, section_id],
    )?;
    Ok(())
}

pub fn set_fields(conn: &Connection, id: &str, fields: &[FieldDef]) -> Result<()> {
    conn.execute(
        "UPDATE collections SET fields = ?2, revision = revision + 1 WHERE id = ?1",
        params![id, serde_json::to_string(fields)?],
    )?;
    Ok(())
}

pub fn set_processes(conn: &Connection, id: &str, list: &[Attached]) -> Result<()> {
    conn.execute(
        "UPDATE collections SET processes = ?2, revision = revision + 1 WHERE id = ?1",
        params![id, serde_json::to_string(list)?],
    )?;
    Ok(())
}

pub fn set_actions(conn: &Connection, id: &str, list: &[AttachedAction]) -> Result<()> {
    conn.execute(
        "UPDATE collections SET actions = ?2, revision = revision + 1 WHERE id = ?1",
        params![id, serde_json::to_string(list)?],
    )?;
    Ok(())
}

pub fn set_archived(conn: &Connection, id: &str, at: Option<i64>) -> Result<()> {
    conn.execute(
        "UPDATE collections SET archived_at = ?2, revision = revision + 1 WHERE id = ?1",
        params![id, at],
    )?;
    Ok(())
}
