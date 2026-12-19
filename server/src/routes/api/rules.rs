//! Rules turned on in sections and their runs (docs/021); the clock for local checks.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use serde::Deserialize;

use super::{command, query, ApiCaller, Cmd};
use crate::commands::rules;
use crate::error::{ApiError, ApiResult};
use crate::AppState;

pub async fn list(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
) -> ApiResult {
    query(&state, move |conn, env| rules::list(conn, env, &c, &ws)).await
}

pub async fn enable(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, section)): Path<(String, String)>,
    body: Cmd<rules::EnableInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, j, env, c| rules::enable(tx, j, env, c, (&ws, &section), body.body),
    )
    .await
}

pub async fn update(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<rules::UpdateInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| rules::update(tx, j, env, c, (&ws, &id), body.body),
    )
    .await
}

pub async fn runs(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
) -> ApiResult {
    query(&state, move |conn, env| {
        rules::runs(conn, env, &c, (&ws, &id))
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClockInput {
    /// Milliseconds to move the clock forward.
    pub shift_ms: i64,
}

/// `DEV=1` only: move the server's clock forward to see schedules and timed steps run.
pub async fn shift_clock(
    State(state): State<AppState>,
    ApiCaller(_): ApiCaller,
    Json(input): Json<ClockInput>,
) -> ApiResult<Json<serde_json::Value>> {
    if !state.config.dev {
        return Err(ApiError::not_found("API method"));
    }
    crate::db::shift_clock(input.shift_ms);
    state.jobs.wake();
    Ok(Json(serde_json::json!({ "now": crate::db::now_ms() })))
}
