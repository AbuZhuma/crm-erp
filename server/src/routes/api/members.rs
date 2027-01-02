//! Members of a workspace, invitation links (docs/051) and the caller's own invitations.

use axum::{
    extract::{Path, State},
    http::StatusCode,
};

use super::{command, json, query, read, ApiCaller, Cmd, Empty};
use crate::commands::{invite_links, members as cmd, read as q};
use crate::error::ApiResult;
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

pub async fn invite(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<cmd::InviteInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, j, env, c| cmd::invite(tx, j, env, c, &ws, body.body),
    )
    .await
}

pub async fn links(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
) -> ApiResult {
    query(&state, move |conn, env| {
        invite_links::list(conn, env, &c, &ws)
    })
    .await
}

pub async fn create_link(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<invite_links::CreateInput>,
) -> ApiResult {
    let public_url = state.config.public_url.clone();
    command(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, j, env, c| invite_links::create(tx, j, env, c, &ws, body.body, &public_url),
    )
    .await
}

pub async fn revoke_link(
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
        move |tx, j, env, c| invite_links::revoke(tx, j, env, c, &ws, &id),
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
