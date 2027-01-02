//! Invitation links (docs/051): for someone without an account, or whose login is not
//! known. A link is used once, within 7 days, unless revoked; the roles and positions
//! are chosen when it is made and given on joining.

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::access::{self, read_only, Need};
use super::members::{check_positions, check_role, check_room, give_roles, may_invite};
use super::{Caller, Entry, Env, Journal};
use crate::auth::links;
use crate::db::auth_links::{self, Link, NewLink, INVITE};
use crate::db::members::{self, Member};
use crate::db::{self, new_id, positions, roles};
use crate::error::ApiError;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateInput {
    #[serde(default)]
    pub positions: Vec<String>,
    #[serde(default)]
    pub roles: Vec<String>,
}

/// A link just made: the only time its address is shown.
#[derive(Serialize)]
pub struct Created {
    #[serde(flatten)]
    pub link: Link,
    pub url: String,
}

pub fn create(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
    input: CreateInput,
    public_url: &str,
) -> Result<Created, ApiError> {
    let a = access::workspace(conn, env, caller, ws_id, Need::Write)?;
    may_invite(&a, &input.positions, &input.roles)?;
    let now = j.now;
    check_room(conn, ws_id, now)?;
    let positions = check_positions(conn, ws_id, &input.positions)?;
    let mut roles = input.roles.clone();
    roles.sort();
    roles.dedup();
    for r in &roles {
        check_role(conn, env, ws_id, r).map_err(|e| e.field("roles"))?;
    }
    let (code, hash) = links::new_code();
    let id = new_id();
    auth_links::insert(
        conn,
        &NewLink {
            id: &id,
            code_hash: &hash,
            kind: INVITE,
            user_id: None,
            workspace_id: Some(ws_id),
            roles: &roles,
            positions: &positions,
            created_by: Some(&caller.user.public_id),
            now,
            expires_at: now + links::INVITE_MS,
        },
    )?;
    j.record(
        conn,
        ws_id,
        &a.member_id,
        Entry {
            entity: "member",
            entity_id: &id,
            collection_id: None,
            op: "invite_link",
            before: None,
            after: Some(json!({ "positions": positions, "roles": roles })),
        },
    )?;
    let link = auth_links::open_invites(conn, ws_id, now)?
        .into_iter()
        .find(|l| l.id == id)
        .ok_or_else(|| ApiError::internal(anyhow::anyhow!("invite link {id} is gone")))?;
    Ok(Created {
        link,
        url: links::join_url(public_url, &code),
    })
}

/// Open links of the workspace, without their addresses.
pub fn list(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
) -> Result<Vec<Link>, ApiError> {
    let a = access::workspace(conn, env, caller, ws_id, Need::Read)?;
    may_invite(&a, &[], &[])?;
    Ok(auth_links::open_invites(conn, ws_id, db::now_ms())?)
}

pub fn revoke(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
    id: &str,
) -> Result<serde_json::Value, ApiError> {
    let a = access::workspace(conn, env, caller, ws_id, Need::Write)?;
    may_invite(&a, &[], &[])?;
    if !auth_links::revoke_invite(conn, ws_id, id, j.now)? {
        return Err(ApiError::not_found("invite link"));
    }
    j.record(
        conn,
        ws_id,
        &a.member_id,
        Entry {
            entity: "member",
            entity_id: id,
            collection_id: None,
            op: "revoke_link",
            before: None,
            after: None,
        },
    )?;
    Ok(json!({ "id": id, "revoked": true }))
}

/// Join the workspace of a live link as the caller: an active member at once, with the
/// link's positions and roles that still exist. Someone already a member joins nothing
/// and leaves the link for another.
pub fn join(
    conn: &Connection,
    j: &mut Journal,
    caller: &Caller,
    code_hash: &str,
) -> Result<Member, ApiError> {
    if caller.read_only {
        return Err(read_only());
    }
    let now = j.now;
    let gone = || ApiError::not_found("invite link");
    let link = auth_links::live(conn, code_hash, INVITE, now)?.ok_or_else(gone)?;
    let ws_id = link.workspace_id.clone().ok_or_else(gone)?;
    let ws = db::workspaces::get(conn, &ws_id)?.ok_or_else(gone)?;
    if ws.archived_at.is_some() {
        return Err(ApiError::conflict("archived", "The workspace is archived."));
    }
    let user = &caller.user.public_id;
    if let Some(m) = members::find_by_user(conn, &ws_id, user, now)? {
        if m.is("active") {
            return Ok(m);
        }
    }
    let (active, _) = members::count_taken(conn, &ws_id, now)?;
    if active >= super::members::MAX_MEMBERS {
        return Err(ApiError::conflict(
            "limit_reached",
            format!("At most {} members.", super::members::MAX_MEMBERS),
        ));
    }
    if !auth_links::use_once(conn, &link.id, user, now)? {
        return Err(gone());
    }
    let inviter = match &link.created_by {
        Some(by) => members::find_by_user(conn, &ws_id, by, now)?.map(|m| m.id),
        None => None,
    };
    let inviter = match inviter {
        Some(id) => id,
        None => members::owner(conn, &ws_id)?,
    };
    let id = members::invite(conn, &new_id(), &ws_id, user, &inviter, now)?;
    members::set_status(conn, &id, "active", now)?;
    let live_positions = still_live_positions(conn, &ws_id, &link.positions)?;
    members::set_positions(conn, &id, &live_positions)?;
    let live_roles = still_live_roles(conn, &ws_id, &link.roles)?;
    give_roles(conn, &ws_id, &id, &live_roles, now)?;
    db::access::bump(conn, &ws_id)?;
    j.record(
        conn,
        &ws_id,
        &id,
        Entry {
            entity: "member",
            entity_id: &id,
            collection_id: None,
            op: "join",
            before: None,
            after: Some(json!({
                "user": user, "link": link.id, "positions": live_positions, "roles": live_roles
            })),
        },
    )?;
    members::get(conn, &ws_id, &id, now)?.ok_or_else(gone)
}

fn still_live_positions(
    conn: &Connection,
    ws_id: &str,
    list: &[String],
) -> Result<Vec<String>, ApiError> {
    let mut out = Vec::new();
    for p in list {
        if positions::get(conn, ws_id, p)?.is_some_and(|x| x.archived_at.is_none()) {
            out.push(p.clone());
        }
    }
    Ok(out)
}

/// Package roles are checked when the link is made; own roles may be archived since.
fn still_live_roles(
    conn: &Connection,
    ws_id: &str,
    list: &[String],
) -> Result<Vec<String>, ApiError> {
    let mut out = Vec::new();
    for r in list {
        let own = roles::get(conn, ws_id, r)?;
        if own.as_ref().is_none_or(|x| x.archived_at.is_none()) {
            out.push(r.clone());
        }
    }
    Ok(out)
}
