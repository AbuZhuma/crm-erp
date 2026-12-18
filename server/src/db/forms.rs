//! Own forms of collections: a layout of the collection's fields in groups, made by
//! people in a section. Not details: they are in no catalog and no wiki (docs/004).

use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;

use crate::views::Group;

#[derive(Clone, Debug, Serialize)]
pub struct Form {
    pub id: String,
    #[serde(skip)]
    pub workspace_id: String,
    pub collection_id: String,
    pub name: String,
    pub groups: Vec<Group>,
    pub revision: i64,
    #[serde(serialize_with = "super::ts::serialize")]
    pub created_at: i64,
    #[serde(serialize_with = "super::ts::option")]
    pub archived_at: Option<i64>,
}

const COLS: &str =
    "id, workspace_id, collection_id, name, layout, revision, created_at, archived_at";

fn from_row(r: &Row) -> rusqlite::Result<(Form, String)> {
    Ok((
        Form {
            id: r.get(0)?,
            workspace_id: r.get(1)?,
            collection_id: r.get(2)?,
            name: r.get(3)?,
            groups: Vec::new(),
            revision: r.get(5)?,
            created_at: r.get(6)?,
            archived_at: r.get(7)?,
        },
        r.get(4)?,
    ))
}

fn finish((mut f, layout): (Form, String)) -> Result<Form> {
    f.groups = serde_json::from_str(&layout).with_context(|| format!("layout of form {}", f.id))?;
    Ok(f)
}

pub fn insert(conn: &Connection, f: &Form) -> Result<()> {
    conn.execute(
        &format!("INSERT INTO forms ({COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"),
        params![
            f.id,
            f.workspace_id,
            f.collection_id,
            f.name,
            serde_json::to_string(&f.groups)?,
            f.revision,
            f.created_at,
            f.archived_at
        ],
    )?;
    Ok(())
}

pub fn get(conn: &Connection, workspace_id: &str, id: &str) -> Result<Option<Form>> {
    conn.prepare_cached(&format!(
        "SELECT {COLS} FROM forms WHERE id = ?1 AND workspace_id = ?2"
    ))?
    .query_row(params![id, workspace_id], from_row)
    .optional()?
    .map(finish)
    .transpose()
}

/// Forms of a collection, oldest first, archived ones too.
pub fn of_collection(conn: &Connection, collection_id: &str) -> Result<Vec<Form>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLS} FROM forms WHERE collection_id = ?1 ORDER BY created_at, id"
    ))?;
    let rows = stmt
        .query_map([collection_id], from_row)?
        .collect::<Result<Vec<_>, _>>()?;
    rows.into_iter().map(finish).collect()
}

/// Every form of a workspace.
pub fn list(conn: &Connection, workspace_id: &str) -> Result<Vec<Form>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLS} FROM forms WHERE workspace_id = ?1 ORDER BY collection_id, created_at, id"
    ))?;
    let rows = stmt
        .query_map([workspace_id], from_row)?
        .collect::<Result<Vec<_>, _>>()?;
    rows.into_iter().map(finish).collect()
}

pub fn update(conn: &Connection, id: &str, name: &str, groups: &[Group]) -> Result<()> {
    conn.execute(
        "UPDATE forms SET name = ?2, layout = ?3, revision = revision + 1 WHERE id = ?1",
        params![id, name, serde_json::to_string(groups)?],
    )?;
    Ok(())
}

pub fn set_archived(conn: &Connection, id: &str, at: Option<i64>) -> Result<()> {
    conn.execute(
        "UPDATE forms SET archived_at = ?2, revision = revision + 1 WHERE id = ?1",
        params![id, at],
    )?;
    Ok(())
}
