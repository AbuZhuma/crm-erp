//! Edit locks (docs/019): take, renew, release or break, list. Followers of the
//! workspace are told when a lock is taken or ends.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};

use super::{command, query, read, ApiCaller, Cmd, Empty};
use crate::commands::locks as l;
use crate::db::now_ms;
use crate::error::ApiResult;
use crate::AppState;

pub async fn take(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<l::TakeInput>,
) -> ApiResult {
    let env = state.env();
    let w = ws.clone();
    let (lock, fresh) = read(&state, move |conn| l::take(conn, &env, &c, &w, body.body)).await?;
    let status = if fresh {
        state.live.lock_changed(&ws, lock.clone(), true);
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, Json(lock)).into_response())
}

pub async fn renew(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
) -> ApiResult {
    query(&state, move |conn, env| l::renew(conn, env, &c, &ws, &id)).await
}

/// Release one's own lock or break someone else's; either way it ends for everyone.
pub async fn release(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<Empty>,
) -> ApiResult {
    let before = state.locks.get(&ws, &id, now_ms());
    let (w, i) = (ws.clone(), id.clone());
    let resp = command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| l::release(tx, j, env, c, &w, &i),
    )
    .await?;
    if let Some(lock) = before.filter(|_| resp.status().is_success()) {
        if state.locks.get(&ws, &id, now_ms()).is_none() {
            state.live.lock_changed(&ws, lock, false);
        }
    }
    Ok(resp)
}

pub async fn list(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
) -> ApiResult {
    query(&state, move |conn, env| l::list(conn, env, &c, &ws)).await
}
