//! Members of a workspace and the caller's own invitations.

use axum::{
    extract::{Path, State},
    http::StatusCode,
};

use super::{command, json, query, read, ApiCaller, Cmd, Empty};
use crate::access::atoms::MEMBERS_INVITE;
use crate::access::Scope;
use crate::auth::accounts;
use crate::commands::access::Need;
use crate::commands::{members as cmd, read as q};
use crate::error::{ApiError, ApiResult};
use crate::AppState;

pub async fn list(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
) -> ApiResult {
    query(&state, move |conn, env| q::members(conn, env, &c, &ws)).await
}

pub async fn get(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
) -> ApiResult {
    query(&state, move |conn, env| q::member(conn, env, &c, &ws, &id)).await
}

/// Invite by abuzhuma username or ID. The account service is asked only for callers who
/// may invite, so the method cannot be used to probe for accounts.
pub async fn invite(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<cmd::InviteInput>,
) -> ApiResult {
    let (env, check, ws_id) = (state.env(), c.clone(), ws.clone());
    read(&state, move |conn| {
        q::access(conn, &env, &check, &ws_id, Need::Write)?
            .require(MEMBERS_INVITE, &Scope::Workspace)
    })
    .await?;
    let wanted = body.body.user.trim().to_string();
    let who = accounts::lookup_user(&state.http, &state.config, &wanted)
        .await
        .map_err(|e| {
            tracing::warn!("{e:#}");
            ApiError::new(
                StatusCode::BAD_GATEWAY,
                "accounts_unavailable",
                "The account service did not answer; try again later.",
            )
        })?
        .ok_or_else(|| {
            ApiError::invalid(
                "unknown_user",
                "No abuzhuma account with this username or ID.",
            )
            .field("user")
        })?;
    command(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, j, env, c| cmd::invite(tx, j, env, c, &ws, body.body, &who),
    )
    .await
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

pub async fn revoke(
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
        move |tx, j, env, c| cmd::revoke(tx, j, env, c, &ws, &id),
    )
    .await
}

pub async fn remove(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<cmd::LeaveInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| cmd::remove(tx, j, env, c, &ws, &id, body.body),
    )
    .await
}

pub async fn leave(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<cmd::LeaveInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| cmd::leave(tx, j, env, c, &ws, body.body),
    )
    .await
}

pub async fn invitations(State(state): State<AppState>, ApiCaller(c): ApiCaller) -> ApiResult {
    json(read(&state, move |conn| q::invitations(conn, &c)).await?)
}

pub async fn accept(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(id): Path<String>,
    body: Cmd<Empty>,
) -> ApiResult {
    command(&state, &c, body.key, StatusCode::OK, move |tx, j, _, c| {
        cmd::answer(tx, j, c, &id, true)
    })
    .await
}

pub async fn decline(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(id): Path<String>,
    body: Cmd<Empty>,
) -> ApiResult {
    command(&state, &c, body.key, StatusCode::OK, move |tx, j, _, c| {
        cmd::answer(tx, j, c, &id, false)
    })
    .await
}
