//! A checked structure written into a workspace that exists (docs/072): sections of a
//! build of the marketplace, with new IDs, beside what is there. The rows go in as a
//! workspace file's do; each new entity gets its entry in the journal, so open clients
//! see it, and the rules that came start after the install.

use std::collections::HashSet;

use rusqlite::Connection;
use serde::Serialize;
use serde_json::{json, Value as Json};

use super::format::Problems;
use super::import::{own_tables, structure};
use super::open::Opened;
use crate::commands::access::Access;
use crate::commands::{timers, Entry, Env, Journal, MAX_SECTIONS};
use crate::db::transfer::{self, Row};
use crate::db::{rules as db_rules, sections, workspaces};
use crate::error::ApiError;

#[derive(Serialize)]
pub struct Installed {
    /// The top sections made, in their order.
    pub sections: Vec<String>,
    pub collections: usize,
    pub pages: usize,
    pub rules: usize,
}

/// The new IDs of a table's rows.
fn new_ids(o: &Opened, table: &str) -> Vec<(String, Row)> {
    o.structure
        .tables
        .get(table)
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let old = r.get("id")?.as_str()?;
            Some((o.ids.get(old)?.to_string(), r.clone()))
        })
        .collect()
}

fn name(row: &Row) -> Json {
    row.get("name").cloned().unwrap_or(Json::Null)
}

/// An entry for each new entity; the first section's carries where it came from.
fn journal(
    conn: &Connection,
    j: &mut Journal,
    a: &Access,
    o: &Opened,
    from: Json,
) -> Result<(), ApiError> {
    let mut from = Some(from);
    for (table, entity) in [
        ("sections", "section"),
        ("collections", "collection"),
        ("pages", "page"),
        ("forms", "form"),
        ("rules", "rule"),
    ] {
        for (id, row) in new_ids(o, table) {
            let coll = match table {
                "collections" => Some(id.clone()),
                "forms" => row
                    .get("collection_id")
                    .and_then(Json::as_str)
                    .and_then(|c| o.ids.get(c))
                    .map(str::to_string),
                _ => None,
            };
            let e = Entry {
                entity,
                entity_id: &id,
                collection_id: coll.as_deref(),
                op: "create",
                before: None,
                after: Some(json!({ "name": name(&row) })),
            };
            let meta = if table == "sections" {
                from.take()
            } else {
                None
            };
            j.record_with(conn, &a.ws.id, &a.member_id, e, meta)?;
        }
    }
    Ok(())
}

/// Write the opened structure into the member's workspace. Its top sections already have
/// their places among the sections there.
pub fn write_into(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    a: &Access,
    o: &Opened,
    from: Json,
) -> Result<Installed, ApiError> {
    let ws = a.ws.id.as_str();
    let count = |t: &str| o.structure.tables.get(t).map_or(0, Vec::len);
    if sections::count(conn, ws)? + count("sections") as i64 > MAX_SECTIONS {
        return Err(ApiError::conflict(
            "limit_reached",
            format!("At most {MAX_SECTIONS} sections in a workspace."),
        ));
    }
    let mut p = Problems::default();
    structure(conn, o, ws, j.now, &mut p)?;
    if p.is_empty() {
        let made: HashSet<String> = new_ids(o, "collections")
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        own_tables(conn, env, ws, Some(&made), &mut p)?;
        for m in crate::commands::own_logic::problems(conn, &env.reg, ws)? {
            p.add("own processes, actions and rules", m);
        }
    }
    if !p.is_empty() {
        return Err(p.into_error());
    }
    crate::db::access::bump(conn, ws)?;
    journal(conn, j, a, o, from)?;
    let rules: Vec<String> = new_ids(o, "rules").into_iter().map(|(id, _)| id).collect();
    let seq = workspaces::get(conn, ws)?.map_or(0, |w| w.last_seq);
    transfer::start_rules_from(conn, &rules, seq)?;
    for r in db_rules::list(conn, ws)?
        .iter()
        .filter(|r| rules.contains(&r.id))
    {
        timers::plan_schedule(conn, &env.reg, r, j.now)?;
    }
    let tops = new_ids(o, "sections")
        .into_iter()
        .filter(|(_, r)| r.get("parent_id").is_none_or(Json::is_null))
        .map(|(id, _)| id)
        .collect();
    Ok(Installed {
        sections: tops,
        collections: count("collections"),
        pages: count("pages"),
        rules: rules.len(),
    })
}
