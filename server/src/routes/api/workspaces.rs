//! Workspaces, their members and their journal.

use axum::{
    extract::{Path, State},
    http::StatusCode,
};

use super::{json, read, ApiCaller, Cmd, Empty, Params};
use crate::commands::{self, read as q, workspaces as cmd};
use crate::error::ApiResult;
use crate::AppState;

pub async fn list(State(state): State<AppState>, ApiCaller(c): ApiCaller) -> ApiResult {
    json(read(&state, move |conn| q::workspaces(conn, &c)).await?)
}

pub async fn get(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
) -> ApiResult {
    json(read(&state, move |conn| q::workspace(conn, &c, &ws)).await?)
}

pub async fn create(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    body: Cmd<cmd::CreateInput>,
) -> ApiResult {
    let limit = state.config.max_own_workspaces;
    commands::run(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, j, c| cmd::create(tx, j, c, limit, body.body),
    )
    .await
}

pub async fn rename(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<cmd::UpdateInput>,
) -> ApiResult {
    commands::run(&state, &c, body.key, StatusCode::OK, move |tx, j, c| {
        cmd::rename(tx, j, c, &ws, body.body)
    })
    .await
}

pub async fn archive(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<Empty>,
) -> ApiResult {
    let limit = state.config.max_own_workspaces;
    commands::run(&state, &c, body.key, StatusCode::OK, move |tx, j, c| {
        cmd::set_archived(tx, j, c, limit, &ws, true)
    })
    .await
}

pub async fn restore(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<Empty>,
) -> ApiResult {
    let limit = state.config.max_own_workspaces;
    commands::run(&state, &c, body.key, StatusCode::OK, move |tx, j, c| {
        cmd::set_archived(tx, j, c, limit, &ws, false)
    })
    .await
}

pub async fn members(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
) -> ApiResult {
    json(read(&state, move |conn| q::members(conn, &c, &ws)).await?)
}

/// `?since=<seq>&limit=`: what happened after `since`.
pub async fn changes(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    p: Params,
) -> ApiResult {
    p.only(&["since", "limit"])?;
    let since = p.int("since")?.unwrap_or(0);
    let limit = p.int("limit")?;
    json(
        read(&state, move |conn| {
            q::changes_since(conn, &c, &ws, since, limit)
        })
        .await?,
    )
}
