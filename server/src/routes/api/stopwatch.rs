//! The stopwatch (docs/027). After each change the person's other tabs are told, so the
//! top bar shows the same everywhere.

use axum::{
    extract::{Path, State},
    http::StatusCode,
};
use serde::Deserialize;
use serde_json::json;

use super::{command, query, read, ApiCaller, Cmd};
use crate::commands::{stopwatch, stopwatch_pause, Caller};
use crate::error::ApiResult;
use crate::AppState;

pub async fn mine(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
) -> ApiResult {
    query(&state, move |conn, env| {
        Ok(json!({ "stopwatch": stopwatch::mine(conn, env, &c, &ws)? }))
    })
    .await
}

/// Every workspace's, for screens outside one.
pub async fn of_user(State(state): State<AppState>, ApiCaller(c): ApiCaller) -> ApiResult {
    query(&state, move |conn, env| {
        Ok(json!({ "items": stopwatch::of_user(conn, env, &c)? }))
    })
    .await
}

pub async fn start(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<stopwatch::StartInput>,
) -> ApiResult {
    let w = ws.clone();
    let out = command(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, _, env, c| stopwatch::start(tx, env, c, &w, body.body),
    )
    .await;
    told(&state, &c, &ws, out).await
}

/// What the start takes, and the revision the change is made to.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeInput {
    revision: i64,
    task: Option<String>,
    collection: Option<String>,
    #[serde(default)]
    fields: serde_json::Map<String, serde_json::Value>,
}

pub async fn change(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<ChangeInput>,
) -> ApiResult {
    let w = ws.clone();
    let out = command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, _, env, c| {
            let b = body.body;
            let to = stopwatch::StartInput {
                task: b.task,
                collection: b.collection,
                fields: b.fields,
            };
            stopwatch::change(tx, env, c, &w, b.revision, to)
        },
    )
    .await;
    told(&state, &c, &ws, out).await
}

pub async fn stop(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<stopwatch::StopInput>,
) -> ApiResult {
    let w = ws.clone();
    let out = command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| stopwatch::stop(tx, j, env, c, &w, body.body),
    )
    .await;
    told(&state, &c, &ws, out).await
}

pub async fn discard(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
) -> ApiResult {
    let w = ws.clone();
    let out = command(&state, &c, None, StatusCode::OK, move |tx, _, env, c| {
        Ok(json!({ "stopwatch": stopwatch::discard(tx, env, c, &w)? }))
    })
    .await;
    told(&state, &c, &ws, out).await
}

/// The revision a pause or a run again is made to.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevisionInput {
    revision: i64,
}

pub async fn pause(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<RevisionInput>,
) -> ApiResult {
    let w = ws.clone();
    let out = command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, _, env, c| stopwatch_pause::pause(tx, env, c, &w, body.body.revision),
    )
    .await;
    told(&state, &c, &ws, out).await
}

pub async fn resume(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<RevisionInput>,
) -> ApiResult {
    let w = ws.clone();
    let out = command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, _, env, c| stopwatch_pause::resume(tx, env, c, &w, body.body.revision),
    )
    .await;
    told(&state, &c, &ws, out).await
}

/// «Undo» after a discard: the stopwatch as it was.
pub async fn restore(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<stopwatch_pause::RestoreInput>,
) -> ApiResult {
    let w = ws.clone();
    let out = command(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, _, env, c| stopwatch_pause::restore(tx, env, c, &w, body.body),
    )
    .await;
    told(&state, &c, &ws, out).await
}

/// After a change that went through: the stopwatch as it is now, to the person's live
/// connections. A failed read only costs the other tabs a moment of staleness.
async fn told(state: &AppState, c: &Caller, ws: &str, out: ApiResult) -> ApiResult {
    if out.is_ok() {
        let (caller, w, env) = (c.clone(), ws.to_string(), state.env());
        let now = read(state, move |conn| stopwatch::mine(conn, &env, &caller, &w)).await;
        if let Ok(now) = now {
            let msg = json!({ "type": "stopwatch", "workspace": ws, "stopwatch": now });
            state.live.personal(&c.user.public_id, msg.to_string());
        }
    }
    out
}
