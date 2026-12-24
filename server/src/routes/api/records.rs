//! Records: list, create, read, update, delete, restore, give away, history.

use axum::{
    extract::{Path, State},
    http::StatusCode,
};

use super::{command, query, ApiCaller, Cmd, Params};
use crate::commands::{list, read as q, records as cmd};
use crate::error::ApiResult;
use crate::AppState;

/// Query parameters: see [`list::records`].
pub async fn list(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, coll)): Path<(String, String)>,
    p: Params,
) -> ApiResult {
    query(&state, move |conn, env| {
        list::records(conn, env, &c, &ws, &coll, &p.0)
    })
    .await
}

pub async fn create(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, coll)): Path<(String, String)>,
    body: Cmd<cmd::CreateInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, j, env, c| cmd::create(tx, j, env, c, &ws, &coll, body.body),
    )
    .await
}

pub async fn get(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
) -> ApiResult {
    query(&state, move |conn, env| q::record(conn, env, &c, &ws, &id)).await
}

pub async fn update(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<cmd::UpdateInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| cmd::update(tx, j, env, c, &ws, &id, body.body),
    )
    .await
}

pub async fn delete(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<cmd::RevisionInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| cmd::delete(tx, j, env, c, (&ws, &id), body.body),
    )
    .await
}

pub async fn restore(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<cmd::RevisionInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| cmd::restore(tx, j, env, c, (&ws, &id), body.body),
    )
    .await
}

pub async fn reassign(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<cmd::OwnerInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| cmd::reassign(tx, j, env, c, (&ws, &id), body.body),
    )
    .await
}

pub async fn history(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
) -> ApiResult {
    query(&state, move |conn, env| q::history(conn, env, &c, &ws, &id)).await
}

/// Values people already gave an open choice in the table (docs/027).
pub async fn used_values(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id, field)): Path<(String, String, String)>,
) -> ApiResult {
    query(&state, move |conn, env| {
        crate::commands::field_values::used(conn, env, &c, &ws, &id, &field)
    })
    .await
}
