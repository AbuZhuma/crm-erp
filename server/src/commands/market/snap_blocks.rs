//! Blocks of a page as a build (docs/072). Each block keeps whole what it shows (a ready
//! view or widget is copied, an own form becomes the block's form), and the tables it
//! reads become slots: whoever installs the blocks picks one of their tables for each.

use std::collections::HashMap;

use rusqlite::Connection;

use super::content::{Content, Slot, BLOCKS, FORMAT};
use crate::access::atoms::SECTION_CONFIGURE;
use crate::access::Scope;
use crate::commands::access::Access;
use crate::commands::block_defs::keep;
use crate::commands::blocks::collection_fields;
use crate::commands::own_fields::checks::block_shows;
use crate::commands::transfer::format::FieldSig;
use crate::commands::Env;
use crate::db::collections::{self, Collection};
use crate::db::forms;
use crate::error::ApiError;
use crate::views::PageBlock;

/// The tables a block reads.
fn reads(b: &PageBlock) -> Vec<(&str, bool)> {
    match b {
        PageBlock::View(v) => vec![(v.collection.as_str(), true)],
        PageBlock::Widget(w) => w.targets.values().map(|c| (c.as_str(), false)).collect(),
    }
}

/// The blocks picked, kept whole: what they name in this workspace only, its tables.
fn whole(
    conn: &Connection,
    env: &Env,
    ws: &str,
    picked: Vec<PageBlock>,
) -> Result<Vec<PageBlock>, ApiError> {
    let forms: HashMap<String, forms::Form> = forms::list(conn, ws)?
        .into_iter()
        .map(|f| (f.id.clone(), f))
        .collect();
    Ok(picked
        .into_iter()
        .map(|b| match keep(&env.reg, b) {
            PageBlock::View(mut v) => {
                if let Some(f) = v.form.as_deref().and_then(|id| forms.get(id)) {
                    v.groups = Some(f.groups.clone());
                    v.form = None;
                }
                PageBlock::View(v)
            }
            PageBlock::Widget(mut w) => {
                w.skip.clear();
                PageBlock::Widget(w)
            }
        })
        .collect())
}

fn slot(
    env: &Env,
    c: &Collection,
    blocks: &[PageBlock],
    in_section: bool,
) -> Result<Slot, ApiError> {
    let fields = collection_fields(&env.reg, c)?
        .list
        .iter()
        .filter(|f| blocks.iter().any(|b| block_shows(b, &c.id, f.id())))
        .map(|f| FieldSig {
            id: f.id().to_string(),
            type_id: f.def.type_id.clone(),
        })
        .collect();
    Ok(Slot {
        collection: c.id.clone(),
        name: c.name.clone(),
        schema: c.schema_id.clone(),
        in_section,
        fields,
    })
}

/// Blocks of a page: those at `which`, or all of them.
pub fn blocks(
    conn: &Connection,
    env: &Env,
    a: &Access,
    page_id: &str,
    which: Option<&[usize]>,
) -> Result<Content, ApiError> {
    let page = crate::commands::pages::find(conn, a, page_id)?;
    a.require(SECTION_CONFIGURE, &Scope::Section(page.section_id.clone()))?;
    let picked: Vec<PageBlock> = match which {
        None => page.blocks.clone(),
        Some(ix) => {
            let mut out = Vec::new();
            for (n, i) in ix.iter().enumerate() {
                let b = page.blocks.get(*i).ok_or_else(|| {
                    ApiError::invalid("invalid_block", "the page has no such block")
                        .field(format!("from.blocks.{n}"))
                })?;
                out.push(b.clone());
            }
            out
        }
    };
    if picked.is_empty() {
        return Err(ApiError::invalid("no_blocks", "pick at least one block").field("from.blocks"));
    }
    let blocks = whole(conn, env, &a.ws.id, picked)?;
    let colls: HashMap<String, Collection> = collections::list(conn, &a.ws.id)?
        .into_iter()
        .map(|c| (c.id.clone(), c))
        .collect();
    let mut slots: Vec<Slot> = Vec::new();
    for b in &blocks {
        for (id, view) in reads(b) {
            if let Some(s) = slots.iter_mut().find(|s| s.collection == id) {
                s.in_section |= view;
                continue;
            }
            let c = colls
                .get(id)
                .ok_or_else(|| anyhow::anyhow!("block names collection {id} that is not here"))?;
            slots.push(slot(env, c, &blocks, view)?);
        }
    }
    Ok(Content {
        format: FORMAT.into(),
        kind: BLOCKS.into(),
        name: page.name.clone(),
        workspace: a.ws.id.clone(),
        members: Vec::new(),
        schemas: Default::default(),
        tables: Default::default(),
        blocks,
        slots,
        data: None,
    })
}
