//! Section commands: create, update (name, place in the tree), archive, restore.

use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Map, Value as Json};

use super::access::{self, Need};
use super::{
    check_revision, clean_name, double_option, place, Caller, Entry, Journal, MAX_SECTIONS,
};
use crate::db::new_id;
use crate::db::sections::{self, Section};
use crate::error::ApiError;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateInput {
    pub name: String,
    pub parent_id: Option<String>,
    pub position: Option<i64>,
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

pub fn find(conn: &Connection, ws_id: &str, id: &str) -> Result<Section, ApiError> {
    sections::get(conn, ws_id, id)?.ok_or_else(|| ApiError::not_found("section"))
}

fn live_parent(conn: &Connection, ws_id: &str, parent: Option<&str>) -> Result<(), ApiError> {
    if let Some(p) = parent {
        let s = sections::get(conn, ws_id, p)?.ok_or_else(|| {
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
    caller: &Caller,
    ws_id: &str,
    input: CreateInput,
) -> Result<Section, ApiError> {
    let a = access::workspace(conn, caller, ws_id, Need::Write)?;
    let name = clean_name(&input.name, "name")?;
    if sections::count(conn, ws_id)? >= MAX_SECTIONS {
        return Err(ApiError::conflict(
            "limit_reached",
            format!("At most {MAX_SECTIONS} sections in a workspace."),
        ));
    }
    let parent = input.parent_id.as_deref();
    live_parent(conn, ws_id, parent)?;
    let mut siblings = sections::sibling_ids(conn, ws_id, parent)?;
    let at = place(input.position, siblings.len());
    let s = Section {
        id: new_id(),
        workspace_id: ws_id.to_string(),
        parent_id: input.parent_id.clone(),
        name,
        position: at as i64,
        revision: 1,
        created_at: j.now,
        archived_at: None,
    };
    sections::insert(conn, &s)?;
    siblings.insert(at, s.id.clone());
    sections::set_positions(conn, &siblings)?;
    let after = json!({ "name": s.name, "parent_id": s.parent_id, "position": at });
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
    find(conn, ws_id, &s.id)
}

pub fn update(
    conn: &Connection,
    j: &mut Journal,
    caller: &Caller,
    ws_id: &str,
    id: &str,
    input: UpdateInput,
) -> Result<Section, ApiError> {
    let a = access::workspace(conn, caller, ws_id, Need::Write)?;
    let old = find(conn, ws_id, id)?;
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
        live_parent(conn, ws_id, parent.as_deref())?;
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
    find(conn, ws_id, id)
}

pub fn set_archived(
    conn: &Connection,
    j: &mut Journal,
    caller: &Caller,
    ws_id: &str,
    id: &str,
    archive: bool,
) -> Result<Section, ApiError> {
    let a = access::workspace(conn, caller, ws_id, Need::Write)?;
    let old = find(conn, ws_id, id)?;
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
        live_parent(conn, ws_id, old.parent_id.as_deref())?;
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
    find(conn, ws_id, id)
}
