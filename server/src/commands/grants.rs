//! Role assignments, point grants and visibility rules (docs/013). All of them need
//! `access.manage`, to read as well: who may do what is not everyone's business.

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as Json};

use super::access::{self, Access, Need};
use super::members::check_role;
use super::{values, Caller, Entry, Env, Journal};
use crate::access::atoms::{self, ACCESS_MANAGE};
use crate::access::{Scope, Subject, Target};
use crate::db::grants::{self, Assignment, Grant, Kind, VisibilityRule};
use crate::db::{self, new_id};
use crate::error::ApiError;

/// Of each kind, per workspace.
pub const MAX_ROWS: usize = 10_000;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssignInput {
    pub role: String,
    pub subject: String,
    pub scope: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GrantInput {
    pub subject: String,
    pub permission: String,
    pub scope: String,
    pub effect: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleInput {
    pub subject: String,
    pub target: String,
    pub effect: String,
}

#[derive(Serialize)]
pub struct All {
    pub assignments: Vec<Assignment>,
    pub grants: Vec<Grant>,
    pub visibility: Vec<VisibilityRule>,
}

fn open(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    need: Need,
) -> Result<Access, ApiError> {
    let a = access::workspace(conn, env, caller, ws, need)?;
    a.require(ACCESS_MANAGE, &Scope::Workspace)?;
    Ok(a)
}

pub fn list(conn: &Connection, env: &Env, caller: &Caller, ws: &str) -> Result<All, ApiError> {
    open(conn, env, caller, ws, Need::Read)?;
    Ok(All {
        assignments: grants::assignments(conn, ws)?,
        grants: grants::grants(conn, ws)?,
        visibility: grants::rules(conn, ws)?,
    })
}

fn bad(field: &str, m: impl Into<String>) -> ApiError {
    ApiError::invalid("invalid_reference", m).field(field)
}

fn check_member(a: &Access, id: &str, field: &str) -> Result<(), ApiError> {
    if a.snap.data.members.contains_key(id) {
        Ok(())
    } else {
        Err(bad(field, format!("no member `{id}`")))
    }
}

fn check_position(a: &Access, id: &str, field: &str) -> Result<(), ApiError> {
    if a.snap.data.positions.contains_key(id) {
        Ok(())
    } else {
        Err(bad(field, format!("no live position `{id}`")))
    }
}

fn subject(a: &Access, raw: &str) -> Result<Subject, ApiError> {
    let s = Subject::parse(raw).ok_or_else(|| bad("subject", "member:<id> or position:<id>"))?;
    match &s {
        Subject::Member(id) => check_member(a, id, "subject")?,
        Subject::Position(id) => check_position(a, id, "subject")?,
    }
    Ok(s)
}

fn scope(conn: &Connection, env: &Env, a: &Access, raw: &str) -> Result<Scope, ApiError> {
    let s = Scope::parse(raw).ok_or_else(|| {
        bad(
            "scope",
            "workspace, section:<id>, collection:<id> or field:<collection>:<field>",
        )
    })?;
    let d = &a.snap.data;
    let known = match &s {
        Scope::Workspace => true,
        Scope::Section(id) => d.sections.contains_key(id),
        Scope::Collection(id) => d.collections.contains_key(id),
        Scope::Field(c, f) => {
            d.collections.contains_key(c) && {
                let t = values::load(conn, &env.reg, &a.ws.id, c)?;
                t.schema.field(f).is_some() || t.coll.fields.iter().any(|x| &x.id == f)
            }
        }
    };
    if known {
        Ok(s)
    } else {
        Err(bad("scope", format!("no such object `{raw}`")))
    }
}

fn effect(raw: &str) -> Result<&'static str, ApiError> {
    match raw {
        "allow" => Ok("allow"),
        "deny" => Ok("deny"),
        _ => Err(ApiError::invalid("invalid_effect", "allow or deny").field("effect")),
    }
}

/// Save a new row, journal it and raise the access version; `false` from `insert` means
/// the same row exists already.
fn add<T: Serialize>(
    conn: &Connection,
    j: &mut Journal,
    a: &Access,
    entity: &'static str,
    row: &T,
    id: &str,
    inserted: bool,
) -> Result<Json, ApiError> {
    if !inserted {
        return Err(ApiError::conflict(
            "exists",
            "The same entry exists already.",
        ));
    }
    let value = serde_json::to_value(row)?;
    db::access::bump(conn, &a.ws.id)?;
    j.record(
        conn,
        &a.ws.id,
        &a.member_id,
        Entry {
            entity,
            entity_id: id,
            collection_id: None,
            op: "create",
            before: None,
            after: Some(value.clone()),
        },
    )?;
    Ok(value)
}

fn full(n: usize) -> Result<(), ApiError> {
    if n >= MAX_ROWS {
        return Err(ApiError::conflict(
            "limit_reached",
            format!("At most {MAX_ROWS} of each kind."),
        ));
    }
    Ok(())
}

pub fn assign(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws: &str,
    input: AssignInput,
) -> Result<Json, ApiError> {
    let a = open(conn, env, caller, ws, Need::Write)?;
    check_role(conn, env, ws, &input.role).map_err(|e| e.field("role"))?;
    let who = subject(&a, &input.subject)?;
    let on = scope(conn, env, &a, &input.scope)?;
    if matches!(on, Scope::Field(..)) {
        return Err(bad(
            "scope",
            "a role is given on the workspace, a section or a collection",
        ));
    }
    full(a.snap.data.assignments.len())?;
    let row = Assignment {
        id: new_id(),
        role: input.role,
        subject: who.to_string(),
        scope: on.to_string(),
        created_at: j.now,
    };
    let inserted = grants::insert_assignment(conn, ws, &row)?;
    add(conn, j, &a, "assignment", &row, &row.id, inserted)
}

pub fn grant(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws: &str,
    input: GrantInput,
) -> Result<Json, ApiError> {
    let a = open(conn, env, caller, ws, Need::Write)?;
    let who = subject(&a, &input.subject)?;
    let on = scope(conn, env, &a, &input.scope)?;
    if !atoms::known(&env.reg, &input.permission) {
        return Err(
            ApiError::invalid("invalid_permission", "unknown permission").field("permission"),
        );
    }
    if !atoms::fits(&env.reg, &input.permission, &on) {
        return Err(ApiError::invalid(
            "invalid_scope",
            format!("`{}` cannot be given on `{on}`", input.permission),
        )
        .field("scope"));
    }
    full(a.snap.data.grants.len())?;
    let row = Grant {
        id: new_id(),
        subject: who.to_string(),
        permission: input.permission,
        scope: on.to_string(),
        effect: effect(&input.effect)?.into(),
        created_at: j.now,
    };
    let inserted = grants::insert_grant(conn, ws, &row)?;
    add(conn, j, &a, "grant", &row, &row.id, inserted)
}

pub fn rule(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws: &str,
    input: RuleInput,
) -> Result<Json, ApiError> {
    let a = open(conn, env, caller, ws, Need::Write)?;
    let who = subject(&a, &input.subject)?;
    let target = Target::parse(&input.target)
        .ok_or_else(|| bad("target", "member:<id>, position:<id> or subtree:<position>"))?;
    match &target {
        Target::Member(id) => check_member(&a, id, "target")?,
        Target::Position(id) | Target::Subtree(id) => check_position(&a, id, "target")?,
    }
    full(a.snap.data.rules.len())?;
    let row = VisibilityRule {
        id: new_id(),
        subject: who.to_string(),
        target: target.to_string(),
        effect: effect(&input.effect)?.into(),
        created_at: j.now,
    };
    let inserted = grants::insert_rule(conn, ws, &row)?;
    add(conn, j, &a, "visibility_rule", &row, &row.id, inserted)
}

/// Delete an assignment, a grant or a rule; answers with what was deleted.
pub fn delete(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    (ws, id): (&str, &str),
    kind: Kind,
) -> Result<Json, ApiError> {
    let a = open(conn, env, caller, ws, Need::Write)?;
    let (entity, what) = match kind {
        Kind::Assignment => ("assignment", "assignment"),
        Kind::Grant => ("grant", "grant"),
        Kind::Rule => ("visibility_rule", "visibility rule"),
    };
    let row = grants::delete(conn, kind, ws, id)?.ok_or_else(|| ApiError::not_found(what))?;
    db::access::bump(conn, ws)?;
    j.record(
        conn,
        ws,
        &a.member_id,
        Entry {
            entity,
            entity_id: id,
            collection_id: None,
            op: "delete",
            before: Some(row.clone()),
            after: None,
        },
    )?;
    Ok(json!({ "deleted": row }))
}
