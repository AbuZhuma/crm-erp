//! Records: list, create, read, update, delete, restore, history.

use axum::{
    extract::{Path, State},
    http::StatusCode,
};

use super::{json, read, ApiCaller, Cmd, Params};
use crate::commands::{self, list, read as q, records as cmd};
use crate::error::ApiResult;
use crate::AppState;

/// Query parameters: see [`list::records`].
pub async fn list(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, coll)): Path<(String, String)>,
    p: Params,
) -> ApiResult {
    let reg = state.registry.clone();
    json(
        read(&state, move |conn| {
            list::records(conn, &c, &reg, &ws, &coll, &p.0)
        })
        .await?,
    )
}

pub async fn create(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, coll)): Path<(String, String)>,
    body: Cmd<cmd::CreateInput>,
) -> ApiResult {
    let reg = state.registry.clone();
    commands::run(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, j, c| cmd::create(tx, j, c, &reg, &ws, &coll, body.body),
    )
    .await
}

pub async fn get(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
) -> ApiResult {
    let reg = state.registry.clone();
    json(read(&state, move |conn| q::record(conn, &c, &reg, &ws, &id)).await?)
}

pub async fn update(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<cmd::UpdateInput>,
) -> ApiResult {
    let reg = state.registry.clone();
    commands::run(&state, &c, body.key, StatusCode::OK, move |tx, j, c| {
        cmd::update(tx, j, c, &reg, &ws, &id, body.body)
    })
    .await
}

pub async fn delete(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<cmd::RevisionInput>,
) -> ApiResult {
    let reg = state.registry.clone();
    commands::run(&state, &c, body.key, StatusCode::OK, move |tx, j, c| {
        cmd::delete(tx, j, c, &reg, &ws, &id, body.body)
    })
    .await
}

pub async fn restore(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<cmd::RevisionInput>,
) -> ApiResult {
    let reg = state.registry.clone();
    commands::run(&state, &c, body.key, StatusCode::OK, move |tx, j, c| {
        cmd::restore(tx, j, c, &reg, &ws, &id, body.body)
    })
    .await
}

pub async fn history(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
) -> ApiResult {
    let reg = state.registry.clone();
    json(read(&state, move |conn| q::history(conn, &c, &reg, &ws, &id)).await?)
}
