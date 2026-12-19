//! Processes (docs/021): attaching them to collections, and the steps of records.

use axum::{
    extract::{Path, State},
    http::StatusCode,
};

use super::{command, query, ApiCaller, Cmd};
use crate::commands::{processes as attach, step_checks as checks, transitions as steps};
use crate::error::ApiResult;
use crate::AppState;

pub async fn attach(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, coll)): Path<(String, String)>,
    body: Cmd<attach::AttachInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| attach::attach(tx, j, env, c, (&ws, &coll), body.body),
    )
    .await
}

pub async fn detach(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, coll, process)): Path<(String, String, String)>,
    body: Cmd<attach::DetachInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| attach::detach(tx, j, env, c, (&ws, &coll, &process), body.body),
    )
    .await
}

pub async fn available(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
) -> ApiResult {
    query(&state, move |conn, env| {
        checks::available(conn, env, &c, (&ws, &id))
    })
    .await
}

pub async fn take(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<steps::TransitionInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| steps::take(tx, j, env, c, (&ws, &id), body.body),
    )
    .await
}
