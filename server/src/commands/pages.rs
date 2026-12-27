//! Section pages: the tabs of a section, each with blocks — views over the section's
//! collections (docs/015). Reading them needs seeing the section; changing them is
//! configuring it.

use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Map, Value as Json};

use super::access::{self, Access, Need};
use super::{blocks, check_revision, clean_name, place, Caller, Entry, Env, Journal};
use crate::access::atoms::SECTION_CONFIGURE;
use crate::access::Scope;
use crate::db::pages::{self, Page};
use crate::db::{new_id, sections};
use crate::error::ApiError;
use crate::locks::Kind;
use crate::views::PageBlock;

pub const MAX_PAGES: usize = 50;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateInput {
    pub name: String,
    pub position: Option<i64>,
    #[serde(default)]
    pub blocks: Vec<PageBlock>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateInput {
    pub revision: i64,
    pub name: Option<String>,
    pub position: Option<i64>,
    pub blocks: Option<Vec<PageBlock>>,
}

/// Pages of the sections the member sees.
pub fn all(conn: &Connection, env: &Env, caller: &Caller, ws: &str) -> Result<Vec<Page>, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    let mut list = pages::list(conn, ws)?;
    list.retain(|p| a.sees_section(&p.section_id));
    Ok(list)
}

/// Pages of one section, archived ones too.
pub fn list(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    section_id: &str,
) -> Result<Vec<Page>, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    super::sections::find(conn, &a, section_id)?;
    Ok(pages::in_section(conn, section_id)?)
}

pub fn get(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    id: &str,
) -> Result<Page, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    find(conn, &a, id)
}

pub(super) fn find(conn: &Connection, a: &Access, id: &str) -> Result<Page, ApiError> {
    pages::get(conn, &a.ws.id, id)?
        .filter(|p| a.sees_section(&p.section_id))
        .ok_or_else(|| ApiError::not_found("page"))
}

/// May the member change this section's pages: the right, and nobody else in its builder.
pub(super) fn configure(env: &Env, a: &Access, section_id: &str) -> Result<(), ApiError> {
    a.require(SECTION_CONFIGURE, &Scope::Section(section_id.to_string()))?;
    super::locks::check(env, a, Kind::Section, section_id)
}

/// The section takes new pages: seen, live, configurable by the member.
fn live_section(conn: &Connection, env: &Env, a: &Access, id: &str) -> Result<(), ApiError> {
    let s = super::sections::find(conn, a, id)?;
    configure(env, a, id)?;
    if s.archived_at.is_some() {
        return Err(ApiError::conflict(
            "section_archived",
            "The section is archived; restore it first.",
        ));
    }
    if s.is_category() {
        return Err(ApiError::invalid(
            "invalid_section",
            "a category holds only sections",
        ));
    }
    Ok(())
}

pub fn create(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
    section_id: &str,
    input: CreateInput,
) -> Result<Page, ApiError> {
    let a = access::workspace(conn, env, caller, ws_id, Need::Write)?;
    live_section(conn, env, &a, section_id)?;
    let name = clean_name(&input.name, "name")?;
    let list = kept(&env.reg, input.blocks, &[]);
    blocks::check(conn, &env.reg, &a, section_id, &list, &[])?;
    insert(conn, j, &a, section_id, name, input.position, list)
}

/// New and changed blocks with what they name from packages copied into them; blocks
/// already on the page stay as they are (docs/070).
fn kept(
    reg: &crate::packages::Registry,
    list: Vec<PageBlock>,
    old: &[PageBlock],
) -> Vec<PageBlock> {
    list.into_iter()
        .map(|b| {
            if old.contains(&b) {
                b
            } else {
                super::block_defs::keep(reg, b)
            }
        })
        .collect()
}

/// A new page without checks of rights and blocks: the caller checked. Also used by
/// templates, inside their one transaction.
pub(super) fn insert(
    conn: &Connection,
    j: &mut Journal,
    a: &Access,
    section_id: &str,
    name: String,
    position: Option<i64>,
    blocks: Vec<PageBlock>,
) -> Result<Page, ApiError> {
    let mut siblings = pages::ids_in_section(conn, section_id)?;
    if siblings.len() >= MAX_PAGES {
        return Err(ApiError::conflict(
            "limit_reached",
            format!("At most {MAX_PAGES} pages in a section."),
        ));
    }
    let at = place(position, siblings.len());
    let p = Page {
        id: new_id(),
        workspace_id: a.ws.id.clone(),
        section_id: section_id.to_string(),
        name,
        position: at as i64,
        blocks,
        revision: 1,
        created_at: j.now,
        archived_at: None,
    };
    pages::insert(conn, &p)?;
    siblings.insert(at, p.id.clone());
    pages::set_positions(conn, &siblings)?;
    let after =
        json!({ "name": p.name, "section_id": p.section_id, "position": at, "blocks": p.blocks });
    j.record(
        conn,
        &a.ws.id,
        &a.member_id,
        Entry {
            entity: "page",
            entity_id: &p.id,
            collection_id: None,
            op: "create",
            before: None,
            after: Some(after),
        },
    )?;
    load(conn, &a.ws.id, &p.id)
}

pub(super) fn load(conn: &Connection, ws_id: &str, id: &str) -> Result<Page, ApiError> {
    pages::get(conn, ws_id, id)?.ok_or_else(|| ApiError::not_found("page"))
}

pub fn update(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
    id: &str,
    input: UpdateInput,
) -> Result<Page, ApiError> {
    let a = access::workspace(conn, env, caller, ws_id, Need::Write)?;
    let old = find(conn, &a, id)?;
    configure(env, &a, &old.section_id)?;
    check_revision(old.revision, input.revision)?;
    let name = match &input.name {
        Some(n) => clean_name(n, "name")?,
        None => old.name.clone(),
    };
    let blocks = match input.blocks {
        Some(b) => {
            let b = kept(&env.reg, b, &old.blocks);
            blocks::check(conn, &env.reg, &a, &old.section_id, &b, &old.blocks)?;
            b
        }
        None => old.blocks.clone(),
    };
    let mut siblings = pages::ids_in_section(conn, &old.section_id)?;
    siblings.retain(|p| p != id);
    let at = match input.position {
        Some(_) => place(input.position, siblings.len()),
        None => (old.position as usize).min(siblings.len()),
    };
    let (mut before, mut after) = (Map::new(), Map::new());
    for (key, b, n) in [
        ("name", json!(old.name), json!(name)),
        ("position", json!(old.position), json!(at)),
        ("blocks", json!(old.blocks), json!(blocks)),
    ] {
        if b != n {
            before.insert(key.into(), b);
            after.insert(key.into(), n);
        }
    }
    if after.is_empty() {
        return Ok(old);
    }
    pages::update(conn, id, &name, &blocks)?;
    siblings.insert(at, id.to_string());
    pages::set_positions(conn, &siblings)?;
    j.record(
        conn,
        ws_id,
        &a.member_id,
        Entry {
            entity: "page",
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
) -> Result<Page, ApiError> {
    let a = access::workspace(conn, env, caller, ws_id, Need::Write)?;
    let old = find(conn, &a, id)?;
    configure(env, &a, &old.section_id)?;
    match (archive, old.archived_at) {
        (true, Some(_)) => {
            return Err(ApiError::conflict(
                "already_archived",
                "The page is already archived.",
            ))
        }
        (false, None) => {
            return Err(ApiError::conflict(
                "not_archived",
                "The page is not archived.",
            ))
        }
        _ => {}
    }
    if !archive
        && sections::get(conn, ws_id, &old.section_id)?.is_some_and(|s| s.archived_at.is_some())
    {
        return Err(ApiError::conflict(
            "section_archived",
            "The section is archived; restore it first.",
        ));
    }
    pages::set_archived(conn, id, archive.then_some(j.now))?;
    j.record(
        conn,
        ws_id,
        &a.member_id,
        Entry {
            entity: "page",
            entity_id: id,
            collection_id: None,
            op: if archive { "archive" } else { "restore" },
            before: None,
            after: None,
        },
    )?;
    load(conn, ws_id, id)
}
