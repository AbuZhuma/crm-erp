//! Pages of sections: tabs with blocks, each block a view over a collection of the
//! section. Blocks are stored as JSON; the commands check them before writing.

use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;

use crate::views::PageBlock;

#[derive(Clone, Debug, Serialize)]
pub struct Page {
    pub id: String,
    #[serde(skip)]
    pub workspace_id: String,
    pub section_id: String,
    pub name: String,
    pub position: i64,
    pub blocks: Vec<PageBlock>,
    pub revision: i64,
    #[serde(serialize_with = "super::ts::serialize")]
    pub created_at: i64,
    #[serde(serialize_with = "super::ts::option")]
    pub archived_at: Option<i64>,
}

const COLS: &str =
    "id, workspace_id, section_id, name, position, blocks, revision, created_at, archived_at";

fn from_row(r: &Row) -> rusqlite::Result<(Page, String)> {
    Ok((
        Page {
            id: r.get(0)?,
            workspace_id: r.get(1)?,
            section_id: r.get(2)?,
            name: r.get(3)?,
            position: r.get(4)?,
            blocks: Vec::new(),
            revision: r.get(6)?,
            created_at: r.get(7)?,
            archived_at: r.get(8)?,
        },
        r.get(5)?,
    ))
}

fn finish((mut p, blocks): (Page, String)) -> Result<Page> {
    p.blocks = serde_json::from_str(&blocks).with_context(|| format!("blocks of page {}", p.id))?;
    Ok(p)
}

pub fn insert(conn: &Connection, p: &Page) -> Result<()> {
    conn.execute(
        &format!("INSERT INTO pages ({COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)"),
        params![
            p.id,
            p.workspace_id,
            p.section_id,
            p.name,
            p.position,
            serde_json::to_string(&p.blocks)?,
            p.revision,
            p.created_at,
            p.archived_at
        ],
    )?;
    Ok(())
}

pub fn get(conn: &Connection, workspace_id: &str, id: &str) -> Result<Option<Page>> {
    conn.prepare_cached(&format!(
        "SELECT {COLS} FROM pages WHERE id = ?1 AND workspace_id = ?2"
    ))?
    .query_row(params![id, workspace_id], from_row)
    .optional()?
    .map(finish)
    .transpose()
}

/// Pages of a section in order, archived ones too.
pub fn in_section(conn: &Connection, section_id: &str) -> Result<Vec<Page>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLS} FROM pages WHERE section_id = ?1 ORDER BY position, id"
    ))?;
    let rows = stmt
        .query_map([section_id], from_row)?
        .collect::<Result<Vec<_>, _>>()?;
    rows.into_iter().map(finish).collect()
}

/// Every page of a workspace, by section and position.
pub fn list(conn: &Connection, workspace_id: &str) -> Result<Vec<Page>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLS} FROM pages WHERE workspace_id = ?1 ORDER BY section_id, position, id"
    ))?;
    let rows = stmt
        .query_map([workspace_id], from_row)?
        .collect::<Result<Vec<_>, _>>()?;
    rows.into_iter().map(finish).collect()
}

pub fn ids_in_section(conn: &Connection, section_id: &str) -> Result<Vec<String>> {
    let mut stmt =
        conn.prepare_cached("SELECT id FROM pages WHERE section_id = ?1 ORDER BY position, id")?;
    let rows = stmt.query_map([section_id], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn set_positions(conn: &Connection, ids: &[String]) -> Result<()> {
    let mut stmt =
        conn.prepare_cached("UPDATE pages SET position = ?2 WHERE id = ?1 AND position != ?2")?;
    for (i, id) in ids.iter().enumerate() {
        stmt.execute(params![id, i as i64])?;
    }
    Ok(())
}

pub fn update(conn: &Connection, id: &str, name: &str, blocks: &[PageBlock]) -> Result<()> {
    conn.execute(
        "UPDATE pages SET name = ?2, blocks = ?3, revision = revision + 1 WHERE id = ?1",
        params![id, name, serde_json::to_string(blocks)?],
    )?;
    Ok(())
}

pub fn set_archived(conn: &Connection, id: &str, at: Option<i64>) -> Result<()> {
    conn.execute(
        "UPDATE pages SET archived_at = ?2, revision = revision + 1 WHERE id = ?1",
        params![id, at],
    )?;
    Ok(())
}
