//! A block moved from one page of a section to another (docs/025): both pages change in
//! one transaction, so a block is never lost between them nor shown twice. Each page gets
//! its own journal entry, before and after, under the one command.

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::access::{self, Need};
use super::pages::{configure, find, load};
use super::{blocks, check_revision, place, Caller, Entry, Env, Journal};
use crate::db::pages::{self, Page};
use crate::error::ApiError;
use crate::views::PageBlock;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveInput {
    /// Revision of the page the block leaves.
    pub revision: i64,
    /// The page it goes to, in the same section.
    pub to: String,
    pub to_revision: i64,
    /// Its place among the blocks there; the end by default.
    pub at: Option<i64>,
}

/// Where the block is now: its workspace, its page and its place on that page.
pub struct BlockAt<'a> {
    pub ws: &'a str,
    pub page: &'a str,
    pub n: usize,
}

#[derive(Serialize)]
pub struct Moved {
    pub from: Page,
    pub to: Page,
}

pub fn move_block(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    at: BlockAt,
    input: MoveInput,
) -> Result<Moved, ApiError> {
    let BlockAt { ws: ws_id, page, n } = at;
    let a = access::workspace(conn, env, caller, ws_id, Need::Write)?;
    let from = find(conn, &a, page)?;
    let to = find(conn, &a, &input.to)?;
    if to.id == from.id || to.section_id != from.section_id {
        return Err(ApiError::invalid(
            "invalid_page",
            "A block moves to another page of the same section.",
        )
        .field("to"));
    }
    configure(env, &a, &from.section_id)?;
    if from.archived_at.is_some() || to.archived_at.is_some() {
        return Err(ApiError::conflict(
            "page_archived",
            "The page is archived; restore it first.",
        ));
    }
    check_revision(from.revision, input.revision)?;
    check_revision(to.revision, input.to_revision)?;
    if n >= from.blocks.len() {
        return Err(ApiError::not_found("block"));
    }
    let mut left = from.blocks.clone();
    let block = left.remove(n);
    let mut there = to.blocks.clone();
    there.insert(place(input.at, there.len()), block.clone());
    // The block was on a page of this section already: a widget keeps its tables as
    // they were, as it would on its own page.
    let mut known = to.blocks.clone();
    known.push(block);
    blocks::check(conn, &env.reg, &a, &to.section_id, &there, &known)?;
    pages::update(conn, &from.id, &from.name, &left)?;
    pages::update(conn, &to.id, &to.name, &there)?;
    for (page, after) in [(&from, &left), (&to, &there)] {
        record(conn, j, ws_id, &a.member_id, page, after)?;
    }
    Ok(Moved {
        from: load(conn, ws_id, &from.id)?,
        to: load(conn, ws_id, &to.id)?,
    })
}

fn record(
    conn: &Connection,
    j: &mut Journal,
    ws_id: &str,
    member_id: &str,
    page: &Page,
    after: &[PageBlock],
) -> Result<(), ApiError> {
    j.record(
        conn,
        ws_id,
        member_id,
        Entry {
            entity: "page",
            entity_id: &page.id,
            collection_id: None,
            op: "update",
            before: Some(json!({ "blocks": page.blocks })),
            after: Some(json!({ "blocks": after })),
        },
    )?;
    Ok(())
}
