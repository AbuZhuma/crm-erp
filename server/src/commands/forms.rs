//! Own forms of a collection: its schema fields and own fields laid out in groups
//! (docs/004). A setting of the section, so changing them is configuring it.

use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Map, Value as Json};

use super::access::{self, Access, Need};
use super::{blocks, check_revision, clean_name, Caller, Entry, Env, Journal};
use crate::access::atoms::SECTION_CONFIGURE;
use crate::access::Scope;
use crate::db::collections::Collection;
use crate::db::forms::{self, Form};
use crate::db::new_id;
use crate::error::ApiError;
use crate::fields::Title;
use crate::locks::Kind;
use crate::views::Group;

pub const MAX_FORMS: usize = 50;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateInput {
    pub name: String,
    pub groups: Vec<Group>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateInput {
    pub revision: i64,
    pub name: Option<String>,
    pub groups: Option<Vec<Group>>,
}

/// Forms of the collections the member sees.
pub fn all(conn: &Connection, env: &Env, caller: &Caller, ws: &str) -> Result<Vec<Form>, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    let mut list = forms::list(conn, ws)?;
    list.retain(|f| a.sees_collection(&f.collection_id));
    Ok(list)
}

pub fn list(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    coll_id: &str,
) -> Result<Vec<Form>, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    a.find_collection(coll_id)?;
    Ok(forms::of_collection(conn, coll_id)?)
}

pub fn get(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    id: &str,
) -> Result<Form, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    find(conn, &a, id)
}

fn find(conn: &Connection, a: &Access, id: &str) -> Result<Form, ApiError> {
    forms::get(conn, &a.ws.id, id)?
        .filter(|f| a.sees_collection(&f.collection_id))
        .ok_or_else(|| ApiError::not_found("form"))
}

/// A live collection the member configures.
/// A collection whose forms the member may change: the right, and nobody else in the
/// builder of its section.
fn collection(conn: &Connection, env: &Env, a: &Access, id: &str) -> Result<Collection, ApiError> {
    let c = super::collections::find(conn, a, id)?;
    a.require(SECTION_CONFIGURE, &Scope::Collection(id.to_string()))?;
    super::locks::check(env, a, Kind::Section, &c.section_id)?;
    if c.archived_at.is_some() {
        return Err(ApiError::conflict(
            "collection_archived",
            "The collection is archived; restore it first.",
        ));
    }
    Ok(c)
}

/// Groups as people write them: one-line titles, known fields, each at most once.
fn clean_groups(env: &Env, c: &Collection, mut groups: Vec<Group>) -> Result<Vec<Group>, ApiError> {
    for (n, g) in groups.iter_mut().enumerate() {
        let field = format!("groups.{n}.title");
        g.title = match &g.title {
            Title::Plain(t) => Title::Plain(clean_name(t, &field)?),
            Title::Both(t) => Title::Plain(clean_name(&t.ru, &field)?),
        };
    }
    blocks::collection_fields(&env.reg, c)?
        .check_groups(&groups)
        .map_err(|m| ApiError::invalid("invalid_groups", m).field("groups"))?;
    Ok(groups)
}

pub fn create(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
    coll_id: &str,
    input: CreateInput,
) -> Result<Form, ApiError> {
    let a = access::workspace(conn, env, caller, ws_id, Need::Write)?;
    let c = collection(conn, env, &a, coll_id)?;
    let name = clean_name(&input.name, "name")?;
    let groups = clean_groups(env, &c, input.groups)?;
    if forms::of_collection(conn, coll_id)?.len() >= MAX_FORMS {
        return Err(ApiError::conflict(
            "limit_reached",
            format!("At most {MAX_FORMS} forms in a collection."),
        ));
    }
    let f = Form {
        id: new_id(),
        workspace_id: ws_id.to_string(),
        collection_id: coll_id.to_string(),
        name,
        groups,
        revision: 1,
        created_at: j.now,
        archived_at: None,
    };
    forms::insert(conn, &f)?;
    j.record(
        conn,
        ws_id,
        &a.member_id,
        Entry {
            entity: "form",
            entity_id: &f.id,
            collection_id: Some(coll_id),
            op: "create",
            before: None,
            after: Some(json!({ "name": f.name, "groups": f.groups })),
        },
    )?;
    load(conn, ws_id, &f.id)
}

fn load(conn: &Connection, ws_id: &str, id: &str) -> Result<Form, ApiError> {
    forms::get(conn, ws_id, id)?.ok_or_else(|| ApiError::not_found("form"))
}

pub fn update(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
    id: &str,
    input: UpdateInput,
) -> Result<Form, ApiError> {
    let a = access::workspace(conn, env, caller, ws_id, Need::Write)?;
    let old = find(conn, &a, id)?;
    let c = collection(conn, env, &a, &old.collection_id)?;
    check_revision(old.revision, input.revision)?;
    let name = match &input.name {
        Some(n) => clean_name(n, "name")?,
        None => old.name.clone(),
    };
    let groups = match input.groups {
        Some(g) => clean_groups(env, &c, g)?,
        None => old.groups.clone(),
    };
    let (mut before, mut after) = (Map::new(), Map::new());
    for (key, b, n) in [
        ("name", json!(old.name), json!(name)),
        ("groups", json!(old.groups), json!(groups)),
    ] {
        if b != n {
            before.insert(key.into(), b);
            after.insert(key.into(), n);
        }
    }
    if after.is_empty() {
        return Ok(old);
    }
    forms::update(conn, id, &name, &groups)?;
    j.record(
        conn,
        ws_id,
        &a.member_id,
        Entry {
            entity: "form",
            entity_id: id,
            collection_id: Some(&old.collection_id),
            op: "update",
            before: Some(Json::Object(before)),
            after: Some(Json::Object(after)),
        },
    )?;
    load(conn, ws_id, id)
}

pub fn set_archived(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
    id: &str,
    archive: bool,
) -> Result<Form, ApiError> {
    let a = access::workspace(conn, env, caller, ws_id, Need::Write)?;
    let old = find(conn, &a, id)?;
    collection(conn, env, &a, &old.collection_id)?;
    match (archive, old.archived_at) {
        (true, Some(_)) => {
            return Err(ApiError::conflict(
                "already_archived",
                "The form is already archived.",
            ))
        }
        (false, None) => {
            return Err(ApiError::conflict(
                "not_archived",
                "The form is not archived.",
            ))
        }
        _ => {}
    }
    forms::set_archived(conn, id, archive.then_some(j.now))?;
    j.record(
        conn,
        ws_id,
        &a.member_id,
        Entry {
            entity: "form",
            entity_id: id,
            collection_id: Some(&old.collection_id),
            op: if archive { "archive" } else { "restore" },
            before: None,
            after: None,
        },
    )?;
    load(conn, ws_id, id)
}
