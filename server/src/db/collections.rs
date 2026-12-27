//! Collections: a schema placed in a section. Also keeps the collection's user fields,
//! and for an own table (docs/056) its own structure.

use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use crate::fields::FieldDef;
use crate::packages::own_logic::OwnDef;
use crate::process::action::ActionDef;
use crate::process::Process;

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
    /// The structure of an own table, made in the interface; `None`: a package schema.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub own: Option<Own>,
}

/// The fields of an own table (docs/056). Each has real columns in its table; a removed
/// field keeps its columns and data and can come back.
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct Own {
    pub fields: Vec<FieldDef>,
    pub removed: Vec<FieldDef>,
    /// The number of the next field ID, `f<n>`: IDs are never used twice.
    pub next: u32,
    /// Interfaces of the core the table declares (docs/068): their fields carry the
    /// interface's codes, so the code reading them finds the table like a schema's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub implements: Vec<String>,
}

impl Own {
    pub fn parse(json: &str) -> Result<Own> {
        #[derive(Deserialize)]
        struct Raw {
            fields: Json,
            removed: Json,
            next: u32,
            #[serde(default)]
            implements: Vec<String>,
        }
        let raw: Raw = serde_json::from_str(json)?;
        Ok(Own {
            fields: parse_defs(&raw.fields.to_string(), true)?,
            removed: parse_defs(&raw.removed.to_string(), true)?,
            next: raw.next,
            implements: raw.implements,
        })
    }
}

/// A process attached to a collection. Who attached it acts for its timed steps; when,
/// the journal tells.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Attached {
    pub process: String,
    /// Member ID.
    pub by: String,
    /// An own process (docs/058): its definition lives here, with the attachment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub def: Option<OwnDef<Process>>,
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
    /// An own action (docs/058): its definition lives here, with the attachment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub def: Option<OwnDef<ActionDef>>,
}

const COLS: &str = "id, workspace_id, section_id, schema_id, name, position, fields, revision, created_at, archived_at, processes, actions, own";

/// User fields are stored as the JSON the API shows; read back with the same strict parser.
pub fn parse_fields(json: &str) -> Result<Vec<FieldDef>> {
    parse_defs(json, false)
}

/// Fields of an own table may be indexed (docs/056); user fields live in JSON, unindexed.
fn parse_defs(json: &str, allow_index: bool) -> Result<Vec<FieldDef>> {
    let list: Vec<Json> = serde_json::from_str(json)?;
    list.into_iter()
        .map(|v| match v {
            Json::Object(map) => FieldDef::from_json(map, allow_index).map_err(anyhow::Error::msg),
            _ => anyhow::bail!("user field is not an object"),
        })
        .collect()
}

type Raw = (Collection, String, String, String, Option<String>);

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
            own: None,
        },
        r.get(6)?,
        r.get(10)?,
        r.get(11)?,
        r.get(12)?,
    ))
}

fn finish((mut c, fields, processes, actions, own): Raw) -> Result<Collection> {
    if let Some(own) = own {
        c.own =
            Some(Own::parse(&own).with_context(|| format!("own fields of collection {}", c.id))?);
    }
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
            "INSERT INTO collections ({COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)"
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
            serde_json::to_string(&c.actions)?,
            c.own.as_ref().map(serde_json::to_string).transpose()?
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

pub fn set_own(conn: &Connection, id: &str, own: &Own) -> Result<()> {
    conn.execute(
        "UPDATE collections SET own = ?2, revision = revision + 1 WHERE id = ?1",
        params![id, serde_json::to_string(own)?],
    )?;
    Ok(())
}

/// Own tables of a workspace, archived ones too: their limit counts them all.
pub fn own_count(conn: &Connection, workspace_id: &str) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM collections WHERE workspace_id = ?1 AND own IS NOT NULL",
        [workspace_id],
        |r| r.get(0),
    )?)
}

/// The collection of the workspace whose schema is `schema_id`; for own tables, whose
/// schema is theirs alone.
pub fn by_schema(
    conn: &Connection,
    workspace_id: &str,
    schema_id: &str,
) -> Result<Option<Collection>> {
    conn.prepare_cached(&format!(
        "SELECT {COLS} FROM collections WHERE workspace_id = ?1 AND schema_id = ?2 ORDER BY id LIMIT 1"
    ))?
    .query_row(params![workspace_id, schema_id], from_row)
    .optional()?
    .map(finish)
    .transpose()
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
