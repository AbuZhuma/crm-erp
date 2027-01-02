//! The change journal (docs/005): every change, in the transaction that makes it.

use anyhow::Result;
use rusqlite::{params, Connection, Row};
use serde::Serialize;
use serde_json::Value as Json;

#[derive(Clone, Debug, Serialize)]
pub struct Change {
    pub seq: i64,
    pub entity: &'static str,
    pub entity_id: String,
    pub collection_id: Option<String>,
    pub op: &'static str,
    pub before: Option<Json>,
    pub after: Option<Json>,
    /// Member ID of who made the change.
    pub actor: String,
    pub via: &'static str,
    pub command_id: Option<String>,
    #[serde(serialize_with = "super::ts::serialize")]
    pub at: i64,
    /// Details beyond before and after: the process step and its comment (docs/021).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meta: Option<Json>,
}

/// Names stored in the journal, mapped back to `'static` for the API types.
fn intern(s: String) -> &'static str {
    const KNOWN: &[&str] = &[
        "workspace",
        "section",
        "collection",
        "record",
        "page",
        "form",
        "create",
        "update",
        "delete",
        "restore",
        "archive",
        "field_add",
        "field_update",
        "field_remove",
        "member",
        "position",
        "role",
        "assignment",
        "grant",
        "visibility_rule",
        "invite",
        "invite_link",
        "revoke_link",
        "join",
        "accept",
        "decline",
        "revoke",
        "remove",
        "leave",
        "transfer",
        "reassign",
        "unlock",
        "transition",
        "process_attach",
        "process_detach",
        "action_attach",
        "action_detach",
        "rule",
        "rule_enable",
        "rule_update",
        "rule_disable",
        "timer",
        "positions",
        "ui",
        "api",
    ];
    KNOWN.iter().copied().find(|k| *k == s).unwrap_or("unknown")
}

pub fn append(conn: &Connection, workspace_id: &str, c: &Change) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO changes (workspace_id, seq, entity, entity_id, collection_id, op, before, after, actor_member_id, via, command_id, at, meta)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
    )?
    .execute(params![
        workspace_id,
        c.seq,
        c.entity,
        c.entity_id,
        c.collection_id,
        c.op,
        c.before.as_ref().map(Json::to_string),
        c.after.as_ref().map(Json::to_string),
        c.actor,
        c.via,
        c.command_id,
        c.at,
        c.meta.as_ref().map(Json::to_string)
    ])?;
    Ok(())
}

const COLS: &str = "seq, entity, entity_id, collection_id, op, before, after, actor_member_id, via, command_id, at, meta";

fn parse_json(s: Option<String>) -> Option<Json> {
    s.and_then(|s| serde_json::from_str(&s).ok())
}

fn from_row(r: &Row) -> rusqlite::Result<Change> {
    Ok(Change {
        seq: r.get(0)?,
        entity: intern(r.get(1)?),
        entity_id: r.get(2)?,
        collection_id: r.get(3)?,
        op: intern(r.get(4)?),
        before: parse_json(r.get(5)?),
        after: parse_json(r.get(6)?),
        actor: r.get(7)?,
        via: intern(r.get(8)?),
        command_id: r.get(9)?,
        at: r.get(10)?,
        meta: parse_json(r.get(11)?),
    })
}

/// Changes after `since`, in order: what a client missed.
pub fn since(conn: &Connection, workspace_id: &str, since: i64, limit: i64) -> Result<Vec<Change>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLS} FROM changes WHERE workspace_id = ?1 AND seq > ?2 ORDER BY seq LIMIT ?3"
    ))?;
    let rows = stmt.query_map(params![workspace_id, since, limit], from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// One change by its number.
pub fn get(conn: &Connection, workspace_id: &str, seq: i64) -> Result<Option<Change>> {
    use rusqlite::OptionalExtension;
    Ok(conn
        .prepare_cached(&format!(
            "SELECT {COLS} FROM changes WHERE workspace_id = ?1 AND seq = ?2"
        ))?
        .query_row(params![workspace_id, seq], from_row)
        .optional()?)
}

/// Everything that happened to one entity, oldest first.
pub fn history(conn: &Connection, workspace_id: &str, entity_id: &str) -> Result<Vec<Change>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLS} FROM changes WHERE entity_id = ?1 AND workspace_id = ?2 ORDER BY seq"
    ))?;
    let rows = stmt.query_map(params![entity_id, workspace_id], from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}
