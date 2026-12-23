//! The section builder: pages, own forms, sections from templates, what fits a section.

use axum::{
    extract::{Path, State},
    http::StatusCode,
};

use super::{command, query, ApiCaller, Cmd, Empty};
use crate::commands::{compatible, forms, page_moves, pages, templates};
use crate::error::ApiResult;
use crate::AppState;

pub async fn pages(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
) -> ApiResult {
    query(&state, move |conn, env| {
        pages::list(conn, env, &c, &ws, &id)
    })
    .await
}

pub async fn page(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
) -> ApiResult {
    query(&state, move |conn, env| pages::get(conn, env, &c, &ws, &id)).await
}

pub async fn create_page(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<pages::CreateInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, j, env, c| pages::create(tx, j, env, c, &ws, &id, body.body),
    )
    .await
}

pub async fn update_page(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<pages::UpdateInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| pages::update(tx, j, env, c, &ws, &id, body.body),
    )
    .await
}

/// `POST /pages/{id}/blocks/{n}/move`: the block to another page of the section.
pub async fn move_block(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id, n)): Path<(String, String, usize)>,
    body: Cmd<page_moves::MoveInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| {
            let at = page_moves::BlockAt {
                ws: &ws,
                page: &id,
                n,
            };
            page_moves::move_block(tx, j, env, c, at, body.body)
        },
    )
    .await
}

pub async fn archive_page(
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
        move |tx, j, env, c| pages::set_archived(tx, j, env, c, &ws, &id, true),
    )
    .await
}

pub async fn restore_page(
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
        move |tx, j, env, c| pages::set_archived(tx, j, env, c, &ws, &id, false),
    )
    .await
}

pub async fn forms(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
) -> ApiResult {
    query(&state, move |conn, env| {
        forms::list(conn, env, &c, &ws, &id)
    })
    .await
}

pub async fn form(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
) -> ApiResult {
    query(&state, move |conn, env| forms::get(conn, env, &c, &ws, &id)).await
}

pub async fn create_form(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<forms::CreateInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, j, env, c| forms::create(tx, j, env, c, &ws, &id, body.body),
    )
    .await
}

pub async fn update_form(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<forms::UpdateInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| forms::update(tx, j, env, c, &ws, &id, body.body),
    )
    .await
}

pub async fn archive_form(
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
        move |tx, j, env, c| forms::set_archived(tx, j, env, c, &ws, &id, true),
    )
    .await
}

pub async fn restore_form(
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
        move |tx, j, env, c| forms::set_archived(tx, j, env, c, &ws, &id, false),
    )
    .await
}

pub async fn from_template(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<templates::Input>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, j, env, c| templates::apply(tx, j, env, c, &ws, body.body),
    )
    .await
}

pub async fn compatible(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
) -> ApiResult {
    query(&state, move |conn, env| {
        compatible::list(conn, env, &c, &ws, &id)
    })
    .await
}
