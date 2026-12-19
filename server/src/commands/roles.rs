//! Roles (docs/013): those of packages (read-only) and those made in the workspace from
//! permission atoms. Every member may read them; changing needs `roles.manage`.

use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Map, Value as Json};

use super::access::{self, Access, Need};
use super::{check_revision, clean_name, Caller, Entry, Env, Journal};
use crate::access::atoms::{self, ROLES_MANAGE};
use crate::access::Scope;
use crate::db::roles::{self, Role};
use crate::db::{self, new_id};
use crate::error::ApiError;
use crate::packages::Registry;

pub const MAX_ROLES: i64 = 100;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateInput {
    pub name: String,
    pub permissions: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateInput {
    pub revision: i64,
    pub name: Option<String>,
    pub permissions: Option<Vec<String>>,
}

/// Roles of packages first (`source: package`), then the workspace's own.
pub fn list(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
) -> Result<Vec<Json>, ApiError> {
    access::workspace(conn, env, caller, ws, Need::Read)?;
    let mut out: Vec<Json> = env
        .reg
        .roles
        .values()
        .map(|r| json!({ "id": r.id, "source": "package", "package": r.package, "title": r.title, "permissions": r.permissions }))
        .collect();
    for r in roles::list(conn, ws)? {
        out.push(own(&r));
    }
    Ok(out)
}

fn own(r: &Role) -> Json {
    let mut v = serde_json::to_value(r).unwrap_or_default();
    v["source"] = json!("workspace");
    v
}

fn find(conn: &Connection, a: &Access, id: &str) -> Result<Role, ApiError> {
    roles::get(conn, &a.ws.id, id)?.ok_or_else(|| ApiError::not_found("role"))
}

fn check(reg: &Registry, list: &[String]) -> Result<Vec<String>, ApiError> {
    let bad = |m: String| ApiError::invalid("invalid_permission", m).field("permissions");
    if list.is_empty() {
        return Err(bad("at least one permission".into()));
    }
    let mut out: Vec<String> = Vec::new();
    for p in list {
        if !atoms::known(reg, p) {
            return Err(bad(format!("unknown permission `{p}`")));
        }
        if !out.contains(p) {
            out.push(p.clone());
        }
    }
    out.sort();
    Ok(out)
}

fn open(conn: &Connection, env: &Env, caller: &Caller, ws: &str) -> Result<Access, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    a.require(ROLES_MANAGE, &Scope::Workspace)?;
    Ok(a)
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
            entity: "role",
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
) -> Result<Json, ApiError> {
    let a = open(conn, env, caller, ws)?;
    let name = clean_name(&input.name, "name")?;
    let permissions = check(&env.reg, &input.permissions)?;
    if roles::count(conn, ws)? >= MAX_ROLES {
        return Err(ApiError::conflict(
            "limit_reached",
            format!("At most {MAX_ROLES} roles of a workspace."),
        ));
    }
    let id = new_id();
    roles::insert(conn, &id, ws, &name, &permissions, j.now)?;
    let after = json!({ "name": name, "permissions": permissions });
    journal(conn, j, &a, &id, "create", (None, Some(after)))?;
    Ok(own(&find(conn, &a, &id)?))
}

pub fn update(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws: &str,
    id: &str,
    input: UpdateInput,
) -> Result<Json, ApiError> {
    let a = open(conn, env, caller, ws)?;
    let old = find(conn, &a, id)?;
    check_revision(old.revision, input.revision)?;
    let name = match &input.name {
        Some(n) => clean_name(n, "name")?,
        None => old.name.clone(),
    };
    let permissions = match &input.permissions {
        Some(p) => check(&env.reg, p)?,
        None => old.permissions.clone(),
    };
    let (mut before, mut after) = (Map::new(), Map::new());
    for (key, b, n) in [
        ("name", json!(old.name), json!(name)),
        ("permissions", json!(old.permissions), json!(permissions)),
    ] {
        if b != n {
            before.insert(key.into(), b);
            after.insert(key.into(), n);
        }
    }
    if after.is_empty() {
        return Ok(own(&old));
    }
    roles::update(conn, id, &name, &permissions)?;
    journal(
        conn,
        j,
        &a,
        id,
        "update",
        (Some(Json::Object(before)), Some(Json::Object(after))),
    )?;
    Ok(own(&find(conn, &a, id)?))
}

/// An archived role stays assigned but gives nothing until restored.
pub fn set_archived(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws: &str,
    id: &str,
    archive: bool,
) -> Result<Json, ApiError> {
    let a = open(conn, env, caller, ws)?;
    let old = find(conn, &a, id)?;
    if archive == old.archived_at.is_some() {
        let (code, m) = if archive {
            ("already_archived", "The role is already archived.")
        } else {
            ("not_archived", "The role is not archived.")
        };
        return Err(ApiError::conflict(code, m));
    }
    roles::set_archived(conn, id, archive.then_some(j.now))?;
    journal(
        conn,
        j,
        &a,
        id,
        if archive { "archive" } else { "restore" },
        (None, None),
    )?;
    Ok(own(&find(conn, &a, id)?))
}
