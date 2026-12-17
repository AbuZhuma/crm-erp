//! Workspace commands: create, rename, archive, restore.

use rusqlite::Connection;
use serde::Deserialize;
use serde_json::json;

use super::access::{self, Need};
use super::{check_revision, clean_name, Caller, Entry, Journal};
use crate::db::workspaces::{self, Workspace};
use crate::db::{members, new_id};
use crate::error::ApiError;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateInput {
    pub name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateInput {
    pub revision: i64,
    pub name: String,
}

fn check_limit(conn: &Connection, caller: &Caller, limit: i64) -> Result<(), ApiError> {
    if workspaces::count_active_owned(conn, &caller.user.public_id)? >= limit {
        return Err(ApiError::conflict(
            "limit_reached",
            format!("At most {limit} active workspaces of your own; archive one first."),
        )
        .details(json!({ "limit": limit })));
    }
    Ok(())
}

fn reread(conn: &Connection, caller: &Caller, id: &str) -> Result<Workspace, ApiError> {
    Ok(access::workspace(conn, caller, id, Need::Read)?.ws)
}

pub fn create(
    conn: &Connection,
    j: &mut Journal,
    caller: &Caller,
    limit: i64,
    input: CreateInput,
) -> Result<Workspace, ApiError> {
    if caller.read_only {
        return Err(ApiError::forbidden(
            "read_only_token",
            "This API token can only read.",
        ));
    }
    if caller.workspaces.is_some() {
        return Err(ApiError::forbidden(
            "token_scope",
            "This API token is limited to some workspaces and cannot create new ones.",
        ));
    }
    let name = clean_name(&input.name, "name")?;
    check_limit(conn, caller, limit)?;
    let ws = Workspace {
        id: new_id(),
        name,
        owner_user_id: caller.user.public_id.clone(),
        revision: 1,
        last_seq: 0,
        created_at: j.now,
        archived_at: None,
    };
    workspaces::insert(conn, &ws)?;
    let member_id = new_id();
    members::insert(conn, &member_id, &ws.id, &caller.user.public_id, j.now)?;
    j.record(
        conn,
        &ws.id,
        &member_id,
        Entry {
            entity: "workspace",
            entity_id: &ws.id,
            collection_id: None,
            op: "create",
            before: None,
            after: Some(json!({ "name": ws.name })),
        },
    )?;
    reread(conn, caller, &ws.id)
}

pub fn rename(
    conn: &Connection,
    j: &mut Journal,
    caller: &Caller,
    id: &str,
    input: UpdateInput,
) -> Result<Workspace, ApiError> {
    let a = access::workspace(conn, caller, id, Need::Write)?;
    check_revision(a.ws.revision, input.revision)?;
    let name = clean_name(&input.name, "name")?;
    if name == a.ws.name {
        return Ok(a.ws);
    }
    workspaces::rename(conn, id, &name)?;
    j.record(
        conn,
        id,
        &a.member_id,
        Entry {
            entity: "workspace",
            entity_id: id,
            collection_id: None,
            op: "update",
            before: Some(json!({ "name": a.ws.name })),
            after: Some(json!({ "name": name })),
        },
    )?;
    reread(conn, caller, id)
}

/// Archive (`archive = true`) or restore. An archived workspace can be read, not changed.
pub fn set_archived(
    conn: &Connection,
    j: &mut Journal,
    caller: &Caller,
    limit: i64,
    id: &str,
    archive: bool,
) -> Result<Workspace, ApiError> {
    let a = access::workspace(
        conn,
        caller,
        id,
        if archive { Need::Write } else { Need::Restore },
    )?;
    if !archive {
        if a.ws.archived_at.is_none() {
            return Err(ApiError::conflict(
                "not_archived",
                "The workspace is not archived.",
            ));
        }
        check_limit(conn, caller, limit)?;
    }
    let at = archive.then_some(j.now);
    workspaces::set_archived(conn, id, at)?;
    j.record(
        conn,
        id,
        &a.member_id,
        Entry {
            entity: "workspace",
            entity_id: id,
            collection_id: None,
            op: if archive { "archive" } else { "restore" },
            before: None,
            after: None,
        },
    )?;
    reread(conn, caller, id)
}
