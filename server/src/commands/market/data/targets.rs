//! Where a package's records go in a workspace (docs/079, parts 4 and 5): each table of
//! the section to the section's table with all its fields, each table of the workspace to
//! one implementing its interface outside the section, and the workspace's weeks.

use chrono::{Duration, NaiveDate};
use rusqlite::Connection;
use serde_json::Value as Json;

use super::answers::parse_date;
use super::weeks::week_of;
use super::{Pack, Table};
use crate::commands::access::Access;
use crate::commands::blocks::collection_fields;
use crate::commands::Env;
use crate::db::collections::{self, Collection};
use crate::db::own_tables;
use crate::db::record_list::{self, Deleted, ListQuery};
use crate::error::ApiError;
use crate::packages::own;

pub const PERIOD: &str = "core.period";

/// The table each of the package's goes to; `None`: a workspace's table the workspace
/// does not have, its records left out.
pub struct Targets {
    pub to: Vec<(String, Option<Collection>)>,
    /// Section tables that already have records.
    pub not_empty: Vec<String>,
}

impl Targets {
    pub fn of(&self, key: &str) -> Option<&Collection> {
        self.to
            .iter()
            .find(|(k, _)| k == key)
            .and_then(|(_, c)| c.as_ref())
    }
}

fn fields_of(env: &Env, c: &Collection) -> Result<Vec<(String, String)>, ApiError> {
    Ok(collection_fields(&env.reg, c)?
        .list
        .iter()
        .map(|f| (f.id().to_string(), f.def.type_id.clone()))
        .collect())
}

fn overlap(t: &Table, have: &[(String, String)]) -> usize {
    t.fields
        .iter()
        .filter(|f| have.iter().any(|(id, ty)| *id == f.id && *ty == f.type_id))
        .count()
}

pub fn live_tables(conn: &Connection, a: &Access) -> Result<Vec<Collection>, ApiError> {
    Ok(collections::list(conn, &a.ws.id)?
        .into_iter()
        .filter(|c| c.archived_at.is_none() && a.sees_collection(&c.id))
        .collect())
}

pub fn find(
    conn: &Connection,
    env: &Env,
    a: &Access,
    pack: &Pack,
    section: &str,
) -> Result<Targets, ApiError> {
    let colls = live_tables(conn, a)?;
    let mut to = Vec::new();
    let mut not_empty = Vec::new();
    for t in &pack.tables {
        let mut best: Option<(usize, bool, &Collection)> = None;
        for c in &colls {
            let inside = c.section_id == section;
            let fits = match &t.interface {
                None => inside,
                Some(i) => !inside && env.reg.fits_collection(c, i),
            };
            if !fits {
                continue;
            }
            let have = fields_of(env, c)?;
            let n = overlap(t, &have);
            if t.interface.is_none() && n < t.fields.len() {
                continue;
            }
            let named = c.name == t.name;
            if best.is_none_or(|(bn, bnamed, _)| (n, named) > (bn, bnamed)) {
                best = Some((n, named, c));
            }
        }
        if t.interface.is_none() && best.is_none() {
            return Err(ApiError::conflict(
                "no_table",
                format!("The section has no table with every field of «{}».", t.name),
            ));
        }
        let chosen = best.map(|(_, _, c)| c.clone());
        if let (None, Some(c)) = (&t.interface, &chosen) {
            let schema = own::schema_of(&env.reg, c)
                .ok_or_else(|| anyhow::anyhow!("no schema {}", c.schema_id))?;
            if own_tables::live(conn, &schema.table, &c.id)? > 0 {
                not_empty.push(c.name.clone());
            }
        }
        to.push((t.key.clone(), chosen));
    }
    Ok(Targets { to, not_empty })
}

/// The workspace's weeks: their table, the fields of number, start and end, the Monday
/// of its week 1, and the last number there is.
pub struct Periods {
    pub table: Collection,
    pub number: String,
    pub start: String,
    pub end: String,
    pub first: Option<NaiveDate>,
    pub last: i64,
}

impl Periods {
    /// The workspace's week of the plan's week 1, less one; `None` before its weeks.
    pub fn offset(&self, start: NaiveDate) -> Option<i64> {
        match self.first {
            Some(first) => Some(week_of(start, first) - 1).filter(|n| *n >= 0),
            None => Some(0),
        }
    }

    /// The Monday of the workspace's week `n`, for a plan starting on `start`.
    pub fn monday(&self, n: i64, start: NaiveDate) -> NaiveDate {
        self.first.unwrap_or(start) + Duration::days((n - 1) * 7)
    }
}

pub fn periods(
    conn: &Connection,
    env: &Env,
    a: &Access,
    section: &str,
) -> Result<Periods, ApiError> {
    let colls = live_tables(conn, a)?;
    let mut list: Vec<&Collection> = colls
        .iter()
        .filter(|c| env.reg.fits_collection(c, PERIOD))
        .collect();
    list.sort_by_key(|c| c.section_id == section);
    let c = list.first().ok_or_else(|| {
        ApiError::conflict(
            "no_weeks",
            "The workspace has no table of weeks (interface «Period»); install the section «План» first.",
        )
    })?;
    let schema =
        own::schema_of(&env.reg, c).ok_or_else(|| anyhow::anyhow!("no schema {}", c.schema_id))?;
    let iface = env
        .reg
        .interfaces
        .get(PERIOD)
        .ok_or_else(|| anyhow::anyhow!("no {PERIOD}"))?;
    let name = |id: &str| -> Result<String, ApiError> {
        iface
            .fields
            .iter()
            .find(|f| f.id == id)
            .and_then(|need| schema.field_for(need))
            .map(|f| f.id().to_string())
            .ok_or_else(|| anyhow::anyhow!("{PERIOD} without {id}").into())
    };
    let (number, start, end) = (name("number")?, name("start")?, name("end")?);
    let q = ListQuery {
        collection_id: c.id.clone(),
        filters: Vec::new(),
        sort: None,
        desc: false,
        after: None,
        limit: 5000,
        deleted: Deleted::Exclude,
        owners: None,
    };
    let mut first = None;
    let mut last = 0;
    let mut lowest = i64::MAX;
    for r in record_list::list(conn, &schema, &q)? {
        let Some(n) = r.fields.get(&number).and_then(Json::as_i64) else {
            continue;
        };
        last = last.max(n);
        let s = r
            .fields
            .get(&start)
            .and_then(Json::as_str)
            .and_then(parse_date);
        if let (Some(s), true) = (s, n >= 1 && n < lowest) {
            lowest = n;
            first = Some(s - Duration::days((n - 1) * 7));
        }
    }
    Ok(Periods {
        table: (*c).clone(),
        number,
        start,
        end,
        first,
        last,
    })
}
