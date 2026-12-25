//! Files of records (docs/034). An upload is kept unattached until a record is saved
//! with its ID in a file field; then it belongs to that record and field. Removed from
//! the field, it is marked deleted and stays on disk, so the record's history can bring
//! it back. Uploads never attached go after a day.

use std::path::PathBuf;

use rusqlite::Connection;
use serde::Serialize;
use serde_json::{json, Value as Json};

use super::access::{self, Need};
use super::{Caller, Env};
use crate::access::atoms::RECORDS_READ;
use crate::access::Scope;
use crate::db::files::{self, FileRow};
use crate::db::now_ms;
use crate::error::ApiError;
use crate::fields::is_empty;

/// An upload not attached by then is removed.
const STALE_MS: i64 = 24 * 60 * 60 * 1000;

/// Who saves a record and which, in which workspace: an upload is theirs to attach to it.
pub struct Writer<'a> {
    pub ws_id: &'a str,
    pub member_id: &'a str,
    pub record_id: &'a str,
}

#[derive(Serialize)]
pub struct FileMeta {
    pub id: String,
    pub name: String,
    pub size: i64,
    #[serde(rename = "type")]
    pub type_: String,
}

/// A file just written to the temporary folder, as the route read it.
pub struct Upload {
    pub id: String,
    pub tmp: PathBuf,
    pub name: String,
    pub type_: &'static str,
    pub size: u64,
    pub sha256: String,
}

/// Keep an upload: the member writes in the workspace, it has room; the file moves from
/// the temporary folder to its place.
pub fn register(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    up: &Upload,
) -> Result<FileMeta, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    let used = files::used_bytes(conn, ws)?;
    if used as u64 + up.size > env.files.max_workspace {
        return Err(ApiError::conflict(
            "files_quota",
            format!(
                "The workspace keeps at most {} MB of files.",
                env.files.max_workspace / 1024 / 1024
            ),
        ));
    }
    let row = FileRow {
        id: up.id.clone(),
        workspace_id: ws.to_string(),
        name: up.name.clone(),
        type_: up.type_.to_string(),
        size: up.size as i64,
        sha256: up.sha256.clone(),
        uploaded_by: a.member_id.clone(),
        created_at: now_ms(),
        record_id: None,
        field: None,
        deleted_at: None,
    };
    files::insert(conn, &row)?;
    let to = env.files.path(ws, &up.id);
    crate::files::ensure_parent(&to).map_err(|e| anyhow::anyhow!("files folder: {e}"))?;
    std::fs::rename(&up.tmp, &to).map_err(|e| anyhow::anyhow!("keep upload: {e}"))?;
    Ok(meta(&row))
}

fn meta(f: &FileRow) -> FileMeta {
    FileMeta {
        id: f.id.clone(),
        name: f.name.clone(),
        size: f.size,
        type_: f.type_.clone(),
    }
}

/// Remove uploads never attached: rows now, bytes once this commits (the paths back).
pub fn take_stale(conn: &Connection, env: &Env) -> Result<Vec<PathBuf>, ApiError> {
    let gone = files::take_stale(conn, now_ms() - STALE_MS)?;
    Ok(gone.iter().map(|(ws, id)| env.files.path(ws, id)).collect())
}

fn ids(v: &Json) -> Vec<&str> {
    v.as_array()
        .map(|l| l.iter().filter_map(|x| x["id"].as_str()).collect())
        .unwrap_or_default()
}

/// The value a client sent for a file field, as the field keeps it: each file ID (or a
/// file object as read) checked and completed with its name, size and type. A file may
/// be one the writer uploaded and nobody attached yet, or one this field of this record
/// already has (or had: history brings it back). `key`: `fields.<id>` or `extra.<id>`.
pub fn resolve(conn: &Connection, who: &Writer, key: &str, raw: &Json) -> Result<Json, ApiError> {
    if is_empty(raw) {
        return Ok(Json::Null);
    }
    let list = match raw {
        Json::Array(l) => l.clone(),
        one => vec![one.clone()],
    };
    let bad = |m: &str| ApiError::invalid("invalid_file", m.to_string()).field(key);
    let mut out = Vec::with_capacity(list.len());
    for item in &list {
        let id = item
            .as_str()
            .or_else(|| item["id"].as_str())
            .ok_or_else(|| bad("expected a file ID"))?;
        let f = files::get(conn, id)?
            .filter(|f| f.workspace_id == who.ws_id)
            .ok_or_else(|| bad("no such file"))?;
        let here = f.record_id.as_deref() == Some(who.record_id) && f.field.as_deref() == Some(key);
        let free = f.record_id.is_none() && f.uploaded_by == who.member_id;
        if !here && !free {
            return Err(bad(if f.record_id.is_some() {
                "the file belongs to another record"
            } else {
                "the file was uploaded by another member"
            }));
        }
        out.push(json!({ "id": f.id, "name": f.name, "size": f.size, "type": f.type_ }));
    }
    Ok(Json::Array(out))
}

/// After a record is written: files now in the field belong to it, files gone from it
/// are marked deleted.
pub fn link(
    conn: &Connection,
    collection: &str,
    record: &str,
    key: &str,
    before: &Json,
    after: &Json,
    now: i64,
) -> Result<(), ApiError> {
    let now_ids = ids(after);
    for id in &now_ids {
        files::attach(conn, id, collection, record, key)?;
    }
    for id in ids(before).into_iter().filter(|id| !now_ids.contains(id)) {
        files::mark_deleted(conn, id, now)?;
    }
    Ok(())
}

/// A file to send: the member reads its record and field, or it is their own upload
/// not attached yet. The row and the path of its bytes.
pub fn find(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    id: &str,
) -> Result<(FileMeta, PathBuf), ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    let missing = || ApiError::not_found("file");
    let f = files::get(conn, id)?
        .filter(|f| f.workspace_id == ws && f.deleted_at.is_none())
        .ok_or_else(missing)?;
    match (&f.record_id, &f.field) {
        (Some(record), Some(key)) => {
            let (t, _) = super::records::find(conn, &env.reg, &a, record).map_err(|_| missing())?;
            a.require(RECORDS_READ, &Scope::Collection(t.coll.id.clone()))
                .map_err(|_| missing())?;
            let field = key.split_once('.').map_or(key.as_str(), |(_, id)| id);
            if a.hidden(&t.coll.id, &t.schema, &t.coll.fields).hides(field) {
                return Err(missing());
            }
        }
        _ if f.uploaded_by == a.member_id => {}
        _ => return Err(missing()),
    }
    Ok((meta(&f), env.files.path(ws, &f.id)))
}
