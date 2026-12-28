//! Workspaces, their journal, and handing a workspace over.

use axum::{
    extract::{Path, State},
    http::StatusCode,
};

use super::{command, json, query, read, ApiCaller, Cmd, Empty, Params};
use crate::commands::{read as q, workspaces as cmd};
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
    query(&state, move |conn, env| q::workspace(conn, env, &c, &ws)).await
}

pub async fn create(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    body: Cmd<cmd::CreateInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, j, env, c| cmd::create(tx, j, env, c, body.body),
    )
    .await
}

pub async fn rename(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<cmd::UpdateInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| cmd::rename(tx, j, env, c, &ws, body.body),
    )
    .await
}

pub async fn archive(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<Empty>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| cmd::set_archived(tx, j, env, c, &ws, true),
    )
    .await
}

pub async fn restore(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<Empty>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| cmd::set_archived(tx, j, env, c, &ws, false),
    )
    .await
}

/// The files of the workspace leave the disk only once its rows are gone.
pub async fn delete(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<Empty>,
) -> ApiResult {
    let dir = state.env().files.workspace_dir(&ws);
    let resp = command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, _j, env, c| cmd::delete(tx, env, c, &ws),
    )
    .await?;
    crate::routes::remove_workspace_files(&dir);
    Ok(resp)
}

pub async fn transfer(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<cmd::TransferInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| cmd::transfer(tx, j, env, c, &ws, body.body),
    )
    .await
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
    query(&state, move |conn, env| {
        q::changes_since(conn, env, &c, &ws, since, limit)
    })
    .await
}

/// A workspace template into a workspace without sections (docs/023).
/// The workspace leaves the packages (docs/076): `dry` only tells what would change.
pub async fn convert(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<crate::commands::convert::ConvertInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| crate::commands::convert::convert(tx, j, env, c, &ws, body.body),
    )
    .await
}

pub async fn apply_template(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<crate::commands::spaces::Input>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, j, env, c| crate::commands::spaces::apply(tx, j, env, c, &ws, body.body),
    )
    .await
}
