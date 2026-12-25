//! Record commands: create, update, delete (soft), restore, give to another member.
//!
//! A record exists for a member only if they read its collection and see its owner;
//! otherwise it is 404. Each write needs its permission on the collection, and
//! `field.write` on every field it sets.

use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Map, Value as Json};

use super::access::{self, set_keys, Access, Need};
use super::files::Writer;
use super::values::{self, Target};
use super::{check_revision, Caller, Entry, Env, Journal};
use crate::access::atoms::{RECORDS_CREATE, RECORDS_UPDATE};
use crate::access::Scope;
use crate::db::new_id;
use crate::db::records::{self, NewRecord, Record, Update};
use crate::error::ApiError;
use crate::locks::Kind;
use crate::packages::Registry;

pub use super::record_state::{delete, reassign, restore, OwnerInput, RevisionInput};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateInput {
    /// Chosen by a client that works offline (docs/019): a UUIDv7 made on the device, so
    /// the record has its ID before the server has seen it.
    #[serde(default)]
    pub id: Option<String>,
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

pub(super) fn writable(t: &Target) -> Result<(), ApiError> {
    if t.coll.archived_at.is_some() {
        return Err(ApiError::conflict(
            "archived",
            "The collection is archived; restore it first.",
        ));
    }
    Ok(())
}

pub(super) fn on(t: &Target) -> Scope {
    Scope::Collection(t.coll.id.clone())
}

/// Insert one record without permission checks: the caller checked. Also used for
/// datasets when a collection is created.
pub fn insert(
    conn: &Connection,
    j: &mut Journal,
    reg: &Registry,
    a: &Access,
    t: &Target,
    input: &CreateInput,
) -> Result<Record, ApiError> {
    let fields = super::states::on_create(reg, t, &input.fields)?;
    let id = match &input.id {
        Some(raw) => client_id(conn, raw, j.now)?,
        None => new_id(),
    };
    let who = Writer {
        ws_id: &a.ws.id,
        member_id: &a.member_id,
        record_id: &id,
    };
    let v = values::for_create(conn, reg, &who, t, &fields, &input.extra)?;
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
    for (key, value) in &v.files {
        super::files::link(conn, &t.coll.id, &id, key, &Json::Null, value, j.now)?;
    }
    super::timers::created(conn, reg, t, &id, j.now)?;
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

/// How far ahead of the server's clock the time inside a client's ID may be.
const CLIENT_CLOCK_AHEAD_MS: i64 = 24 * 60 * 60 * 1000;

/// A record ID made by a client: a UUIDv7 in its usual lowercase form, not from the
/// future (a device clock may be off, but not by more than a day), not used yet.
fn client_id(conn: &Connection, raw: &str, now: i64) -> Result<String, ApiError> {
    let invalid = |m: &str| ApiError::bad_request("invalid_id", m.to_string()).field("id");
    let id = uuid::Uuid::parse_str(raw)
        .ok()
        .filter(|u| u.get_version_num() == 7 && u.to_string() == raw)
        .ok_or_else(|| invalid("expected a UUIDv7 like 01890a5d-ac96-774b-bcce-b302099a8057"))?;
    let at = id.get_timestamp().map_or(0, |t| {
        let (secs, nanos) = t.to_unix();
        secs as i64 * 1000 + i64::from(nanos / 1_000_000)
    });
    if at > now + CLIENT_CLOCK_AHEAD_MS {
        return Err(invalid("the time in the ID is more than a day ahead"));
    }
    if records::locate(conn, raw)?.is_some() {
        return Err(
            ApiError::conflict("id_taken", "A record with this ID already exists.").field("id"),
        );
    }
    Ok(raw.to_string())
}

fn strip_nulls(mut m: Map<String, Json>) -> Json {
    m.retain(|_, v| !v.is_null());
    Json::Object(m)
}

pub(super) fn reread(conn: &Connection, t: &Target, id: &str) -> Result<Record, ApiError> {
    records::get(conn, &t.schema, id)?
        .ok_or_else(|| anyhow::anyhow!("record {id} vanished in its own transaction").into())
}

/// The record as the member may see it: without fields they may not read.
pub(super) fn shown(a: &Access, t: &Target, mut r: Record) -> Record {
    a.cut_record(&mut r, &a.hidden(&t.coll.id, &t.schema, &t.coll.fields));
    r
}

pub fn create(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
    coll_id: &str,
    input: CreateInput,
) -> Result<Record, ApiError> {
    let a = access::workspace(conn, env, caller, ws_id, Need::Write)?;
    a.find_collection(coll_id)?;
    let t = values::load(conn, &env.reg, ws_id, coll_id)?;
    a.require(RECORDS_CREATE, &on(&t))?;
    a.require_write(coll_id, set_keys(&input.fields), "fields.")?;
    a.require_write(coll_id, set_keys(&input.extra), "extra.")?;
    writable(&t)?;
    let r = insert(conn, j, &env.reg, &a, &t, &input)?;
    Ok(shown(&a, &t, r))
}

/// A record of this workspace, whoever may see it.
pub fn find_any(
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

/// A record the member sees.
pub fn find(
    conn: &Connection,
    reg: &Registry,
    a: &Access,
    id: &str,
) -> Result<(Target, Record), ApiError> {
    let (t, rec) = find_any(conn, reg, &a.ws.id, id)?;
    if !a.sees_record(&t.coll.id, &rec.owner) {
        return Err(ApiError::not_found("record"));
    }
    Ok((t, rec))
}

pub fn update(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
    id: &str,
    input: UpdateInput,
) -> Result<Record, ApiError> {
    let a = access::workspace(conn, env, caller, ws_id, Need::Write)?;
    let (t, old) = find(conn, &env.reg, &a, id)?;
    a.require(RECORDS_UPDATE, &on(&t))?;
    super::locks::check(env, &a, Kind::Record, id)?;
    writable(&t)?;
    if old.deleted_at.is_some() {
        return Err(ApiError::conflict(
            "deleted",
            "The record is deleted; restore it first.",
        ));
    }
    check_revision(old.revision, input.revision)?;
    let who = Writer {
        ws_id,
        member_id: &a.member_id,
        record_id: id,
    };
    let c = values::for_update(conn, &env.reg, &who, &t, &old, &input.fields, &input.extra)?;
    if c.is_empty() {
        return Ok(shown(&a, &t, old));
    }
    super::states::on_update(&env.reg, &t, &old, &c)?;
    a.require_write(&t.coll.id, c.after.keys(), "fields.")?;
    a.require_write(&t.coll.id, c.extra_after.keys(), "extra.")?;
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
    for (key, before, after) in &c.files {
        super::files::link(conn, &t.coll.id, id, key, before, after, j.now)?;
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
    let r = reread(conn, &t, id)?;
    Ok(shown(&a, &t, r))
}
