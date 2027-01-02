//! Members (docs/013): invitations and their answers, positions, removing, leaving.
//!
//! An invitation makes an `invited` member; the workspace appears for that user only
//! after they accept. Someone who leaves or is removed hands their records to another
//! member in the same transaction, and loses their positions and personal grants.

use rusqlite::Connection;
use serde::Deserialize;
use serde_json::json;

use super::access::{self, read_only, Access, Need};
use super::{check_revision, Caller, Entry, Env, Journal};
use crate::access::atoms::{ACCESS_MANAGE, MEMBERS_INVITE, MEMBERS_MANAGE};
use crate::access::Scope;
use crate::db::grants::{self, Assignment};
use crate::db::members::{self, Member};
use crate::db::users;
use crate::db::{self, new_id, positions, roles};
use crate::error::ApiError;

pub use super::invite_links::join;
pub use super::leaving::{leave, remove, LeaveInput};

/// Active members and open invitations together.
pub const MAX_MEMBERS: i64 = 1000;
pub const MAX_PENDING: i64 = 100;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InviteInput {
    /// Login or user ID of an account of this server.
    pub user: String,
    /// Positions to hold once they accept (needs `members.manage`).
    #[serde(default)]
    pub positions: Vec<String>,
    /// Roles on the whole workspace (needs `access.manage`).
    #[serde(default)]
    pub roles: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateInput {
    pub revision: i64,
    pub positions: Vec<String>,
}

pub(super) fn find(conn: &Connection, a: &Access, id: &str) -> Result<Member, ApiError> {
    members::get(conn, &a.ws.id, id, db::now_ms())?.ok_or_else(|| ApiError::not_found("member"))
}

pub(super) fn check_positions(
    conn: &Connection,
    ws: &str,
    list: &[String],
) -> Result<Vec<String>, ApiError> {
    let mut out = Vec::new();
    for p in list {
        let live = positions::get(conn, ws, p)?.is_some_and(|x| x.archived_at.is_none());
        if !live {
            return Err(
                ApiError::invalid("invalid_position", format!("no live position `{p}`"))
                    .field("positions"),
            );
        }
        if !out.contains(p) {
            out.push(p.clone());
        }
    }
    out.sort();
    Ok(out)
}

/// A role a workspace can give: from a package, or its own and not archived.
pub fn check_role(conn: &Connection, env: &Env, ws: &str, role: &str) -> Result<(), ApiError> {
    let ok = env.reg.roles.contains_key(role)
        || roles::get(conn, ws, role)?.is_some_and(|r| r.archived_at.is_none());
    if ok {
        Ok(())
    } else {
        Err(ApiError::invalid(
            "invalid_role",
            format!("no role `{role}`"),
        ))
    }
}

/// May invite, and give these positions and roles on joining.
pub(super) fn may_invite(
    a: &Access,
    positions: &[String],
    roles: &[String],
) -> Result<(), ApiError> {
    a.require(MEMBERS_INVITE, &Scope::Workspace)?;
    if !positions.is_empty() {
        a.require(MEMBERS_MANAGE, &Scope::Workspace)?;
    }
    if !roles.is_empty() {
        a.require(ACCESS_MANAGE, &Scope::Workspace)?;
    }
    Ok(())
}

/// No more members and open invitations than the limits allow.
pub(super) fn check_room(conn: &Connection, ws_id: &str, now: i64) -> Result<(), ApiError> {
    let (active, pending) = members::count_taken(conn, ws_id, now)?;
    let links = db::auth_links::open_invite_count(conn, ws_id, now)?;
    if active + pending + links >= MAX_MEMBERS || pending + links >= MAX_PENDING {
        return Err(ApiError::conflict(
            "limit_reached",
            format!("At most {MAX_MEMBERS} members and {MAX_PENDING} open invitations."),
        ));
    }
    Ok(())
}

/// Roles on the whole workspace for a member.
pub(super) fn give_roles(
    conn: &Connection,
    ws_id: &str,
    member_id: &str,
    roles: &[String],
    now: i64,
) -> Result<(), ApiError> {
    for role in roles {
        let given = Assignment {
            id: new_id(),
            role: role.clone(),
            subject: format!("member:{member_id}"),
            scope: "workspace".into(),
            created_at: now,
        };
        grants::insert_assignment(conn, ws_id, &given)?;
    }
    Ok(())
}

/// Invite an account of this server by its login or ID (docs/051). It is looked up only
/// for callers who may invite, so the method cannot be used to probe for accounts.
pub fn invite(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
    input: InviteInput,
) -> Result<Member, ApiError> {
    let a = access::workspace(conn, env, caller, ws_id, Need::Write)?;
    may_invite(&a, &input.positions, &input.roles)?;
    let now = j.now;
    let who = users::find(conn, &input.user)?.ok_or_else(|| {
        ApiError::invalid("unknown_user", "No account with this login or ID.").field("user")
    })?;
    if let Some(m) = members::find_by_user(conn, ws_id, &who.public_id, now)? {
        if m.is("active") || m.is("invited") {
            let code = if m.is("active") {
                "already_member"
            } else {
                "already_invited"
            };
            return Err(ApiError::conflict(
                code,
                format!("{} is already {}.", who.username, m.status),
            )
            .details(json!({ "member": m.id })));
        }
    }
    check_room(conn, ws_id, now)?;
    let positions = check_positions(conn, ws_id, &input.positions)?;
    for r in &input.roles {
        check_role(conn, env, ws_id, r).map_err(|e| e.field("roles"))?;
    }
    let id = members::invite(conn, &new_id(), ws_id, &who.public_id, &a.member_id, now)?;
    members::set_positions(conn, &id, &positions)?;
    give_roles(conn, ws_id, &id, &input.roles, now)?;
    db::access::bump(conn, ws_id)?;
    j.record(
        conn,
        ws_id,
        &a.member_id,
        Entry {
            entity: "member",
            entity_id: &id,
            collection_id: None,
            op: "invite",
            before: None,
            after: Some(
                json!({ "user": who.public_id, "positions": positions, "roles": input.roles }),
            ),
        },
    )?;
    find(conn, &a, &id)
}

/// Take back an invitation that is not answered yet.
pub fn revoke(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
    id: &str,
) -> Result<Member, ApiError> {
    let a = access::workspace(conn, env, caller, ws_id, Need::Write)?;
    a.require(MEMBERS_INVITE, &Scope::Workspace)?;
    let m = find(conn, &a, id)?;
    if !m.is("invited") && !m.is("expired") {
        return Err(ApiError::conflict(
            "not_invited",
            "There is no open invitation.",
        ));
    }
    members::set_status(conn, id, "revoked", j.now)?;
    db::access::bump(conn, ws_id)?;
    j.record(
        conn,
        ws_id,
        &a.member_id,
        Entry {
            entity: "member",
            entity_id: id,
            collection_id: None,
            op: "revoke",
            before: Some(json!({ "status": m.status })),
            after: Some(json!({ "status": "revoked" })),
        },
    )?;
    find(conn, &a, id)
}

/// Accept or decline an invitation, by its member ID. Only its addressee can.
pub fn answer(
    conn: &Connection,
    j: &mut Journal,
    caller: &Caller,
    id: &str,
    accept: bool,
) -> Result<Member, ApiError> {
    if caller.read_only {
        return Err(read_only());
    }
    let missing = || ApiError::not_found("invitation");
    let (ws_id, m) =
        members::find_for_user(conn, id, &caller.user.public_id, j.now)?.ok_or_else(missing)?;
    if caller
        .workspaces
        .as_ref()
        .is_some_and(|w| !w.contains(&ws_id))
    {
        return Err(missing());
    }
    match m.status.as_str() {
        "invited" => {}
        "expired" => return Err(ApiError::conflict("expired", "The invitation has expired.")),
        _ => return Err(missing()),
    }
    let ws = db::workspaces::get(conn, &ws_id)?.ok_or_else(missing)?;
    if accept && ws.archived_at.is_some() {
        return Err(ApiError::conflict("archived", "The workspace is archived."));
    }
    let status = if accept { "active" } else { "declined" };
    members::set_status(conn, id, status, j.now)?;
    db::access::bump(conn, &ws_id)?;
    j.record(
        conn,
        &ws_id,
        id,
        Entry {
            entity: "member",
            entity_id: id,
            collection_id: None,
            op: if accept { "accept" } else { "decline" },
            before: Some(json!({ "status": "invited" })),
            after: Some(json!({ "status": status })),
        },
    )?;
    members::get(conn, &ws_id, id, j.now)?.ok_or_else(missing)
}

/// Set the positions a member holds.
pub fn update(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
    id: &str,
    input: UpdateInput,
) -> Result<Member, ApiError> {
    let a = access::workspace(conn, env, caller, ws_id, Need::Write)?;
    a.require(MEMBERS_MANAGE, &Scope::Workspace)?;
    let m = find(conn, &a, id)?;
    check_revision(m.revision, input.revision)?;
    if !m.is("active") && !m.is("invited") {
        return Err(ApiError::conflict("not_member", "Not a member any more."));
    }
    let positions = check_positions(conn, ws_id, &input.positions)?;
    if positions == m.positions {
        return Ok(m);
    }
    members::set_positions(conn, id, &positions)?;
    db::access::bump(conn, ws_id)?;
    j.record(
        conn,
        ws_id,
        &a.member_id,
        Entry {
            entity: "member",
            entity_id: id,
            collection_id: None,
            op: "positions",
            before: Some(json!({ "positions": m.positions })),
            after: Some(json!({ "positions": positions })),
        },
    )?;
    find(conn, &a, id)
}
