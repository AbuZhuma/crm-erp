//! Reads. They change nothing, so they skip the pipeline, but pass the same access check.

use rusqlite::Connection;
use serde::Serialize;

use super::access::{self, Need};
use super::{records as record_cmds, Caller};
use crate::db::changes::{self, Change};
use crate::db::collections::{self, Collection};
use crate::db::members::{self, Member};
use crate::db::records::Record;
use crate::db::sections::{self, Section};
use crate::db::workspaces::{self, Workspace};
use crate::error::ApiError;
use crate::packages::Registry;

pub const CHANGES_MAX: i64 = 1000;

pub fn workspaces(conn: &Connection, caller: &Caller) -> Result<Vec<Workspace>, ApiError> {
    let all = workspaces::list_for_user(conn, &caller.user.public_id)?;
    Ok(all
        .into_iter()
        .filter(|w| w.owner_user_id == caller.user.public_id)
        .filter(|w| {
            caller
                .workspaces
                .as_ref()
                .is_none_or(|list| list.contains(&w.id))
        })
        .collect())
}

pub fn workspace(conn: &Connection, caller: &Caller, id: &str) -> Result<Workspace, ApiError> {
    Ok(access::workspace(conn, caller, id, Need::Read)?.ws)
}

pub fn members(conn: &Connection, caller: &Caller, ws: &str) -> Result<Vec<Member>, ApiError> {
    access::workspace(conn, caller, ws, Need::Read)?;
    Ok(members::list(conn, ws)?)
}

pub fn sections(conn: &Connection, caller: &Caller, ws: &str) -> Result<Vec<Section>, ApiError> {
    access::workspace(conn, caller, ws, Need::Read)?;
    Ok(sections::list(conn, ws)?)
}

pub fn section(
    conn: &Connection,
    caller: &Caller,
    ws: &str,
    id: &str,
) -> Result<Section, ApiError> {
    access::workspace(conn, caller, ws, Need::Read)?;
    super::sections::find(conn, ws, id)
}

pub fn collections(
    conn: &Connection,
    caller: &Caller,
    ws: &str,
) -> Result<Vec<Collection>, ApiError> {
    access::workspace(conn, caller, ws, Need::Read)?;
    Ok(collections::list(conn, ws)?)
}

pub fn collection(
    conn: &Connection,
    caller: &Caller,
    ws: &str,
    id: &str,
) -> Result<Collection, ApiError> {
    access::workspace(conn, caller, ws, Need::Read)?;
    super::collections::find(conn, ws, id)
}

pub fn record(
    conn: &Connection,
    caller: &Caller,
    reg: &Registry,
    ws: &str,
    id: &str,
) -> Result<Record, ApiError> {
    access::workspace(conn, caller, ws, Need::Read)?;
    Ok(record_cmds::find(conn, reg, ws, id)?.1)
}

pub fn history(
    conn: &Connection,
    caller: &Caller,
    reg: &Registry,
    ws: &str,
    id: &str,
) -> Result<Vec<Change>, ApiError> {
    access::workspace(conn, caller, ws, Need::Read)?;
    record_cmds::find(conn, reg, ws, id)?;
    Ok(changes::history(conn, ws, id)?)
}

#[derive(Serialize)]
pub struct ChangesPage {
    pub items: Vec<Change>,
    /// The workspace's latest number: when `items` ends below it, ask again.
    pub last_seq: i64,
}

pub fn changes_since(
    conn: &Connection,
    caller: &Caller,
    ws: &str,
    since: i64,
    limit: Option<i64>,
) -> Result<ChangesPage, ApiError> {
    let a = access::workspace(conn, caller, ws, Need::Read)?;
    let limit = limit.unwrap_or(CHANGES_MAX).clamp(1, CHANGES_MAX);
    Ok(ChangesPage {
        items: changes::since(conn, ws, since, limit)?,
        last_seq: a.ws.last_seq,
    })
}
