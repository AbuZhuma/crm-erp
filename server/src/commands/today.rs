//! «Сегодня» (docs/023): everything of one day from every table of the workspace that
//! implements an interface of the package `today` and that the member reads. It knows no
//! package that implements them. Records are read through the list API, so rights, hidden
//! fields and whose records one sees hold as everywhere.

use chrono::Duration;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value as Json};

use super::access::{self, Need};
use super::list;
use super::metrics::tz_of;
use super::read::readable_collections;
use super::records::{self, CreateInput, UpdateInput};
use super::widget_blocks::parse_day;
use super::{Caller, Env, Journal};
use crate::db::collections::Collection;
use crate::error::ApiError;
use crate::fields::repeat::Repeat;
use crate::packages::Schema;

pub const TASK: &str = "core.task";
pub const REPORT: &str = "core.day_report";
pub const DATED: &str = "core.dated";
pub const DEADLINE: &str = "core.deadline";
pub const COUNTDOWN: &str = "core.milestone";
const ROLES: &[(&str, &str)] = &[
    (TASK, "task"),
    (REPORT, "report"),
    (DATED, "dated"),
    (DEADLINE, "deadline"),
    (COUNTDOWN, "countdown"),
];

/// Deadlines this many days ahead, and those already past.
const DEADLINE_DAYS: i64 = 14;
const MAX_TASKS: &str = "500";
const MAX_DATED: &str = "50";
const MAX_DEADLINES: usize = 20;
const MAX_COUNTDOWNS: usize = 10;

/// A table «Сегодня» reads, and what it is for it.
#[derive(Serialize)]
pub struct Source {
    pub collection: String,
    pub role: &'static str,
    pub create: bool,
}

#[derive(Serialize)]
pub struct Item {
    pub collection: String,
    pub record: Json,
}

#[derive(Serialize)]
pub struct Task {
    pub collection: String,
    pub record: Json,
    pub report: Option<Item>,
}

#[derive(Serialize)]
pub struct Day {
    pub day: String,
    /// The member's today and time of day, in their time zone.
    pub today: String,
    pub now: String,
    pub sources: Vec<Source>,
    pub tasks: Vec<Task>,
    pub dated: Vec<Item>,
    pub deadlines: Vec<Item>,
    pub countdowns: Vec<Item>,
}

pub(super) fn bad_day() -> ApiError {
    ApiError::bad_request("invalid_day", "a date like 2026-12-31").field("day")
}

pub(super) fn now_in(caller: &Caller) -> chrono::DateTime<chrono_tz::Tz> {
    chrono::Utc::now().with_timezone(&tz_of(caller))
}

/// Records of one table through the list API; a table whose field the member may not
/// read (the list refuses the filter) gives none.
fn rows(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    coll: &str,
    params: &[(&str, String)],
) -> Result<Vec<Json>, ApiError> {
    let p: Vec<(String, String)> = params
        .iter()
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect();
    match list::records(conn, env, caller, ws, coll, &p) {
        Ok(page) => Ok(page.items),
        Err(e) if e.code == "unknown_field" => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

fn text<'a>(r: &'a Json, field: &str) -> Option<&'a str> {
    r["fields"][field].as_str()
}

/// `GET /today?day=YYYY-MM-DD`; without `day`, the member's today.
pub fn day(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    params: &[(String, String)],
) -> Result<Day, ApiError> {
    let now = now_in(caller);
    let today = now.date_naive();
    let day = match params.iter().find(|(k, _)| k == "day") {
        Some((_, v)) => parse_day(v).ok_or_else(bad_day)?,
        None => today,
    };
    if let Some((k, _)) = params.iter().find(|(k, _)| k != "day") {
        return Err(ApiError::bad_request("unknown_parameter", "unknown query parameter").field(k));
    }
    let d = day.to_string();
    let mut out = Day {
        day: d.clone(),
        today: today.to_string(),
        now: now.format("%H:%M").to_string(),
        sources: Vec::new(),
        tasks: Vec::new(),
        dated: Vec::new(),
        deadlines: Vec::new(),
        countdowns: Vec::new(),
    };
    let mut reports: Vec<Item> = Vec::new();
    for reach in readable_collections(conn, env, caller, ws)? {
        let c = &reach.coll;
        if c.archived_at.is_some() {
            continue;
        }
        for (iface, role) in ROLES.iter().filter(|(i, _)| env.reg.fits_collection(c, i)) {
            out.sources.push(Source {
                collection: c.id.clone(),
                role,
                create: reach.create,
            });
            let item = |record| Item {
                collection: c.id.clone(),
                record,
            };
            match *iface {
                TASK => {
                    let found = rows(
                        conn,
                        env,
                        caller,
                        ws,
                        &c.id,
                        &[("f.repeat", "notempty".into()), ("limit", MAX_TASKS.into())],
                    )?;
                    let on_day = found.into_iter().filter(|r| {
                        text(r, "repeat")
                            .and_then(Repeat::parse)
                            .is_some_and(|rep| rep.occurs(day))
                    });
                    out.tasks.extend(on_day.map(|record| Task {
                        collection: c.id.clone(),
                        record,
                        report: None,
                    }));
                }
                REPORT => {
                    let found = rows(
                        conn,
                        env,
                        caller,
                        ws,
                        &c.id,
                        &[("f.day", format!("eq:{d}")), ("limit", MAX_TASKS.into())],
                    )?;
                    reports.extend(found.into_iter().map(item));
                }
                DATED => {
                    let found = rows(
                        conn,
                        env,
                        caller,
                        ws,
                        &c.id,
                        &[("f.day", format!("eq:{d}")), ("limit", MAX_DATED.into())],
                    )?;
                    out.dated.extend(found.into_iter().map(item));
                }
                DEADLINE => {
                    let until = (day + Duration::days(DEADLINE_DAYS)).to_string();
                    // Closed ones are left out by the query itself, so that old closed
                    // deadlines never take the places of open ones within the limit.
                    let mut params = vec![
                        ("f.due", format!("lte:{until}")),
                        ("sort", "due".into()),
                        ("limit", MAX_DEADLINES.to_string()),
                    ];
                    params.extend(
                        final_states(env, c)
                            .into_iter()
                            .map(|s| ("f.state", format!("ne:{s}"))),
                    );
                    let found = rows(conn, env, caller, ws, &c.id, &params)?;
                    out.deadlines.extend(found.into_iter().map(item));
                }
                _ => {
                    let found = rows(
                        conn,
                        env,
                        caller,
                        ws,
                        &c.id,
                        &[
                            ("f.date", format!("gte:{d}")),
                            ("sort", "date".into()),
                            ("limit", MAX_COUNTDOWNS.to_string()),
                        ],
                    )?;
                    out.countdowns.extend(found.into_iter().map(item));
                }
            }
        }
    }
    for task in &mut out.tasks {
        let id = task.record["id"].as_str().unwrap_or_default();
        if let Some(n) = reports
            .iter()
            .position(|r| text(&r.record, "task") == Some(id))
        {
            task.report = Some(reports.swap_remove(n));
        }
    }
    // Timed blocks by their start, then the rest by title.
    out.tasks.sort_by(|a, b| {
        let key = |t: &Task| {
            (
                text(&t.record, "start").is_none(),
                text(&t.record, "start").map(str::to_string),
                text(&t.record, "title").map(str::to_lowercase),
            )
        };
        key(a).cmp(&key(b))
    });
    let by = |field: &'static str| {
        move |a: &Item, b: &Item| text(&a.record, field).cmp(&text(&b.record, field))
    };
    out.deadlines.sort_by(by("due"));
    out.deadlines.truncate(MAX_DEADLINES);
    out.countdowns.sort_by(by("date"));
    out.countdowns.truncate(MAX_COUNTDOWNS);
    Ok(out)
}

/// States in which a deadline is done: the final states of the process kept in `state`,
/// and the options of `state` the table marks `closed` (docs/034).
fn final_states(env: &Env, c: &Collection) -> Vec<String> {
    let from_process = c
        .processes
        .iter()
        .filter_map(|a| crate::packages::own_logic::process_of(&env.reg, a))
        .filter(|p| p.field == "state")
        .flat_map(|p| p.states.iter().filter(|s| s.is_final).map(|s| s.id.clone()));
    // The table's structure, a package schema or its own (docs/076).
    let schema = crate::packages::own::schema_of(&env.reg, c);
    let from_schema = schema
        .as_ref()
        .and_then(|s| s.fields.iter().find(|f| f.id() == "state"))
        .and_then(|f| f.def.options.options.clone())
        .into_iter()
        .flatten()
        .filter(|o| o.closed)
        .map(|o| o.id);
    let mut all: Vec<String> = from_process.chain(from_schema).collect();
    all.sort_unstable();
    all.dedup();
    all
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportInput {
    pub task: String,
    pub day: String,
    /// The report's values: `done`, `fact` and its own fields.
    #[serde(default)]
    pub fields: Map<String, Json>,
}

/// `PUT /today/report`: the report of a task on a day, found or made in this one command.
/// Commands run one at a time, so two windows marking at once make one report.
pub fn report(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws: &str,
    input: ReportInput,
) -> Result<Json, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    let day = parse_day(&input.day).ok_or_else(bad_day)?;
    if day > now_in(caller).date_naive() {
        return Err(ApiError::conflict(
            "future_day",
            "Days ahead are a plan: mark today or a day before.",
        ));
    }
    let (t, task) = records::find(conn, &env.reg, &a, &input.task)?;
    if !env.reg.fits_collection(&t.coll, TASK) || task.deleted_at.is_some() {
        return Err(
            ApiError::invalid("not_a_task", "the record is not a task of «Сегодня»").field("task"),
        );
    }
    let occurs = task
        .fields
        .get("repeat")
        .and_then(Json::as_str)
        .and_then(Repeat::parse)
        .is_some_and(|r| r.occurs(day));
    if !occurs {
        return Err(
            ApiError::invalid("not_on_day", "the task does not happen on that day").field("day"),
        );
    }
    if let Some(k) = input.fields.keys().find(|k| *k == "task" || *k == "day") {
        return Err(
            ApiError::invalid("invalid_field", "set by the task and the day")
                .field(format!("fields.{k}")),
        );
    }
    let coll = report_table(conn, env, caller, ws, &t.coll)?;
    let d = day.to_string();
    let find = [
        ("f.task", format!("eq:{}", task.id)),
        ("f.day", format!("eq:{d}")),
        ("limit", "1".into()),
    ];
    let found = rows(conn, env, caller, ws, &coll, &find)?
        .into_iter()
        .next();
    let record = match found {
        Some(r) => {
            let input = UpdateInput {
                revision: r["revision"].as_i64().unwrap_or_default(),
                fields: input.fields,
                extra: Map::new(),
            };
            let id = r["id"].as_str().unwrap_or_default().to_string();
            records::update(conn, j, env, caller, ws, &id, input)?
        }
        None => {
            let mut fields = input.fields;
            let report = coll_schema(conn, env, ws, &coll)?;
            for (id, v) in shared(&t.schema, &report, &task.fields) {
                fields.entry(id).or_insert(v);
            }
            fields.insert("task".into(), json!(task.id));
            fields.insert("day".into(), json!(d));
            let input = CreateInput {
                id: None,
                fields,
                extra: Map::new(),
            };
            records::create(conn, j, env, caller, ws, &coll, input)?
        }
    };
    Ok(json!({ "collection": coll, "record": record }))
}

/// Where reports of a task go: a report table the member reads whose link takes this
/// task, in the task's section first.
fn report_table(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    tasks: &Collection,
) -> Result<String, ApiError> {
    let takes = |c: &Collection| {
        env.reg.fits_collection(c, REPORT)
            && crate::packages::own::schema_of(&env.reg, c).is_some_and(|s| {
                s.field("task")
                    .and_then(|f| f.ty.target())
                    .is_some_and(|target| env.reg.fits_collection(tasks, target))
            })
    };
    let mut fit: Vec<Collection> = readable_collections(conn, env, caller, ws)?
        .into_iter()
        .map(|r| r.coll)
        .filter(|c| c.archived_at.is_none() && takes(c))
        .collect();
    fit.sort_by_key(|c| c.section_id != tasks.section_id);
    fit.into_iter().next().map(|c| c.id).ok_or_else(|| {
        ApiError::conflict("no_report_table", "No table of reports takes this task.")
    })
}

/// The schema of a collection of the workspace.
fn coll_schema(
    conn: &Connection,
    env: &Env,
    ws: &str,
    coll: &str,
) -> Result<std::sync::Arc<Schema>, ApiError> {
    let c = crate::db::collections::get(conn, ws, coll)?
        .ok_or_else(|| ApiError::not_found("collection"))?;
    crate::packages::own::schema_of(&env.reg, &c)
        .ok_or_else(|| anyhow::anyhow!("unknown schema {}", c.schema_id).into())
}

/// Values a new report takes from its task: fields both have, with the same ID and type,
/// besides those of the interfaces — a direction, for one.
fn shared(task: &Schema, report: &Schema, values: &Map<String, Json>) -> Vec<(String, Json)> {
    shared_values(task, report, values, &["task", "day", "done", "fact"])
}

/// Values a record made for a task takes from it: fields both schemas have, with the same
/// ID and type, besides the task's interface fields and the target's `own`.
pub fn shared_values(
    task: &Schema,
    target: &Schema,
    values: &Map<String, Json>,
    own: &[&str],
) -> Vec<(String, Json)> {
    let skip = |id: &str| own.contains(&id) || ["title", "repeat", "start", "end"].contains(&id);
    target
        .fields
        .iter()
        .filter(|f| !skip(f.id()))
        .filter(|f| {
            task.field(f.id())
                .is_some_and(|tf| tf.def.type_id == f.def.type_id)
        })
        .filter_map(|f| {
            values
                .get(f.id())
                .filter(|v| !v.is_null())
                .map(|v| (f.id().to_string(), v.clone()))
        })
        .collect()
}
