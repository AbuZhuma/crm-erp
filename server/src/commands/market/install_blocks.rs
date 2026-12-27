//! Blocks of a build put onto a page (docs/072): each table they read is replaced by one
//! of the caller's that has every field the blocks show.

use std::collections::BTreeMap;

use rusqlite::Connection;
use serde::Serialize;
use serde_json::{json, Value as Json};

use super::content::{Content, Slot, BLOCKS};
use super::install::{last, required, Done, InstallInput};
use super::reads::seen;
use crate::commands::access::{self, Need};
use crate::commands::block_defs::Shown;
use crate::commands::blocks::collection_fields;
use crate::commands::{pages, Caller, Env, Journal};
use crate::db::collections;
use crate::error::ApiError;
use crate::packages::Registry;
use crate::views::PageBlock;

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

pub(super) fn blocks(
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
    for s in c.slots.clone() {
        let mut tables = Vec::new();
        for x in &colls {
            if s.in_section && x.section_id != page.section_id {
                continue;
            }
            let have = collection_fields(&env.reg, x)?.list;
            let fits = s.fields.iter().all(|f| {
                have.iter()
                    .any(|h| h.id() == f.id && h.def.type_id == f.type_id)
            }) && requires(&env.reg, &c, &s.collection)
                .iter()
                .all(|r| env.reg.fits_collection(x, r));
            if fits {
                tables.push(json!({ "id": x.id, "name": x.name, "section_id": x.section_id }));
            }
        }
        out.push(Fit { slot: s, tables });
    }
    Ok(out)
}

/// What the widgets of a build ask of the table that stands for `coll`: the schema or
/// interface each target bound to it requires, as saving the page will check.
fn requires(reg: &Registry, c: &Content, coll: &str) -> Vec<String> {
    let mut out = Vec::new();
    for b in &c.blocks {
        let PageBlock::Widget(w) = b else { continue };
        let Some(shown) = Shown::of(reg, w) else {
            continue;
        };
        for t in &shown.def.targets {
            if w.targets.get(&t.key).map(String::as_str) == Some(coll) {
                out.push(t.requires.clone());
            }
        }
    }
    out
}
