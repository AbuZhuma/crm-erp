//! Rules turned on in sections (docs/021), their last runs, and the mark of the rule
//! runner in each workspace's journal.

use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;
use serde_json::Value as Json;
use std::collections::BTreeMap;

use crate::packages::own_logic::OwnDef;
use crate::process::rule::Rule;

/// How many runs of a rule are kept.
const RUNS_KEPT: i64 = 100;

#[derive(Clone, Debug, Serialize)]
pub struct RuleRow {
    pub id: String,
    #[serde(skip)]
    pub workspace_id: String,
    pub section_id: String,
    pub rule: String,
    /// Target key → collection ID.
    pub targets: BTreeMap<String, String>,
    pub timezone: String,
    pub enabled: bool,
    /// Member ID: the rule acts as this member.
    pub enabled_by: String,
    #[serde(serialize_with = "super::ts::serialize")]
    pub enabled_at: i64,
    #[serde(skip)]
    pub start_seq: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stopped: Option<Json>,
    pub revision: i64,
    #[serde(serialize_with = "super::ts::serialize")]
    pub created_at: i64,
    /// An own rule (docs/058): its definition lives in its row.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub def: Option<OwnDef<Rule>>,
}

const COLS: &str = "id, workspace_id, section_id, rule, targets, timezone, enabled, enabled_by, enabled_at, start_seq, stopped, revision, created_at, def";

type Raw = (RuleRow, String, Option<String>, Option<String>);

fn from_row(r: &Row) -> rusqlite::Result<Raw> {
    Ok((
        RuleRow {
            id: r.get(0)?,
            workspace_id: r.get(1)?,
            section_id: r.get(2)?,
            rule: r.get(3)?,
            targets: BTreeMap::new(),
            timezone: r.get(5)?,
            enabled: r.get::<_, i64>(6)? == 1,
            enabled_by: r.get(7)?,
            enabled_at: r.get(8)?,
            start_seq: r.get(9)?,
            stopped: None,
            revision: r.get(11)?,
            created_at: r.get(12)?,
            def: None,
        },
        r.get(4)?,
        r.get(10)?,
        r.get(13)?,
    ))
}

fn finish((mut row, targets, stopped, def): Raw) -> Result<RuleRow> {
    row.def = def
        .map(|d| serde_json::from_str(&d))
        .transpose()
        .with_context(|| format!("definition of rule {}", row.id))?;
    row.targets =
        serde_json::from_str(&targets).with_context(|| format!("targets of rule {}", row.id))?;
    row.stopped = stopped.map(|s| serde_json::from_str(&s)).transpose()?;
    Ok(row)
}

fn query(conn: &Connection, filter: &str, args: impl rusqlite::Params) -> Result<Vec<RuleRow>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLS} FROM rules WHERE {filter} ORDER BY created_at, id"
    ))?;
    let rows = stmt.query_map(args, from_row)?;
    rows.map(|r| finish(r?)).collect()
}

pub fn list(conn: &Connection, workspace_id: &str) -> Result<Vec<RuleRow>> {
    query(conn, "workspace_id = ?1", [workspace_id])
}

/// Rules that are on, of the workspace.
pub fn enabled(conn: &Connection, workspace_id: &str) -> Result<Vec<RuleRow>> {
    query(conn, "workspace_id = ?1 AND enabled = 1", [workspace_id])
}

pub fn get(conn: &Connection, id: &str) -> Result<Option<RuleRow>> {
    conn.prepare_cached(&format!("SELECT {COLS} FROM rules WHERE id = ?1"))?
        .query_row([id], from_row)
        .optional()?
        .map(finish)
        .transpose()
}

pub fn find(conn: &Connection, section_id: &str, rule: &str) -> Result<Option<RuleRow>> {
    conn.prepare_cached(&format!(
        "SELECT {COLS} FROM rules WHERE section_id = ?1 AND rule = ?2"
    ))?
    .query_row([section_id, rule], from_row)
    .optional()?
    .map(finish)
    .transpose()
}

pub fn insert(conn: &Connection, r: &RuleRow) -> Result<()> {
    conn.prepare_cached(&format!("INSERT INTO rules ({COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)"))?
        .execute(params![
            r.id,
            r.workspace_id,
            r.section_id,
            r.rule,
            serde_json::to_string(&r.targets)?,
            r.timezone,
            i64::from(r.enabled),
            r.enabled_by,
            r.enabled_at,
            r.start_seq,
            r.stopped.as_ref().map(Json::to_string),
            r.revision,
            r.created_at,
            r.def.as_ref().map(serde_json::to_string).transpose()?
        ])?;
    Ok(())
}

/// Write every changeable column of the row; the revision goes up by one.
pub fn save(conn: &Connection, r: &RuleRow) -> Result<()> {
    conn.prepare_cached(
        "UPDATE rules SET targets = ?2, timezone = ?3, enabled = ?4, enabled_by = ?5, enabled_at = ?6,
                          start_seq = ?7, stopped = ?8, def = ?9, revision = revision + 1
         WHERE id = ?1",
    )?
    .execute(params![
        r.id,
        serde_json::to_string(&r.targets)?,
        r.timezone,
        i64::from(r.enabled),
        r.enabled_by,
        r.enabled_at,
        r.start_seq,
        r.stopped.as_ref().map(Json::to_string),
        r.def.as_ref().map(serde_json::to_string).transpose()?
    ])?;
    Ok(())
}

/// An own rule goes (docs/058), with its runs.
pub fn delete(conn: &Connection, id: &str) -> Result<()> {
    conn.prepare_cached("DELETE FROM rule_runs WHERE rule_id = ?1")?
        .execute([id])?;
    conn.prepare_cached("DELETE FROM rules WHERE id = ?1")?
        .execute([id])?;
    Ok(())
}

#[derive(Clone, Debug, Serialize)]
pub struct Run {
    pub id: i64,
    #[serde(serialize_with = "super::ts::serialize")]
    pub at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cause_seq: Option<i64>,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    pub made: Vec<i64>,
}

pub struct NewRun<'a> {
    pub rule_id: &'a str,
    pub at: i64,
    pub cause_seq: Option<i64>,
    pub status: &'a str,
    pub code: Option<&'a str>,
    pub message: Option<&'a str>,
    pub made: &'a [i64],
}

/// Remember a run; only the last ones are kept.
pub fn add_run(conn: &Connection, r: &NewRun) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO rule_runs (rule_id, at, cause_seq, status, code, message, made) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?
    .execute(params![r.rule_id, r.at, r.cause_seq, r.status, r.code, r.message, serde_json::to_string(r.made)?])?;
    conn.prepare_cached(
        "DELETE FROM rule_runs WHERE rule_id = ?1 AND id <= (
             SELECT id FROM rule_runs WHERE rule_id = ?1 ORDER BY id DESC LIMIT 1 OFFSET ?2)",
    )?
    .execute(params![r.rule_id, RUNS_KEPT])?;
    Ok(())
}

/// The last runs, newest first.
pub fn runs(conn: &Connection, rule_id: &str) -> Result<Vec<Run>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, at, cause_seq, status, code, message, made FROM rule_runs WHERE rule_id = ?1 ORDER BY id DESC",
    )?;
    let rows = stmt.query_map([rule_id], |r| {
        Ok((
            Run {
                id: r.get(0)?,
                at: r.get(1)?,
                cause_seq: r.get(2)?,
                status: r.get(3)?,
                code: r.get(4)?,
                message: r.get(5)?,
                made: Vec::new(),
            },
            r.get::<_, String>(6)?,
        ))
    })?;
    rows.map(|r| {
        let (mut run, made) = r?;
        run.made = serde_json::from_str(&made)?;
        Ok(run)
    })
    .collect()
}

/// How far the runner has read the workspace's journal, and how far the journal goes.
pub fn marks(conn: &Connection, workspace_id: &str) -> Result<(i64, i64)> {
    Ok(conn
        .prepare_cached("SELECT rules_seq, last_seq FROM workspaces WHERE id = ?1")?
        .query_row([workspace_id], |r| Ok((r.get(0)?, r.get(1)?)))?)
}

pub fn set_mark(conn: &Connection, workspace_id: &str, seq: i64) -> Result<()> {
    conn.prepare_cached("UPDATE workspaces SET rules_seq = ?2 WHERE id = ?1")?
        .execute(params![workspace_id, seq])?;
    Ok(())
}

/// Workspaces whose journal went past the runner's mark and that have rules on: after a
/// restart, they are read up first.
pub fn behind(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare_cached(
        "SELECT w.id FROM workspaces w
         WHERE w.rules_seq < w.last_seq AND EXISTS (SELECT 1 FROM rules r WHERE r.workspace_id = w.id AND r.enabled = 1)",
    )?;
    let rows = stmt.query_map([], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}
