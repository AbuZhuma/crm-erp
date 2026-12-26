//! Section commands: create, update (name, place in the tree), archive, restore.

use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Map, Value as Json};

use super::access::{self, Access, Need};
use super::{
    check_revision, clean_name, double_option, place, Caller, Entry, Env, Journal, MAX_SECTIONS,
};
use crate::access::atoms::SECTION_CONFIGURE;
use crate::access::Scope;
use crate::db::sections::{self, Section, CATEGORY};
use crate::db::{self, new_id};
use crate::error::ApiError;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateInput {
    pub name: String,
    pub parent_id: Option<String>,
    pub position: Option<i64>,
    /// `section` (the default) or `category`.
    pub kind: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateInput {
    pub revision: i64,
    pub name: Option<String>,
    /// `null`: move to the top level.
    #[serde(default, deserialize_with = "double_option")]
    pub parent_id: Option<Option<String>>,
    pub position: Option<i64>,
}

/// A section the member sees.
pub fn find(conn: &Connection, a: &Access, id: &str) -> Result<Section, ApiError> {
    if !a.sees_section(id) {
        return Err(ApiError::not_found("section"));
    }
    load(conn, &a.ws.id, id)
}

/// A section as it is now, also one made in this transaction.
fn load(conn: &Connection, ws_id: &str, id: &str) -> Result<Section, ApiError> {
    sections::get(conn, ws_id, id)?.ok_or_else(|| ApiError::not_found("section"))
}

/// Where a section is put: under `parent` or at the top. Configuring there is needed.
fn may_place(a: &Access, parent: Option<&str>) -> Result<(), ApiError> {
    let scope = parent.map_or(Scope::Workspace, |p| Scope::Section(p.to_string()));
    a.require(SECTION_CONFIGURE, &scope)
}

/// A category stands at the top level only; a section may stand anywhere.
fn category_on_top(category: bool, parent: Option<&str>) -> Result<(), ApiError> {
    if category && parent.is_some() {
        return Err(
            ApiError::invalid("invalid_parent", "a category stands at the top level only")
                .field("parent_id"),
        );
    }
    Ok(())
}

fn kind_of(input: Option<&str>) -> Result<&'static str, ApiError> {
    match input {
        None | Some("section") => Ok("section"),
        Some(CATEGORY) => Ok(CATEGORY),
        Some(_) => {
            Err(ApiError::invalid("invalid_kind", "kind is `section` or `category`").field("kind"))
        }
    }
}

fn live_parent(conn: &Connection, a: &Access, parent: Option<&str>) -> Result<(), ApiError> {
    if let Some(p) = parent {
        let s = sections::get(conn, &a.ws.id, p)?
            .filter(|_| a.sees_section(p))
            .ok_or_else(|| {
                ApiError::invalid("invalid_parent", "no such section").field("parent_id")
            })?;
        if s.archived_at.is_some() {
            return Err(
                ApiError::invalid("invalid_parent", "the section is archived").field("parent_id"),
            );
        }
    }
    Ok(())
}

pub fn create(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
    input: CreateInput,
) -> Result<Section, ApiError> {
    let a = access::workspace(conn, env, caller, ws_id, Need::Write)?;
    let name = clean_name(&input.name, "name")?;
    let kind = kind_of(input.kind.as_deref())?;
    category_on_top(kind == CATEGORY, input.parent_id.as_deref())?;
    let place = Place {
        parent_id: input.parent_id,
        position: input.position,
        kind,
    };
    insert(conn, j, &a, name, place, None)
}

/// Where a new section goes, and what it is.
pub struct Place {
    pub parent_id: Option<String>,
    pub position: Option<i64>,
    /// `section` or `category`.
    pub kind: &'static str,
}

/// A new section with the checks of its place: the limit, a live parent and the right to
/// configure there. Also used by templates, inside their one transaction.
pub(super) fn insert(
    conn: &Connection,
    j: &mut Journal,
    a: &Access,
    name: String,
    place: Place,
    template_id: Option<String>,
) -> Result<Section, ApiError> {
    let ws_id = a.ws.id.as_str();
    if sections::count(conn, ws_id)? >= MAX_SECTIONS {
        return Err(ApiError::conflict(
            "limit_reached",
            format!("At most {MAX_SECTIONS} sections in a workspace."),
        ));
    }
    let parent = place.parent_id.as_deref();
    live_parent(conn, a, parent)?;
    may_place(a, parent)?;
    let mut siblings = sections::sibling_ids(conn, ws_id, parent)?;
    let at = super::place(place.position, siblings.len());
    let s = Section {
        id: new_id(),
        workspace_id: ws_id.to_string(),
        parent_id: place.parent_id.clone(),
        name,
        position: at as i64,
        revision: 1,
        created_at: j.now,
        archived_at: None,
        template_id,
        kind: place.kind.to_string(),
    };
    sections::insert(conn, &s)?;
    siblings.insert(at, s.id.clone());
    sections::set_positions(conn, &siblings)?;
    db::access::bump(conn, ws_id)?;
    let mut after = json!({ "name": s.name, "parent_id": s.parent_id, "position": at });
    if let Some(t) = &s.template_id {
        after["template_id"] = json!(t);
    }
    if s.is_category() {
        after["kind"] = json!(CATEGORY);
    }
    j.record(
        conn,
        ws_id,
        &a.member_id,
        Entry {
            entity: "section",
            entity_id: &s.id,
            collection_id: None,
            op: "create",
            before: None,
            after: Some(after),
        },
    )?;
    load(conn, ws_id, &s.id)
}

pub fn update(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
    id: &str,
    input: UpdateInput,
) -> Result<Section, ApiError> {
    let a = access::workspace(conn, env, caller, ws_id, Need::Write)?;
    let old = find(conn, &a, id)?;
    a.require(SECTION_CONFIGURE, &Scope::Section(id.to_string()))?;
    check_revision(old.revision, input.revision)?;
    let name = match &input.name {
        Some(n) => clean_name(n, "name")?,
        None => old.name.clone(),
    };
    let parent = input
        .parent_id
        .clone()
        .unwrap_or_else(|| old.parent_id.clone());
    if parent != old.parent_id {
        category_on_top(old.is_category(), parent.as_deref())?;
        live_parent(conn, &a, parent.as_deref())?;
        may_place(&a, parent.as_deref())?;
        db::access::bump(conn, ws_id)?;
        if let Some(p) = &parent {
            if p == id || sections::ancestors(conn, p)?.iter().any(|x| x == id) {
                return Err(ApiError::invalid(
                    "invalid_parent",
                    "a section cannot move into itself",
                )
                .field("parent_id"));
            }
        }
    }
    let (mut before, mut after) = (Map::new(), Map::new());
    let mut diff = |key: &str, b: Json, a: Json| {
        if b != a {
            before.insert(key.into(), b);
            after.insert(key.into(), a);
        }
    };
    diff("name", json!(old.name), json!(name));
    diff("parent_id", json!(old.parent_id), json!(parent));
    // Place: take it out of the old siblings, put it into the new ones.
    let mut old_siblings = sections::sibling_ids(conn, ws_id, old.parent_id.as_deref())?;
    old_siblings.retain(|s| s != id);
    let mut new_siblings = if parent == old.parent_id {
        old_siblings.clone()
    } else {
        sections::sibling_ids(conn, ws_id, parent.as_deref())?
    };
    let at = match input.position {
        Some(_) => place(input.position, new_siblings.len()),
        None if parent == old.parent_id => (old.position as usize).min(new_siblings.len()),
        None => new_siblings.len(),
    };
    diff("position", json!(old.position), json!(at));
    if after.is_empty() {
        return Ok(old);
    }
    sections::update(conn, id, &name, parent.as_deref())?;
    new_siblings.insert(at, id.to_string());
    if parent != old.parent_id {
        sections::set_positions(conn, &old_siblings)?;
    }
    sections::set_positions(conn, &new_siblings)?;
    j.record(
        conn,
        ws_id,
        &a.member_id,
        Entry {
            entity: "section",
            entity_id: id,
            collection_id: None,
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
) -> Result<Section, ApiError> {
    let a = access::workspace(conn, env, caller, ws_id, Need::Write)?;
    let old = find(conn, &a, id)?;
    a.require(SECTION_CONFIGURE, &Scope::Section(id.to_string()))?;
    match (archive, old.archived_at) {
        (true, Some(_)) => {
            return Err(ApiError::conflict(
                "already_archived",
                "The section is already archived.",
            ))
        }
        (false, None) => {
            return Err(ApiError::conflict(
                "not_archived",
                "The section is not archived.",
            ))
        }
        _ => {}
    }
    if !archive {
        live_parent(conn, &a, old.parent_id.as_deref())?;
    } else if old.is_category() && sections::has_live_children(conn, id)? {
        // Its sections would come up to the top level unseen.
        return Err(ApiError::conflict(
            "category_not_empty",
            "Move the sections out of the category first.",
        ));
    }
    sections::set_archived(conn, id, archive.then_some(j.now))?;
    j.record(
        conn,
        ws_id,
        &a.member_id,
        Entry {
            entity: "section",
            entity_id: id,
            collection_id: None,
            op: if archive { "archive" } else { "restore" },
            before: None,
            after: None,
        },
    )?;
    load(conn, ws_id, id)
}
