//! Interfaces of own tables (docs/068): declare one, take it back.

use axum::{
    extract::{Path, State},
    http::StatusCode,
};

use super::{command, ApiCaller, Cmd};
use crate::commands::own_interfaces as oi;
use crate::commands::user_fields::RemoveInput;
use crate::error::ApiResult;
use crate::AppState;

pub async fn declare(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<oi::DeclareInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| oi::declare(tx, j, env, c, (&ws, &id), body.body),
    )
    .await
}

pub async fn undeclare(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id, interface)): Path<(String, String, String)>,
    body: Cmd<RemoveInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| {
            oi::undeclare(tx, j, env, c, (&ws, &id, &interface), body.body.revision)
        },
    )
    .await
}
