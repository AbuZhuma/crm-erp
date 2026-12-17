//! Positions (docs/013): the tree of the hierarchy. Who sees whose records follows it.
//! Every member may read the tree; changing it needs `positions.manage`.

use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Map, Value as Json};

use super::access::{self, Access, Need};
use super::{check_revision, clean_name, double_option, Caller, Entry, Env, Journal};
use crate::access::atoms::POSITIONS_MANAGE;
use crate::access::Scope;
use crate::db::positions::{self, Position};
use crate::db::{self, new_id};
use crate::error::ApiError;

pub const MAX_POSITIONS: i64 = 1000;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateInput {
    pub name: String,
    pub parent_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateInput {
    pub revision: i64,
    pub name: Option<String>,
    /// `null`: move to the top.
    #[serde(default, deserialize_with = "double_option")]
    pub parent_id: Option<Option<String>>,
}

pub fn list(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
) -> Result<Vec<Position>, ApiError> {
    access::workspace(conn, env, caller, ws, Need::Read)?;
    Ok(positions::list(conn, ws)?)
}

pub fn get(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    id: &str,
) -> Result<Position, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    find(conn, &a, id)
}

fn find(conn: &Connection, a: &Access, id: &str) -> Result<Position, ApiError> {
    positions::get(conn, &a.ws.id, id)?.ok_or_else(|| ApiError::not_found("position"))
}

fn open(conn: &Connection, env: &Env, caller: &Caller, ws: &str) -> Result<Access, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    a.require(POSITIONS_MANAGE, &Scope::Workspace)?;
    Ok(a)
}

fn live_parent(conn: &Connection, a: &Access, parent: Option<&str>) -> Result<(), ApiError> {
    let Some(p) = parent else { return Ok(()) };
    match positions::get(conn, &a.ws.id, p)? {
        Some(x) if x.archived_at.is_none() => Ok(()),
        Some(_) => {
            Err(ApiError::invalid("invalid_parent", "the position is archived").field("parent_id"))
        }
        None => Err(ApiError::invalid("invalid_parent", "no such position").field("parent_id")),
    }
}

fn journal(
    conn: &Connection,
    j: &mut Journal,
    a: &Access,
    id: &str,
    op: &'static str,
    change: (Option<Json>, Option<Json>),
) -> Result<(), ApiError> {
    db::access::bump(conn, &a.ws.id)?;
    j.record(
        conn,
        &a.ws.id,
        &a.member_id,
        Entry {
            entity: "position",
            entity_id: id,
            collection_id: None,
            op,
            before: change.0,
            after: change.1,
        },
    )?;
    Ok(())
}

pub fn create(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws: &str,
    input: CreateInput,
) -> Result<Position, ApiError> {
    let a = open(conn, env, caller, ws)?;
    let name = clean_name(&input.name, "name")?;
    if positions::count(conn, ws)? >= MAX_POSITIONS {
        return Err(ApiError::conflict(
            "limit_reached",
            format!("At most {MAX_POSITIONS} positions in a workspace."),
        ));
    }
    live_parent(conn, &a, input.parent_id.as_deref())?;
    let id = new_id();
    positions::insert(conn, &id, ws, input.parent_id.as_deref(), &name, j.now)?;
    let after = json!({ "name": name, "parent_id": input.parent_id });
    journal(conn, j, &a, &id, "create", (None, Some(after)))?;
    find(conn, &a, &id)
}

pub fn update(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws: &str,
    id: &str,
    input: UpdateInput,
) -> Result<Position, ApiError> {
    let a = open(conn, env, caller, ws)?;
    let old = find(conn, &a, id)?;
    check_revision(old.revision, input.revision)?;
    let name = match &input.name {
        Some(n) => clean_name(n, "name")?,
        None => old.name.clone(),
    };
    let parent = input
        .parent_id
        .clone()
        .unwrap_or_else(|| old.parent_id.clone());
    if parent != old.parent_id {
        live_parent(conn, &a, parent.as_deref())?;
        if let Some(p) = &parent {
            if p == id || positions::ancestors(conn, p)?.iter().any(|x| x == id) {
                return Err(ApiError::invalid(
                    "invalid_parent",
                    "a position cannot move under itself",
                )
                .field("parent_id"));
            }
        }
    }
    let (mut before, mut after) = (Map::new(), Map::new());
    for (key, b, n) in [
        ("name", json!(old.name), json!(name)),
        ("parent_id", json!(old.parent_id), json!(parent)),
    ] {
        if b != n {
            before.insert(key.into(), b);
            after.insert(key.into(), n);
        }
    }
    if after.is_empty() {
        return Ok(old);
    }
    positions::update(conn, id, &name, parent.as_deref())?;
    let change = (Some(Json::Object(before)), Some(Json::Object(after)));
    journal(conn, j, &a, id, "update", change)?;
    find(conn, &a, id)
}

/// Archive a position nobody holds and that has no live positions under it, or restore one.
pub fn set_archived(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws: &str,
    id: &str,
    archive: bool,
) -> Result<Position, ApiError> {
    let a = open(conn, env, caller, ws)?;
    let old = find(conn, &a, id)?;
    match (archive, old.archived_at) {
        (true, Some(_)) => {
            return Err(ApiError::conflict(
                "already_archived",
                "The position is already archived.",
            ))
        }
        (false, None) => {
            return Err(ApiError::conflict(
                "not_archived",
                "The position is not archived.",
            ))
        }
        _ => {}
    }
    if archive && !old.members.is_empty() {
        return Err(ApiError::conflict(
            "position_held",
            "Members hold this position; move them first.",
        )
        .details(json!({ "members": old.members })));
    }
    if archive && positions::live_children(conn, id)? > 0 {
        return Err(ApiError::conflict(
            "position_has_children",
            "Positions under it are still live.",
        ));
    }
    if !archive {
        live_parent(conn, &a, old.parent_id.as_deref())?;
    }
    positions::set_archived(conn, id, archive.then_some(j.now))?;
    journal(
        conn,
        j,
        &a,
        id,
        if archive { "archive" } else { "restore" },
        (None, None),
    )?;
    find(conn, &a, id)
}
