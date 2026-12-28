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
use crate::db::collections::Collection;
use crate::error::ApiError;

pub const TOPIC: &str = "core.track_item";
pub const WEEK: &str = "core.period";
pub const TEST: &str = "core.check";
pub const MISTAKE: &str = "core.review_item";
pub const PRACTICE: &str = "core.practice";

/// Status options the plan knows (see the interface `core.track_item`).
pub const CLOSED: &str = "closed";
pub const RESERVE: &str = "reserve";

/// Fields of a track item a table may hold under codes of its own (docs/078, 083).
pub const DATE: &str = "date";
pub const CLOSED_ON: &str = "closed_on";
const ROLES: [&str; 2] = [DATE, CLOSED_ON];

#[derive(Serialize, Clone)]
pub struct Rec {
    pub collection: String,
    pub record: Json,
}

/// The code table `c` holds interface field `need` under: a field of that code, else
/// the field playing it (docs/078), else the code itself.
pub(super) fn code_in(env: &Env, c: &Collection, need: &str) -> String {
    let Some(schema) = crate::packages::own::schema_of(&env.reg, c) else {
        return need.to_string();
    };
    if schema.field(need).is_some() {
        return need.to_string();
    }
    schema
        .fields
        .iter()
        .find(|f| f.def.options.role.as_deref() == Some(need))
        .map_or_else(|| need.to_string(), |f| f.def.id.clone())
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
    /// A track item table's own code of an interface field it holds under another code.
    codes: HashMap<(String, &'static str), String>,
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
    let mut codes = HashMap::new();
    for reach in readable_collections(conn, env, caller, ws)? {
        let c = &reach.coll;
        if c.archived_at.is_some() {
            continue;
        }
        if env.reg.fits_collection(c, TOPIC) {
            for need in ROLES {
                let code = code_in(env, c, need);
                if code != need {
                    codes.insert((c.id.clone(), need), code);
                }
            }
        }
        if env.reg.fits_collection(c, COUNTDOWN) && !env.reg.fits_collection(c, TEST) {
            dates.push(c.id.clone());
        }
        for iface in [TOPIC, WEEK, TEST, MISTAKE, PRACTICE] {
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
        codes,
    })
}

impl Tables {
    /// The code a table holds an interface field under: its own, or the field's.
    pub fn code<'a>(&'a self, coll: &str, need: &'static str) -> &'a str {
        self.codes
            .get(&(coll.to_string(), need))
            .map_or(need, String::as_str)
    }

    /// A text value of a record by the interface's code.
    pub fn text<'a>(&self, r: &'a Rec, need: &'static str) -> Option<&'a str> {
        r.record["fields"][self.code(&r.collection, need)].as_str()
    }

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
