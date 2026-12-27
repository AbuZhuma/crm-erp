//! Workspace commands: create, rename, archive, restore, delete, hand over to another
//! member.

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::access::{self, read_only, Need};
use super::{check_revision, clean_name, Caller, Entry, Env, Journal};
use crate::access::atoms::WORKSPACE_CONFIGURE;
use crate::access::Scope;
use crate::db::workspaces::{self, Workspace};
use crate::db::{members, new_id, now_ms, workspace_delete};
use crate::error::ApiError;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateInput {
    pub name: String,
    /// A workspace template (docs/023) whose sections the workspace starts with.
    #[serde(default)]
    pub template: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateInput {
    pub revision: i64,
    pub name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransferInput {
    /// The member who becomes the owner.
    pub member: String,
}

pub(super) fn check_limit(conn: &Connection, user_id: &str, limit: i64) -> Result<(), ApiError> {
    if workspaces::count_active_owned(conn, user_id)? >= limit {
        return Err(ApiError::conflict(
            "limit_reached",
            format!("At most {limit} active workspaces of one's own; archive one first."),
        )
        .details(json!({ "limit": limit })));
    }
    Ok(())
}

fn reread(conn: &Connection, id: &str) -> Result<Workspace, ApiError> {
    workspaces::get(conn, id)?.ok_or_else(|| ApiError::not_found("workspace"))
}

pub fn create(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    input: CreateInput,
) -> Result<Workspace, ApiError> {
    if caller.read_only {
        return Err(read_only());
    }
    if caller.workspaces.is_some() {
        return Err(ApiError::forbidden(
            "token_scope",
            "This API token is limited to some workspaces and cannot create new ones.",
        ));
    }
    let name = clean_name(&input.name, "name")?;
    if let Some(t) = &input.template {
        super::spaces::known(env, t)?;
    }
    check_limit(conn, &caller.user.public_id, env.max_own_workspaces)?;
    let ws = Workspace {
        id: new_id(),
        name,
        owner_user_id: caller.user.public_id.clone(),
        revision: 1,
        last_seq: 0,
        created_at: j.now,
        archived_at: None,
        access_version: 0,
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
    if let Some(template) = input.template {
        let input = super::spaces::Input { template };
        super::spaces::apply(conn, j, env, caller, &ws.id, input)?;
    }
    reread(conn, &ws.id)
}

pub fn rename(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    id: &str,
    input: UpdateInput,
) -> Result<Workspace, ApiError> {
    let a = access::workspace(conn, env, caller, id, Need::Write)?;
    a.require(WORKSPACE_CONFIGURE, &Scope::Workspace)?;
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
    reread(conn, id)
}

/// Archive (`archive = true`) or restore. An archived workspace can be read, not changed.
pub fn set_archived(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    id: &str,
    archive: bool,
) -> Result<Workspace, ApiError> {
    let need = if archive { Need::Write } else { Need::Restore };
    let a = access::workspace(conn, env, caller, id, need)?;
    a.require(WORKSPACE_CONFIGURE, &Scope::Workspace)?;
    if !archive {
        if a.ws.archived_at.is_none() {
            return Err(ApiError::conflict(
                "not_archived",
                "The workspace is not archived.",
            ));
        }
        check_limit(conn, &a.ws.owner_user_id, env.max_own_workspaces)?;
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
    reread(conn, id)
}

#[derive(Serialize)]
pub struct Deleted {
    pub id: String,
    pub deleted: bool,
}

/// Delete the workspace for good (docs/060): only its owner, in one click, archived or
/// not. Nothing stays to journal it in, so the server log keeps who and when; the files
/// on disk go once this commits (`Store::workspace_dir`).
pub fn delete(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    id: &str,
) -> Result<Deleted, ApiError> {
    let a = access::workspace(conn, env, caller, id, Need::Restore)?;
    if !a.owner() {
        return Err(ApiError::forbidden(
            "owner_only",
            "Only the owner can delete the workspace.",
        ));
    }
    workspace_delete::delete(conn, id)?;
    tracing::info!(
        workspace = id,
        name = %a.ws.name,
        user = %caller.user.public_id,
        "workspace deleted"
    );
    Ok(Deleted {
        id: id.to_string(),
        deleted: true,
    })
}

/// Hand the workspace to another active member. Only the owner can, and the new owner's
/// limit of own workspaces applies.
pub fn transfer(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    id: &str,
    input: TransferInput,
) -> Result<Workspace, ApiError> {
    let a = access::workspace(conn, env, caller, id, Need::Write)?;
    if !a.owner() {
        return Err(ApiError::forbidden(
            "owner_only",
            "Only the owner can hand the workspace over.",
        ));
    }
    let to = members::get(conn, id, &input.member, now_ms())?
        .filter(|m| m.is("active"))
        .ok_or_else(|| {
            ApiError::invalid("invalid_member", "not an active member").field("member")
        })?;
    if to.id == a.member_id {
        return Err(ApiError::invalid("invalid_member", "you already own it").field("member"));
    }
    check_limit(conn, &to.user.public_id, env.max_own_workspaces)?;
    workspaces::set_owner(conn, id, &to.user.public_id)?;
    crate::db::access::bump(conn, id)?;
    j.record(
        conn,
        id,
        &a.member_id,
        Entry {
            entity: "workspace",
            entity_id: id,
            collection_id: None,
            op: "transfer",
            before: Some(json!({ "owner": a.ws.owner_user_id })),
            after: Some(json!({ "owner": to.user.public_id })),
        },
    )?;
    reread(conn, id)
}
