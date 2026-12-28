//! The stopwatch (docs/027): a member starts it at a task or with just a direction, and
//! stopping it writes a session — a record of a table that implements `core.session` —
//! and, if asked, marks the task done for the day, all in one command. The start is kept
//! on the server, so it outlives a reload and shows on every tab. One per member and
//! workspace. It knows no package: tables are found by their interfaces.

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value as Json};

use super::access::{self, Need};
use super::metrics::tz_of;
use super::read::readable_collections;
use super::records::{self, CreateInput};
use super::today::{self, ReportInput, TASK};
use super::{Caller, Env, Journal};
use crate::db::collections::Collection;
use crate::db::stopwatches::{self, Stopwatch};
use crate::error::ApiError;
use crate::fields::{format_datetime, I18n};
use crate::packages::Schema;

pub const SESSION: &str = "core.session";
/// The interface's own fields: the stopwatch sets them; others come from the person or
/// the task.
const OWN: &[&str] = &["task", "start", "end", "duration"];
/// A session is never longer than a day (docs/027).
const MAX_SECONDS: i64 = 24 * 3600;

/// A running stopwatch as the top bar shows it.
#[derive(Serialize)]
pub struct View {
    #[serde(flatten)]
    pub sw: Stopwatch,
    /// "ОРТ · Математика": the direction and the task, in both languages.
    pub label: I18n,
    /// The server's clock, so a client with a wrong one still shows the right time.
    pub now: String,
    /// The lesson's topic the session is on (docs/083): its page opens from the top bar.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub topic: Option<Json>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartInput {
    /// The task timed; its session table is found by the task.
    pub task: Option<String>,
    /// Without a task: the table of sessions; the first one the member writes if none.
    pub collection: Option<String>,
    /// The session's own values: a direction, a note.
    #[serde(default)]
    pub fields: Map<String, Json>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StopInput {
    pub revision: i64,
    /// Seconds, when the person corrects the time (a forgotten stopwatch); at most the
    /// time it ran.
    pub duration: Option<i64>,
    /// The session's own values, the note among them.
    #[serde(default)]
    pub fields: Map<String, Json>,
    /// Mark the task done for the day the session began.
    #[serde(default)]
    pub done: bool,
    /// What was done, for the report of the day.
    pub fact: Option<String>,
    /// «Finish the lesson»: the topic the session is on is done, on the day it began
    /// (docs/083).
    #[serde(default)]
    pub close: bool,
}

pub(super) fn none_running() -> ApiError {
    ApiError::not_found("stopwatch")
}

pub(super) fn stale() -> ApiError {
    ApiError::conflict(
        "stale_revision",
        "The stopwatch was changed elsewhere; take it again.",
    )
}

/// The member's stopwatch in this workspace, if it runs.
pub fn mine(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
) -> Result<Option<View>, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    stopwatches::get(conn, ws, &a.member_id)?
        .map(|sw| view(conn, env, sw))
        .transpose()
}

/// The person's stopwatches in every workspace, for screens outside one. A stopwatch of a
/// workspace they have left is not shown.
pub fn of_user(conn: &Connection, env: &Env, caller: &Caller) -> Result<Vec<View>, ApiError> {
    let mut out = Vec::new();
    for sw in stopwatches::of_user(conn, &caller.user.public_id)? {
        if access::workspace(conn, env, caller, &sw.workspace_id, Need::Read).is_ok() {
            out.push(view(conn, env, sw)?);
        }
    }
    Ok(out)
}

pub fn start(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    input: StartInput,
) -> Result<View, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    if stopwatches::get(conn, ws, &a.member_id)?.is_some() {
        return Err(ApiError::conflict(
            "stopwatch_running",
            "A stopwatch already runs: stop it first.",
        ));
    }
    let (collection_id, fields) = place(conn, env, caller, ws, &input)?;
    let sw = Stopwatch {
        workspace_id: ws.to_string(),
        member_id: a.member_id.clone(),
        user_id: caller.user.public_id.clone(),
        collection_id,
        task_id: input.task,
        fields,
        started_at: crate::db::now_ms(),
        paused_at: None,
        paused_ms: 0,
        revision: 1,
    };
    stopwatches::insert(conn, &sw)?;
    view(conn, env, sw)
}

/// Another task or other values while it runs; the start stays.
pub fn change(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    revision: i64,
    input: StartInput,
) -> Result<View, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    let old = stopwatches::get(conn, ws, &a.member_id)?.ok_or_else(none_running)?;
    if old.revision != revision {
        return Err(stale());
    }
    let (collection_id, fields) = place(conn, env, caller, ws, &input)?;
    let sw = Stopwatch {
        collection_id,
        task_id: input.task,
        fields,
        revision: old.revision + 1,
        ..old
    };
    stopwatches::update(conn, &sw)?;
    view(conn, env, sw)
}

/// Thrown away; the answer is the stopwatch as it was, so «Undo» can put it back.
pub fn discard(conn: &Connection, env: &Env, caller: &Caller, ws: &str) -> Result<View, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    let sw = stopwatches::get(conn, ws, &a.member_id)?.ok_or_else(none_running)?;
    stopwatches::remove(conn, ws, &a.member_id)?;
    view(conn, env, sw)
}

/// Stop: the session, and the report when the task is done. If either is refused, the
/// command fails as a whole and the stopwatch keeps running.
pub fn stop(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws: &str,
    input: StopInput,
) -> Result<Json, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    let sw = stopwatches::get(conn, ws, &a.member_id)?.ok_or_else(none_running)?;
    if sw.revision != input.revision {
        return Err(stale());
    }
    let ran = sw.ran_ms(crate::db::now_ms()) / 1000;
    let seconds = input.duration.unwrap_or(ran);
    if seconds <= 0 || seconds > ran.max(1) || seconds > MAX_SECONDS {
        return Err(ApiError::invalid(
            "invalid_duration",
            "more than nothing, at most the time it ran and at most a day",
        )
        .field("duration"));
    }
    if input.done && sw.task_id.is_none() {
        return Err(ApiError::invalid("no_task", "only a task can be done").field("done"));
    }
    let mut fields = sw.fields.clone();
    for (k, v) in input.fields {
        own_value(&k)?;
        fields.insert(k, v);
    }
    fields.insert("task".into(), json!(sw.task_id));
    fields.insert("start".into(), json!(format_datetime(sw.started_at)));
    fields.insert(
        "end".into(),
        json!(format_datetime(sw.started_at + seconds * 1000)),
    );
    fields.insert("duration".into(), json!(seconds));
    let create = CreateInput {
        id: None,
        fields,
        extra: Map::new(),
    };
    let session = records::create(conn, j, env, caller, ws, &sw.collection_id, create)?;
    let day = chrono::DateTime::from_timestamp_millis(sw.started_at)
        .unwrap_or_default()
        .with_timezone(&tz_of(caller))
        .date_naive();
    let closed = if input.close {
        Some(super::course_close::close(
            conn, j, env, caller, ws, &sw.fields, day,
        )?)
    } else {
        None
    };
    let report = match (&sw.task_id, input.done) {
        (Some(task), true) => {
            let mut values = Map::new();
            values.insert("done".into(), json!(true));
            if let Some(fact) = input.fact.filter(|f| !f.trim().is_empty()) {
                values.insert("fact".into(), json!(fact));
            }
            let r = ReportInput {
                task: task.clone(),
                day: day.to_string(),
                fields: values,
            };
            Some(today::report(conn, j, env, caller, ws, r)?)
        }
        _ => None,
    };
    stopwatches::remove(conn, ws, &a.member_id)?;
    Ok(json!({
        "session": { "collection": sw.collection_id, "record": session },
        "report": report,
        "closed": closed,
    }))
}

fn own_value(k: &str) -> Result<(), ApiError> {
    if OWN.contains(&k) {
        return Err(
            ApiError::invalid("invalid_field", "set by the stopwatch").field(format!("fields.{k}"))
        );
    }
    Ok(())
}

/// Where the session goes and its values: the task's own table of sessions and the
/// values it shares with the task, or the table named.
pub(super) fn place(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    input: &StartInput,
) -> Result<(String, Map<String, Json>), ApiError> {
    for k in input.fields.keys() {
        own_value(k)?;
    }
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    let tables: Vec<Collection> = readable_collections(conn, env, caller, ws)?
        .into_iter()
        .filter(|r| r.create && r.coll.archived_at.is_none())
        .map(|r| r.coll)
        .filter(|c| env.reg.fits_collection(c, SESSION))
        .collect();
    let mut fields = Map::new();
    let coll = match &input.task {
        Some(id) => {
            let (t, task) = records::find(conn, &env.reg, &a, id)?;
            if !env.reg.fits_collection(&t.coll, TASK) || task.deleted_at.is_some() {
                return Err(ApiError::invalid(
                    "not_a_task",
                    "the record is not a task of «Сегодня»",
                )
                .field("task"));
            }
            let takes = |c: &&Collection| {
                crate::packages::own::schema_of(&env.reg, c).is_some_and(|s| {
                    s.field("task")
                        .and_then(|f| f.ty.target())
                        .is_some_and(|target| env.reg.fits_collection(&t.coll, target))
                })
            };
            let mut fit: Vec<&Collection> = tables.iter().filter(takes).collect();
            fit.sort_by_key(|c| c.section_id != t.coll.section_id);
            let coll = fit.first().map(|c| (*c).clone()).ok_or_else(no_table)?;
            if let Some(s) = crate::packages::own::schema_of(&env.reg, &coll) {
                fields.extend(today::shared_values(&t.schema, &s, &task.fields, OWN));
            }
            coll
        }
        None => match &input.collection {
            Some(id) => tables.into_iter().find(|c| &c.id == id).ok_or_else(|| {
                ApiError::invalid("not_a_session_table", "not a table of sessions you write")
                    .field("collection")
            })?,
            None => tables.into_iter().next().ok_or_else(no_table)?,
        },
    };
    fields.extend(input.fields.clone());
    Ok((coll.id, fields))
}

fn no_table() -> ApiError {
    ApiError::conflict(
        "no_session_table",
        "No table of sessions in this workspace takes this; add one (template «Расписание»).",
    )
}

pub(super) fn view(conn: &Connection, env: &Env, sw: Stopwatch) -> Result<View, ApiError> {
    let schema = crate::db::collections::get(conn, &sw.workspace_id, &sw.collection_id)?
        .and_then(|c| crate::packages::own::schema_of(&env.reg, &c));
    let task = match &sw.task_id {
        Some(id) => records::find_any(conn, &env.reg, &sw.workspace_id, id)
            .ok()
            .and_then(|(_, r)| {
                r.fields
                    .get("title")
                    .and_then(Json::as_str)
                    .map(str::to_string)
            }),
        None => None,
    };
    let topic = sw
        .fields
        .get("topic_ref")
        .and_then(Json::as_str)
        .and_then(|id| records::find_any(conn, &env.reg, &sw.workspace_id, id).ok());
    let name = topic.as_ref().map(|(_, r)| {
        let text = |k: &str| r.fields.get(k).and_then(Json::as_str).map(str::to_string);
        [text("code"), text("title")]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ")
    });
    let label = |lang: &str| match &name {
        Some(n) if !n.is_empty() => n.clone(),
        _ => {
            let mut parts = schema
                .as_deref()
                .map(|s| choices(s, &sw.fields, lang))
                .unwrap_or_default();
            parts.extend(task.clone());
            parts.join(" · ")
        }
    };
    Ok(View {
        label: I18n {
            ru: label("ru"),
            en: label("en"),
        },
        now: format_datetime(crate::db::now_ms()),
        topic: topic.map(|(t, r)| json!({ "collection": t.coll.id, "id": r.id })),
        sw,
    })
}

/// Titles of the chosen options, a direction for one.
fn choices(schema: &Schema, values: &Map<String, Json>, lang: &str) -> Vec<String> {
    schema
        .fields
        .iter()
        .filter(|f| f.def.type_id == "core.choice")
        .filter_map(|f| {
            let v = values.get(f.id())?.as_str()?;
            let o = f.def.options.options.as_ref()?.iter().find(|o| o.id == v)?;
            Some(o.title.get(lang).to_string())
        })
        .collect()
}
