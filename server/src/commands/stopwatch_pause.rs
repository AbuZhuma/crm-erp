//! A stopwatch paused and run again, and one thrown away put back (docs/083). The time
//! of a pause is not the session's: the stop counts only the time it ran.

use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{Map, Value as Json};

use super::access::{self, Need};
use super::stopwatch::{none_running, place, stale, view, StartInput, View};
use super::{Caller, Env};
use crate::db::stopwatches::{self, Stopwatch};
use crate::error::ApiError;
use crate::fields::parse_datetime;

/// A thrown-away stopwatch is put back only this soon after its start.
const MAX_AGE_MS: i64 = 24 * 3600 * 1000;

fn running(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    revision: i64,
) -> Result<Stopwatch, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    let sw = stopwatches::get(conn, ws, &a.member_id)?.ok_or_else(none_running)?;
    if sw.revision != revision {
        return Err(stale());
    }
    Ok(sw)
}

/// Paused: the time stops. Pausing a paused one changes nothing.
pub fn pause(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    revision: i64,
) -> Result<View, ApiError> {
    let mut sw = running(conn, env, caller, ws, revision)?;
    if sw.paused_at.is_none() {
        sw.paused_at = Some(crate::db::now_ms());
        sw.revision += 1;
        stopwatches::update(conn, &sw)?;
    }
    view(conn, env, sw)
}

/// Run again: the pause is added to the time not counted.
pub fn resume(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    revision: i64,
) -> Result<View, ApiError> {
    let mut sw = running(conn, env, caller, ws, revision)?;
    if let Some(at) = sw.paused_at.take() {
        sw.paused_ms += (crate::db::now_ms() - at).max(0);
        sw.revision += 1;
        stopwatches::update(conn, &sw)?;
    }
    view(conn, env, sw)
}

/// A stopwatch as the discard returned it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RestoreInput {
    pub task_id: Option<String>,
    pub collection_id: String,
    #[serde(default)]
    pub fields: Map<String, Json>,
    pub started_at: String,
    pub paused_at: Option<String>,
    #[serde(default)]
    pub paused_ms: i64,
}

fn bad(field: &str, message: &str) -> ApiError {
    ApiError::invalid("invalid_stopwatch", message).field(field)
}

/// Put back one thrown away: the same task, values, start and pauses. Its table and task
/// are checked again, as at a start.
pub fn restore(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    input: RestoreInput,
) -> Result<View, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    if stopwatches::get(conn, ws, &a.member_id)?.is_some() {
        return Err(ApiError::conflict(
            "stopwatch_running",
            "A stopwatch already runs: stop it first.",
        ));
    }
    let now = crate::db::now_ms();
    let started = parse_datetime(&input.started_at).map_err(|e| bad("started_at", &e))?;
    if started > now || now - started > MAX_AGE_MS {
        return Err(bad("started_at", "a start within the last day"));
    }
    let paused_at = match &input.paused_at {
        Some(p) => Some(parse_datetime(p).map_err(|e| bad("paused_at", &e))?),
        None => None,
    };
    if paused_at.is_some_and(|p| p < started || p > now)
        || input.paused_ms < 0
        || input.paused_ms > now - started
    {
        return Err(bad("paused_at", "pauses within the time since the start"));
    }
    let to = StartInput {
        task: input.task_id,
        collection: Some(input.collection_id),
        fields: input.fields,
    };
    let (collection_id, fields) = place(conn, env, caller, ws, &to)?;
    let sw = Stopwatch {
        workspace_id: ws.to_string(),
        member_id: a.member_id.clone(),
        user_id: caller.user.public_id.clone(),
        collection_id,
        task_id: to.task,
        fields,
        started_at: started,
        paused_at,
        paused_ms: input.paused_ms,
        revision: 1,
    };
    stopwatches::insert(conn, &sw)?;
    view(conn, env, sw)
}
