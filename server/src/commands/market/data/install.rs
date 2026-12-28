//! A data package put into a section (docs/079, part 5), and its preview: the same work
//! without writing. Only into empty tables of the section; the workspace's weeks grow to
//! the end of the plan; every record goes through the usual checks and journal.

use std::collections::{BTreeMap, HashSet};

use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Map, Value as Json};

use super::answers::{self, Answers};
use super::apply::{self, Applied};
use super::targets::{self, Periods, Targets};
use super::{Pack, Plan};
use crate::access::atoms::RECORDS_CREATE;
use crate::access::Scope;
use crate::commands::access::{self, Access, Need};
use crate::commands::market::content::Content;
use crate::commands::records::{insert, CreateInput};
use crate::commands::{metrics::tz_of, values, Caller, Env, Journal};
use crate::db::new_id;
use crate::error::ApiError;

/// A package to put in with a section, and its answers.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DataChoice {
    pub build: String,
    #[serde(default)]
    pub answers: Map<String, Json>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct PreviewInput {
    pub workspace: Option<String>,
    pub section: Option<String>,
    #[serde(default)]
    pub answers: Map<String, Json>,
}

fn parts(c: &Content) -> Result<(&Pack, &Plan), ApiError> {
    let pack = c
        .data
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("a data build without data"))?;
    let plan = pack.plan.as_ref().ok_or_else(|| {
        ApiError::conflict("no_plan", "The author has not set the package's form yet.")
    })?;
    Ok((pack, plan))
}

fn read(caller: &Caller, plan: &Plan, given: &Map<String, Json>) -> Result<Answers, ApiError> {
    let today = chrono::Utc::now()
        .with_timezone(&tz_of(caller))
        .date_naive();
    answers::read(&plan.form, given, today)
}

fn before_weeks() -> ApiError {
    ApiError::conflict(
        "before_weeks",
        "The plan would start before the first week of the workspace.",
    )
    .field("answers")
}

/// The answers applied with the workspace's numbering of weeks.
fn applied(
    pack: &Pack,
    plan: &Plan,
    a: &Answers,
    p: Option<&Periods>,
) -> Result<Applied, ApiError> {
    let offset = match p {
        Some(p) => {
            let start = apply::weeks(plan, a, 0)?.start;
            p.offset(start).ok_or_else(before_weeks)?
        }
        None => 0,
    };
    apply::apply(pack, plan, a, offset)
}

/// What the package would become: the plan's dates, hours and reserve, the records by
/// table; with a workspace, the weeks it adds; with its section too, what stands in the way.
pub fn preview(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    c: &Content,
    input: &PreviewInput,
) -> Result<Json, ApiError> {
    let (pack, plan) = parts(c)?;
    let a = read(caller, plan, &input.answers)?;
    let mut problems = Vec::new();
    let mut skipped = Vec::new();
    let mut p = None;
    if let Some(ws) = &input.workspace {
        let acc = access::workspace(conn, env, caller, ws, Need::Read)?;
        let section = input.section.as_deref().unwrap_or_default();
        if !section.is_empty() {
            match targets::find(conn, env, &acc, pack, section) {
                Ok(t) => {
                    if !t.not_empty.is_empty() {
                        problems.push(json!({ "code": "not_empty", "tables": t.not_empty }));
                    }
                    skipped = missing(pack, &t);
                }
                Err(e) => problems.push(json!({ "code": e.code, "message": e.message })),
            }
        }
        match targets::periods(conn, env, &acc, section) {
            Ok(x) => p = Some(x),
            Err(e) => problems.push(json!({ "code": e.code })),
        }
    }
    // Dates that do not fit the plan or the workspace's weeks are told like the rest, so
    // the person sees everything that stands in the way at once.
    let done = match applied(pack, plan, &a, p.as_ref()) {
        Ok(d) => Some(d),
        Err(e) => {
            problems.push(json!({ "code": e.code, "message": e.message }));
            None
        }
    };
    let added = match (&done, &p) {
        (Some(d), Some(p)) => weeks_needed(d, p).len(),
        _ => 0,
    };
    Ok(json!({
        "answers": a.0,
        "summary": done.map(|d| d.summary),
        "weeks_added": added,
        "skipped": skipped,
        "problems": problems,
    }))
}

/// Workspace tables the package names that the workspace does not have.
fn missing(pack: &Pack, t: &Targets) -> Vec<String> {
    pack.tables
        .iter()
        .filter(|x| x.interface.is_some() && t.of(&x.key).is_none())
        .map(|x| x.name.clone())
        .collect()
}

/// Week numbers to add for the plan to have all its weeks.
fn weeks_needed(done: &Applied, p: &Periods) -> Vec<i64> {
    let w = &done.weeks;
    let last = done.summary.weeks.max(w.exam_week.unwrap_or(0)) + w.offset;
    (p.last + 1..=last).collect()
}

/// Where a package goes: a workspace and its section.
pub struct Place<'a> {
    pub workspace: &'a str,
    pub section: &'a str,
}

/// The package's records into the section of the workspace.
pub fn install(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    c: &Content,
    at: Place,
    given: &Map<String, Json>,
) -> Result<usize, ApiError> {
    let Place {
        workspace: ws,
        section,
    } = at;
    let (pack, plan) = parts(c)?;
    let acc = access::workspace(conn, env, caller, ws, Need::Write)?;
    let a = read(caller, plan, given)?;
    let t = targets::find(conn, env, &acc, pack, section)?;
    if !t.not_empty.is_empty() {
        return Err(ApiError::conflict(
            "not_empty",
            format!(
                "Data goes only into empty tables; these have records: {}.",
                t.not_empty.join(", ")
            ),
        ));
    }
    let p = targets::periods(conn, env, &acc, section)?;
    let done = applied(pack, plan, &a, Some(&p))?;
    let start = done.weeks.start;
    for n in weeks_needed(&done, &p) {
        let monday = p.monday(n, start);
        let mut fields = Map::new();
        fields.insert(p.number.clone(), json!(n));
        fields.insert(p.start.clone(), json!(monday.to_string()));
        fields.insert(
            p.end.clone(),
            json!((monday + chrono::Duration::days(6)).to_string()),
        );
        write(conn, j, env, &acc, &p.table.id, new_id(), fields)?;
    }
    let ids: BTreeMap<String, String> = done
        .tables
        .iter()
        .flat_map(|o| &o.records)
        .map(|r| (r.id.clone(), new_id()))
        .collect();
    let mut count = 0;
    // Tables referring to others come after them.
    let mut order: Vec<&apply::Out> = done.tables.iter().collect();
    order.sort_by_key(|o| {
        pack.tables
            .iter()
            .find(|x| x.key == o.key)
            .is_some_and(|x| x.fields.iter().any(|f| f.type_id == "core.ref"))
    });
    for out in order {
        let Some(coll) = t.of(&out.key) else { continue };
        acc.require(RECORDS_CREATE, &Scope::Collection(coll.id.clone()))?;
        let tv = values::load(conn, &env.reg, ws, &coll.id)?;
        let have: HashSet<(String, String)> = tv
            .schema
            .fields
            .iter()
            .map(|f| (f.id().to_string(), f.def.type_id.clone()))
            .collect();
        let table = pack
            .tables
            .iter()
            .find(|x| x.key == out.key)
            .ok_or_else(|| anyhow::anyhow!("table {}", out.key))?;
        for r in &out.records {
            let mut fields = Map::new();
            for (k, v) in &r.fields {
                let Some(ty) = table.type_of(k) else { continue };
                if !have.contains(&(k.clone(), ty.to_string())) {
                    continue;
                }
                let v = match (ty, v.as_str()) {
                    ("core.ref", Some(old)) => ids.get(old).map_or(Json::Null, |n| json!(n)),
                    _ => v.clone(),
                };
                fields.insert(k.clone(), v);
            }
            insert(
                conn,
                j,
                &env.reg,
                &acc,
                &tv,
                &CreateInput {
                    id: Some(ids[&r.id].clone()),
                    fields,
                    extra: Map::new(),
                },
            )?;
            count += 1;
        }
    }
    Ok(count)
}

fn write(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    a: &Access,
    coll: &str,
    id: String,
    fields: Map<String, Json>,
) -> Result<(), ApiError> {
    a.require(RECORDS_CREATE, &Scope::Collection(coll.to_string()))?;
    let t = values::load(conn, &env.reg, &a.ws.id, coll)?;
    insert(
        conn,
        j,
        &env.reg,
        a,
        &t,
        &CreateInput {
            id: Some(id),
            fields,
            extra: Map::new(),
        },
    )?;
    Ok(())
}
