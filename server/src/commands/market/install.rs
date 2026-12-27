//! Installing a build (docs/072): its last version becomes ordinary own structures of
//! the caller, with no link back. A space is a new workspace; a section goes into one of
//! theirs; blocks go onto a page, each table they read replaced by one the caller picks.
//! What was installed where is kept, and the build joins the caller's collection.

use std::collections::BTreeMap;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as Json};

use super::content::{Content, Slot, BLOCKS, SECTION, SPACE};
use super::reads::seen;
use crate::access::atoms::WORKSPACE_CONFIGURE;
use crate::access::Scope;
use crate::commands::access::{self, Need};
use crate::commands::blocks::collection_fields;
use crate::commands::transfer::{self, import, open};
use crate::commands::{clean_name, pages, Caller, Env, Journal};
use crate::db::market::{self, Build};
use crate::db::market_people::{self as people, Install};
use crate::db::{collections, new_id, sections};
use crate::error::ApiError;
use crate::views::PageBlock;

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct InstallInput {
    /// Where a section or blocks go.
    pub workspace: Option<String>,
    /// The page blocks go onto.
    pub page: Option<String>,
    /// The new workspace's or section's name; the build's title by default.
    pub name: Option<String>,
    /// Blocks: the table each slot names → the caller's table.
    #[serde(default)]
    pub targets: BTreeMap<String, String>,
}

fn last(conn: &Connection, b: &Build) -> Result<Content, ApiError> {
    if b.version == 0 {
        return Err(ApiError::conflict(
            "not_published",
            "The build has no published version yet.",
        ));
    }
    let text = market::version_content(conn, &b.id, b.version)?
        .ok_or_else(|| anyhow::anyhow!("build {} has no version {}", b.id, b.version))?;
    Ok(serde_json::from_str(&text).map_err(|e| anyhow::anyhow!("build {}: {e}", b.id))?)
}

fn required<'a>(v: &'a Option<String>, field: &str) -> Result<&'a str, ApiError> {
    v.as_deref().ok_or_else(|| {
        ApiError::invalid("required", "required for this kind of build").field(field)
    })
}

/// Installed rows count from now.
fn fresh_times(c: &mut Content, now: i64) {
    for row in c.tables.values_mut().flatten() {
        if row.contains_key("created_at") {
            row.insert("created_at".into(), json!(now));
        }
    }
}

fn name(input: &InstallInput, caller: &Caller, b: &Build) -> Result<String, ApiError> {
    let lang = caller.user.lang.as_deref().unwrap_or("ru");
    let n = input.name.as_deref().filter(|n| !n.trim().is_empty());
    clean_name(n.unwrap_or(b.title.get(lang)), "name")
}

#[derive(Serialize)]
pub struct Done {
    pub kind: String,
    pub workspace: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
}

pub fn install(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    id: &str,
    input: InstallInput,
) -> Result<Done, ApiError> {
    if caller.read_only {
        return Err(access::read_only());
    }
    let b = seen(conn, env, caller, id)?;
    let mut c = last(conn, &b)?;
    fresh_times(&mut c, j.now);
    let from =
        json!({ "installed_from": { "build": b.id, "version": b.version, "title": b.title } });
    let done = match c.kind.as_str() {
        SPACE => space(conn, j, env, caller, &b, c, &input, from)?,
        SECTION => section(conn, j, env, caller, &b, c, &input, from)?,
        BLOCKS => blocks(conn, j, env, caller, c, &input)?,
        other => return Err(anyhow::anyhow!("build {id} of unknown kind {other}").into()),
    };
    people::installed(
        conn,
        &Install {
            id: &new_id(),
            build_id: &b.id,
            version: b.version,
            workspace_id: &done.workspace,
            section_id: done.section.as_deref(),
            installed_by: &caller.user.public_id,
        },
        j.now,
    )?;
    people::collect(conn, &caller.user.public_id, &b.id, j.now)?;
    Ok(done)
}

#[allow(clippy::too_many_arguments)]
fn space(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    b: &Build,
    c: Content,
    input: &InstallInput,
    from: Json,
) -> Result<Done, ApiError> {
    transfer::may_create(caller)?;
    let name = name(input, caller, b)?;
    let (m, s) = c.split();
    let fresh = open::Fresh {
        workspace: new_id(),
        member: new_id(),
    };
    let o = open::from_structure(&env.reg, m, s, fresh)?;
    let made = import::write(conn, j, env, caller, &o, name, from)?;
    Ok(Done {
        kind: SPACE.into(),
        workspace: made.workspace.id,
        section: None,
        page: None,
    })
}

#[allow(clippy::too_many_arguments)]
fn section(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    b: &Build,
    mut c: Content,
    input: &InstallInput,
    from: Json,
) -> Result<Done, ApiError> {
    let ws = required(&input.workspace, "workspace")?;
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    a.require(WORKSPACE_CONFIGURE, &Scope::Workspace)?;
    let name = name(input, caller, b)?;
    let at = sections::sibling_ids(conn, ws, None)?.len();
    for row in c.tables.get_mut("sections").into_iter().flatten() {
        if row.get("parent_id").is_none_or(Json::is_null) {
            row.insert("name".into(), json!(name));
            row.insert("position".into(), json!(at));
        }
    }
    let (m, s) = c.split();
    let fresh = open::Fresh {
        workspace: ws.to_string(),
        member: a.member_id.clone(),
    };
    let o = open::from_structure(&env.reg, m, s, fresh)?;
    let made = transfer::write_into(conn, j, env, &a, &o, from)?;
    Ok(Done {
        kind: SECTION.into(),
        workspace: ws.to_string(),
        section: made.sections.into_iter().next(),
        page: None,
    })
}

/// The blocks with each slot's table replaced by the caller's.
fn rebound(c: &Content, targets: &BTreeMap<String, String>) -> Result<Vec<PageBlock>, ApiError> {
    let mut text = serde_json::to_string(&c.blocks)?;
    for s in &c.slots {
        let new = targets.get(&s.collection).ok_or_else(|| {
            ApiError::invalid("target_missing", format!("pick a table for «{}»", s.name))
                .field(format!("targets.{}", s.collection))
        })?;
        text = text
            .replace(&s.collection, new)
            .replace(&s.collection.replace('-', ""), &new.replace('-', ""));
    }
    Ok(serde_json::from_str(&text)?)
}

fn blocks(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    c: Content,
    input: &InstallInput,
) -> Result<Done, ApiError> {
    let ws = required(&input.workspace, "workspace")?;
    let page_id = required(&input.page, "page")?;
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    let page = pages::find(conn, &a, page_id)?;
    for (old, new) in &input.targets {
        if !c.slots.iter().any(|s| s.collection == *old) {
            return Err(
                ApiError::invalid("unknown_target", "the build has no such table")
                    .field(format!("targets.{old}")),
            );
        }
        a.find_collection(new)
            .map_err(|e| e.field(format!("targets.{old}")))?;
    }
    let mut list = page.blocks.clone();
    list.extend(rebound(&c, &input.targets)?);
    let update = pages::UpdateInput {
        revision: page.revision,
        name: None,
        position: None,
        blocks: Some(list),
    };
    let p = pages::update(conn, j, env, caller, ws, page_id, update)?;
    Ok(Done {
        kind: BLOCKS.into(),
        workspace: ws.to_string(),
        section: Some(p.section_id),
        page: Some(p.id),
    })
}

/// A slot with the caller's tables that have every field it reads.
#[derive(Serialize)]
pub struct Fit {
    #[serde(flatten)]
    pub slot: Slot,
    pub tables: Vec<Json>,
}

/// For blocks: which of the caller's tables each slot may take on this page.
pub fn fit(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    id: &str,
    ws: &str,
    page_id: &str,
) -> Result<Vec<Fit>, ApiError> {
    let b = seen(conn, env, caller, id)?;
    let c = last(conn, &b)?;
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    let page = pages::find(conn, &a, page_id)?;
    let colls: Vec<_> = collections::list(conn, ws)?
        .into_iter()
        .filter(|x| x.archived_at.is_none() && a.sees_collection(&x.id))
        .collect();
    let mut out = Vec::new();
    for s in c.slots {
        let mut tables = Vec::new();
        for x in &colls {
            if s.in_section && x.section_id != page.section_id {
                continue;
            }
            let have = collection_fields(&env.reg, x)?.list;
            let fits = s.fields.iter().all(|f| {
                have.iter()
                    .any(|h| h.id() == f.id && h.def.type_id == f.type_id)
            });
            if fits {
                tables.push(json!({ "id": x.id, "name": x.name, "section_id": x.section_id }));
            }
        }
        out.push(Fit { slot: s, tables });
    }
    Ok(out)
}
