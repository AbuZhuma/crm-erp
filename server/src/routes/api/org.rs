//! Positions and the workspace's own roles.

use axum::{
    extract::{Path, State},
    http::StatusCode,
};

use super::{command, query, ApiCaller, Cmd, Empty};
use crate::commands::{positions as pos, roles};
use crate::error::ApiResult;
use crate::AppState;

pub async fn positions(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
) -> ApiResult {
    query(&state, move |conn, env| pos::list(conn, env, &c, &ws)).await
}

pub async fn position(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
) -> ApiResult {
    query(&state, move |conn, env| pos::get(conn, env, &c, &ws, &id)).await
}

pub async fn create_position(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<pos::CreateInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, j, env, c| pos::create(tx, j, env, c, &ws, body.body),
    )
    .await
}

pub async fn update_position(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<pos::UpdateInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| pos::update(tx, j, env, c, &ws, &id, body.body),
    )
    .await
}

pub async fn archive_position(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<Empty>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| pos::set_archived(tx, j, env, c, &ws, &id, true),
    )
    .await
}

pub async fn restore_position(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<Empty>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| pos::set_archived(tx, j, env, c, &ws, &id, false),
    )
    .await
}

pub async fn roles(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
) -> ApiResult {
    query(&state, move |conn, env| roles::list(conn, env, &c, &ws)).await
}

pub async fn create_role(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<roles::CreateInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, j, env, c| roles::create(tx, j, env, c, &ws, body.body),
    )
    .await
}

pub async fn update_role(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<roles::UpdateInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| roles::update(tx, j, env, c, &ws, &id, body.body),
    )
    .await
}

pub async fn archive_role(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<Empty>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| roles::set_archived(tx, j, env, c, &ws, &id, true),
    )
    .await
}

pub async fn restore_role(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<Empty>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| roles::set_archived(tx, j, env, c, &ws, &id, false),
    )
    .await
}
