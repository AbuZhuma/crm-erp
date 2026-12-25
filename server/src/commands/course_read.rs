//! Reading the tables of a workspace that implement the interfaces of the package
//! `course` (docs/029). Records are read through the list API, so rights and hidden
//! fields hold as everywhere; the code knows no package that implements them.

use std::collections::HashMap;

use rusqlite::Connection;
use serde::Serialize;
use serde_json::Value as Json;

use super::list;
use super::read::readable_collections;
use super::{Caller, Env};
use crate::error::ApiError;

pub const TOPIC: &str = "course.topic";
pub const WEEK: &str = "course.week";
pub const SLOT: &str = "course.slot";
pub const TEST: &str = "course.test";
pub const MISTAKE: &str = "course.mistake";
pub const PRACTICE: &str = "course.practice";

/// Status options the plan knows (see the interface `course.topic`).
pub const CLOSED: &str = "closed";
pub const RESERVE: &str = "reserve";
pub const REPEAT: &str = "repeat";

#[derive(Serialize, Clone)]
pub struct Rec {
    pub collection: String,
    pub record: Json,
}

/// Records of one table through the list API, every page up to `pages`; a table whose
/// field the member may not read (the list refuses the filter) gives none.
pub(super) fn rows(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    coll: &str,
    params: &[(&str, String)],
    pages: usize,
) -> Result<Vec<Json>, ApiError> {
    let mut p: Vec<(String, String)> = params
        .iter()
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect();
    let mut out = Vec::new();
    for _ in 0..pages {
        let page = match list::records(conn, env, caller, ws, coll, &p) {
            Ok(page) => page,
            Err(e) if e.code == "unknown_field" => return Ok(out),
            Err(e) => return Err(e),
        };
        out.extend(page.items);
        let Some(next) = page.next_cursor else { break };
        p.retain(|(k, _)| k != "cursor");
        p.push(("cursor".into(), next));
    }
    Ok(out)
}

pub(super) fn text<'a>(r: &'a Json, field: &str) -> Option<&'a str> {
    r["fields"][field].as_str()
}

pub(super) fn int(r: &Json, field: &str) -> Option<i64> {
    r["fields"][field].as_i64()
}

pub(super) fn id_of(r: &Json) -> &str {
    r["id"].as_str().unwrap_or_default()
}

/// Tables by interface, in the order of the workspace.
pub(super) struct Tables {
    by: HashMap<&'static str, Vec<String>>,
    pub sessions: Option<String>,
}

pub(super) fn tables(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
) -> Result<Tables, ApiError> {
    let mut by: HashMap<&'static str, Vec<String>> = HashMap::new();
    let mut sessions = None;
    for reach in readable_collections(conn, env, caller, ws)? {
        let c = &reach.coll;
        if c.archived_at.is_some() {
            continue;
        }
        for iface in [TOPIC, WEEK, SLOT, TEST, MISTAKE, PRACTICE] {
            if env.reg.fits(&c.schema_id, iface) {
                by.entry(iface).or_default().push(c.id.clone());
                if iface == PRACTICE && reach.create && sessions.is_none() {
                    sessions = Some(c.id.clone());
                }
            }
        }
    }
    Ok(Tables { by, sessions })
}

impl Tables {
    pub fn of(&self, iface: &str) -> &[String] {
        self.by.get(iface).map(Vec::as_slice).unwrap_or_default()
    }
}

/// Every record of the tables implementing `iface`.
#[allow(clippy::too_many_arguments)]
pub(super) fn all(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    t: &Tables,
    iface: &str,
    params: &[(&str, String)],
    pages: usize,
) -> Result<Vec<Rec>, ApiError> {
    let mut out = Vec::new();
    for coll in t.of(iface) {
        let found = rows(conn, env, caller, ws, coll, params, pages)?;
        out.extend(found.into_iter().map(|record| Rec {
            collection: coll.clone(),
            record,
        }));
    }
    Ok(out)
}
