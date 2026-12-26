//! Leaving a workspace (docs/013): a member removed by someone with `members.manage`,
//! or leaving on their own. Their records go to another active member in the same
//! transaction; their positions and personal grants are dropped.

use rusqlite::Connection;
use serde::Deserialize;
use serde_json::json;

use super::access::{self, Access, Need};
use super::members::find;
use super::{Caller, Entry, Env, Journal};
use crate::access::atoms::MEMBERS_MANAGE;
use crate::access::Scope;
use crate::db::grants;
use crate::db::members::{self, Member};
use crate::db::{self, records};
use crate::error::ApiError;

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct LeaveInput {
    /// Who gets the records: by default the one who removes, or the owner when leaving.
    pub records_to: Option<String>,
}

/// Remove an active member; their records go to `records_to` (by default, the remover).
pub fn remove(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
    id: &str,
    input: LeaveInput,
) -> Result<Member, ApiError> {
    let a = access::workspace(conn, env, caller, ws_id, Need::Write)?;
    a.require(MEMBERS_MANAGE, &Scope::Workspace)?;
    let m = find(conn, &a, id)?;
    if !m.is("active") {
        return Err(ApiError::conflict("not_member", "Not an active member."));
    }
    if m.owner {
        return Err(ApiError::conflict("owner", "The owner cannot be removed."));
    }
    if m.id == a.member_id {
        return Err(ApiError::conflict(
            "self",
            "To leave the workspace, use leave.",
        ));
    }
    let to = input.records_to.unwrap_or_else(|| a.member_id.clone());
    finish(conn, j, env, &a, &m, &to, "removed")
}

/// Leave a workspace; records go to `records_to` (by default, the owner).
pub fn leave(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
    input: LeaveInput,
) -> Result<Member, ApiError> {
    let a = access::workspace(conn, env, caller, ws_id, Need::Write)?;
    if a.owner() {
        return Err(ApiError::conflict(
            "owner",
            "The owner cannot leave; hand the workspace over first.",
        ));
    }
    let m = find(conn, &a, &a.member_id)?;
    let to = input
        .records_to
        .unwrap_or_else(|| a.snap.data.owner.clone());
    finish(conn, j, env, &a, &m, &to, "left")
}

fn finish(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    a: &Access,
    m: &Member,
    to: &str,
    status: &'static str,
) -> Result<Member, ApiError> {
    let ws_id = &a.ws.id;
    if to == m.id || !a.snap.data.members.get(to).is_some_and(|x| x.active) {
        return Err(
            ApiError::invalid("invalid_member", "records go to another active member")
                .field("records_to"),
        );
    }
    let mut moved = 0;
    for schema in env.reg.schemas.values() {
        moved += records::reassign_all(conn, &schema.table, ws_id, &m.id, to, &a.member_id, j.now)?;
    }
    // Own tables (docs/056) have a table each.
    for c in db::collections::list(conn, ws_id)?
        .iter()
        .filter(|c| c.own.is_some())
    {
        let table = crate::packages::registry::table_name(&c.schema_id);
        moved += records::reassign_all(conn, &table, ws_id, &m.id, to, &a.member_id, j.now)?;
    }
    members::set_positions(conn, &m.id, &[])?;
    let dropped = grants::delete_about(conn, ws_id, &m.id)?;
    members::set_status(conn, &m.id, status, j.now)?;
    db::access::bump(conn, ws_id)?;
    j.record(conn, ws_id, &a.member_id, Entry {
        entity: "member",
        entity_id: &m.id,
        collection_id: None,
        op: if status == "left" { "leave" } else { "remove" },
        before: Some(json!({ "status": m.status, "positions": m.positions })),
        after: Some(json!({ "status": status, "records_to": to, "records": moved, "grants_dropped": dropped })),
    })?;
    find(conn, a, &m.id)
}
