//! Record commands: create, update, delete (soft), restore.

use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Map, Value as Json};

use super::access::{self, Access, Need};
use super::values::{self, Target};
use super::{check_revision, Caller, Entry, Journal};
use crate::db::records::{self, NewRecord, Record, Update};
use crate::db::{new_id, ts};
use crate::error::ApiError;
use crate::packages::Registry;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateInput {
    #[serde(default)]
    pub fields: Map<String, Json>,
    #[serde(default)]
    pub extra: Map<String, Json>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateInput {
    pub revision: i64,
    #[serde(default)]
    pub fields: Map<String, Json>,
    #[serde(default)]
    pub extra: Map<String, Json>,
}

/// Body of delete and restore: the revision is optional there.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct RevisionInput {
    pub revision: Option<i64>,
}

fn writable(t: &Target) -> Result<(), ApiError> {
    if t.coll.archived_at.is_some() {
        return Err(ApiError::conflict(
            "archived",
            "The collection is archived; restore it first.",
        ));
    }
    Ok(())
}

/// Insert one record; also used for datasets when a collection is created.
pub fn insert(
    conn: &Connection,
    j: &mut Journal,
    reg: &Registry,
    a: &Access,
    t: &Target,
    input: &CreateInput,
) -> Result<Record, ApiError> {
    let v = values::for_create(conn, reg, &a.ws.id, t, &input.fields, &input.extra)?;
    let id = new_id();
    let extra = Json::Object(v.extra.clone()).to_string();
    records::insert(
        conn,
        &t.schema,
        &NewRecord {
            id: &id,
            workspace_id: &a.ws.id,
            collection_id: &t.coll.id,
            member_id: &a.member_id,
            now: j.now,
            values: v.columns,
            extra,
        },
    )?;
    let mut after = json!({ "fields": strip_nulls(v.fields) });
    if !v.extra.is_empty() {
        after["extra"] = Json::Object(v.extra);
    }
    j.record(
        conn,
        &a.ws.id,
        &a.member_id,
        Entry {
            entity: "record",
            entity_id: &id,
            collection_id: Some(&t.coll.id),
            op: "create",
            before: None,
            after: Some(after),
        },
    )?;
    reread(conn, t, &id)
}

fn strip_nulls(mut m: Map<String, Json>) -> Json {
    m.retain(|_, v| !v.is_null());
    Json::Object(m)
}

fn reread(conn: &Connection, t: &Target, id: &str) -> Result<Record, ApiError> {
    records::get(conn, &t.schema, id)?
        .ok_or_else(|| anyhow::anyhow!("record {id} vanished in its own transaction").into())
}

pub fn create(
    conn: &Connection,
    j: &mut Journal,
    caller: &Caller,
    reg: &Registry,
    ws_id: &str,
    coll_id: &str,
    input: CreateInput,
) -> Result<Record, ApiError> {
    let a = access::workspace(conn, caller, ws_id, Need::Write)?;
    let t = values::load(conn, reg, ws_id, coll_id)?;
    writable(&t)?;
    insert(conn, j, reg, &a, &t, &input)
}

/// A record of this workspace and its collection.
pub fn find(
    conn: &Connection,
    reg: &Registry,
    ws_id: &str,
    id: &str,
) -> Result<(Target, Record), ApiError> {
    let missing = || ApiError::not_found("record");
    let (rec_ws, coll_id) = records::locate(conn, id)?.ok_or_else(missing)?;
    if rec_ws != ws_id {
        return Err(missing());
    }
    let t = values::load(conn, reg, ws_id, &coll_id)?;
    let rec = records::get(conn, &t.schema, id)?.ok_or_else(missing)?;
    Ok((t, rec))
}

pub fn update(
    conn: &Connection,
    j: &mut Journal,
    caller: &Caller,
    reg: &Registry,
    ws_id: &str,
    id: &str,
    input: UpdateInput,
) -> Result<Record, ApiError> {
    let a = access::workspace(conn, caller, ws_id, Need::Write)?;
    let (t, old) = find(conn, reg, ws_id, id)?;
    writable(&t)?;
    if old.deleted_at.is_some() {
        return Err(ApiError::conflict(
            "deleted",
            "The record is deleted; restore it first.",
        ));
    }
    check_revision(old.revision, input.revision)?;
    let c = values::for_update(conn, reg, ws_id, &t, &old, &input.fields, &input.extra)?;
    if c.is_empty() {
        return Ok(old);
    }
    let extra = c
        .new_extra
        .as_ref()
        .map(|e| Json::Object(e.clone()).to_string());
    let applied = records::update(
        conn,
        &t.schema,
        &Update {
            id,
            revision: old.revision,
            member_id: &a.member_id,
            now: j.now,
            sets: c.sets,
            extra,
        },
    )?;
    if !applied {
        return Err(anyhow::anyhow!("record {id} changed inside the write lock").into());
    }
    let (mut before, mut after) = (json!({}), json!({}));
    if !c.after.is_empty() {
        before["fields"] = Json::Object(c.before);
        after["fields"] = Json::Object(c.after);
    }
    if !c.extra_after.is_empty() {
        before["extra"] = Json::Object(c.extra_before);
        after["extra"] = Json::Object(c.extra_after);
    }
    j.record(
        conn,
        ws_id,
        &a.member_id,
        Entry {
            entity: "record",
            entity_id: id,
            collection_id: Some(&t.coll.id),
            op: "update",
            before: Some(before),
            after: Some(after),
        },
    )?;
    reread(conn, &t, id)
}

/// Delete a record. Deleting keeps the record: it can be restored.
pub fn delete(
    conn: &Connection,
    j: &mut Journal,
    caller: &Caller,
    reg: &Registry,
    ws_id: &str,
    id: &str,
    input: RevisionInput,
) -> Result<Record, ApiError> {
    set_deleted(conn, j, caller, reg, (ws_id, id), input, true)
}

/// Restore a deleted record.
pub fn restore(
    conn: &Connection,
    j: &mut Journal,
    caller: &Caller,
    reg: &Registry,
    ws_id: &str,
    id: &str,
    input: RevisionInput,
) -> Result<Record, ApiError> {
    set_deleted(conn, j, caller, reg, (ws_id, id), input, false)
}

fn set_deleted(
    conn: &Connection,
    j: &mut Journal,
    caller: &Caller,
    reg: &Registry,
    (ws_id, id): (&str, &str),
    input: RevisionInput,
    delete: bool,
) -> Result<Record, ApiError> {
    let a = access::workspace(conn, caller, ws_id, Need::Write)?;
    let (t, old) = find(conn, reg, ws_id, id)?;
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
    reread(conn, &t, id)
}
