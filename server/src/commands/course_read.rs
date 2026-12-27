//! Reading the tables of a workspace that implement the interfaces of the package
//! `course` (docs/029). Records are read through the list API, so rights and hidden
//! fields hold as everywhere; the code knows no package that implements them.

use std::collections::HashMap;

use rusqlite::Connection;
use serde::Serialize;
use serde_json::Value as Json;

use super::list;
use super::read::readable_collections;
use super::today::COUNTDOWN;
use super::{Caller, Env};
use crate::error::ApiError;

pub const TOPIC: &str = "core.track_item";
pub const WEEK: &str = "core.period";
pub const SLOT: &str = "core.slot";
pub const TEST: &str = "core.check";
pub const MISTAKE: &str = "core.review_item";
pub const PRACTICE: &str = "core.practice";

/// Status options the plan knows (see the interface `core.track_item`).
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

/// Tables by interface, in the order of the workspace, and the section of each.
pub(super) struct Tables {
    by: HashMap<&'static str, Vec<String>>,
    /// The first sessions table the member may add to, and such a table by section.
    pub sessions: Option<String>,
    pub sessions_in: HashMap<String, String>,
    pub section_of: HashMap<String, String>,
    /// Countdowns that are not tests of the plan: exams and the like.
    pub dates: Vec<String>,
}

pub(super) fn tables(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
) -> Result<Tables, ApiError> {
    let mut by: HashMap<&'static str, Vec<String>> = HashMap::new();
    let mut sessions = None;
    let mut sessions_in = HashMap::new();
    let mut section_of = HashMap::new();
    let mut dates = Vec::new();
    for reach in readable_collections(conn, env, caller, ws)? {
        let c = &reach.coll;
        if c.archived_at.is_some() {
            continue;
        }
        if env.reg.fits_collection(c, COUNTDOWN) && !env.reg.fits_collection(c, TEST) {
            dates.push(c.id.clone());
        }
        for iface in [TOPIC, WEEK, SLOT, TEST, MISTAKE, PRACTICE] {
            if env.reg.fits_collection(c, iface) {
                by.entry(iface).or_default().push(c.id.clone());
                section_of.insert(c.id.clone(), c.section_id.clone());
                if iface == PRACTICE && reach.create {
                    sessions.get_or_insert_with(|| c.id.clone());
                    sessions_in
                        .entry(c.section_id.clone())
                        .or_insert_with(|| c.id.clone());
                }
            }
        }
    }
    Ok(Tables {
        by,
        sessions,
        sessions_in,
        section_of,
        dates,
    })
}

impl Tables {
    pub fn of(&self, iface: &str) -> &[String] {
        self.by.get(iface).map(Vec::as_slice).unwrap_or_default()
    }

    /// The section of a record's table.
    pub fn section(&self, r: &Rec) -> &str {
        self.section_of
            .get(&r.collection)
            .map(String::as_str)
            .unwrap_or_default()
    }

    /// Whether a section has a table of `iface`.
    pub fn has_in(&self, iface: &str, section: &str) -> bool {
        self.of(iface)
            .iter()
            .any(|c| self.section_of.get(c).is_some_and(|s| s == section))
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
