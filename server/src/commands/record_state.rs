//! Record commands that change no field: delete (soft), restore, and give to another
//! member.

use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Value as Json};

use super::access::{self, Need};
use super::records::{find, on, reread, shown, writable};
use super::{check_revision, Caller, Entry, Env, Journal};
use crate::access::atoms::{RECORDS_DELETE, RECORDS_REASSIGN, RECORDS_RESTORE};
use crate::db::records::{self, Record};
use crate::db::ts;
use crate::error::ApiError;
use crate::locks::Kind;

/// Body of delete and restore: the revision is optional there.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct RevisionInput {
    pub revision: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnerInput {
    pub revision: Option<i64>,
    /// The member who gets the record.
    pub owner: String,
}

/// Delete a record. Deleting keeps the record: it can be restored.
pub fn delete(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    (ws_id, id): (&str, &str),
    input: RevisionInput,
) -> Result<Record, ApiError> {
    set_deleted(conn, j, env, caller, (ws_id, id), input, true)
}

/// Restore a deleted record.
pub fn restore(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    (ws_id, id): (&str, &str),
    input: RevisionInput,
) -> Result<Record, ApiError> {
    set_deleted(conn, j, env, caller, (ws_id, id), input, false)
}

fn set_deleted(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    (ws_id, id): (&str, &str),
    input: RevisionInput,
    delete: bool,
) -> Result<Record, ApiError> {
    let a = access::workspace(conn, env, caller, ws_id, Need::Write)?;
    let (t, old) = find(conn, &env.reg, &a, id)?;
    a.require(
        if delete {
            RECORDS_DELETE
        } else {
            RECORDS_RESTORE
        },
        &on(&t),
    )?;
    super::locks::check(env, &a, Kind::Record, id)?;
    writable(&t)?;
    if let Some(rev) = input.revision {
        check_revision(old.revision, rev)?;
    }
    match (delete, old.deleted_at) {
        (true, Some(_)) => {
            return Err(ApiError::conflict(
                "already_deleted",
                "The record is already deleted.",
            ))
        }
        (false, None) => {
            return Err(ApiError::conflict(
                "not_deleted",
                "The record is not deleted.",
            ))
        }
        _ => {}
    }
    if delete {
        super::states::on_delete(&env.reg, &t, &old)?;
    }
    let at = delete.then_some(j.now);
    records::set_deleted(conn, &t.schema, id, old.revision, at, &a.member_id, j.now)?;
    let stamp = |v: Option<i64>| v.map_or(Json::Null, |ms| json!(ts::format(ms)));
    j.record(
        conn,
        ws_id,
        &a.member_id,
        Entry {
            entity: "record",
            entity_id: id,
            collection_id: Some(&t.coll.id),
            op: if delete { "delete" } else { "restore" },
            before: Some(json!({ "deleted_at": stamp(old.deleted_at) })),
            after: Some(json!({ "deleted_at": stamp(at) })),
        },
    )?;
    let r = reread(conn, &t, id)?;
    Ok(shown(&a, &t, r))
}

/// Give a record to another active member. Who sees it follows the new owner; the one
/// who gave it may no longer see it.
pub fn reassign(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    (ws_id, id): (&str, &str),
    input: OwnerInput,
) -> Result<Record, ApiError> {
    let a = access::workspace(conn, env, caller, ws_id, Need::Write)?;
    let (t, old) = find(conn, &env.reg, &a, id)?;
    a.require(RECORDS_REASSIGN, &on(&t))?;
    super::locks::check(env, &a, Kind::Record, id)?;
    writable(&t)?;
    if let Some(rev) = input.revision {
        check_revision(old.revision, rev)?;
    }
    if !a
        .snap
        .data
        .members
        .get(&input.owner)
        .is_some_and(|m| m.active)
    {
        return Err(ApiError::invalid("invalid_member", "not an active member").field("owner"));
    }
    if input.owner == old.owner {
        return Ok(shown(&a, &t, old));
    }
    records::set_owner(
        conn,
        &t.schema,
        id,
        old.revision,
        &input.owner,
        &a.member_id,
        j.now,
    )?;
    j.record(
        conn,
        ws_id,
        &a.member_id,
        Entry {
            entity: "record",
            entity_id: id,
            collection_id: Some(&t.coll.id),
            op: "reassign",
            before: Some(json!({ "owner": old.owner })),
            after: Some(json!({ "owner": input.owner })),
        },
    )?;
    let r = reread(conn, &t, id)?;
    Ok(shown(&a, &t, r))
}
