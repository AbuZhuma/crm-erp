//! Sections, collections and user fields of a workspace.

use axum::{
    extract::{Path, State},
    http::StatusCode,
};

use super::{command, query, ApiCaller, Cmd, Empty};
use crate::commands::{collections as coll, read as q, sections as sec, user_fields as uf};
use crate::error::ApiResult;
use crate::AppState;

pub async fn sections(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
) -> ApiResult {
    query(&state, move |conn, env| q::sections(conn, env, &c, &ws)).await
}

pub async fn section(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
) -> ApiResult {
    query(&state, move |conn, env| q::section(conn, env, &c, &ws, &id)).await
}

pub async fn create_section(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<sec::CreateInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, j, env, c| sec::create(tx, j, env, c, &ws, body.body),
    )
    .await
}

pub async fn update_section(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<sec::UpdateInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| sec::update(tx, j, env, c, &ws, &id, body.body),
    )
    .await
}

pub async fn archive_section(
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
        move |tx, j, env, c| sec::set_archived(tx, j, env, c, &ws, &id, true),
    )
    .await
}

pub async fn restore_section(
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
        move |tx, j, env, c| sec::set_archived(tx, j, env, c, &ws, &id, false),
    )
    .await
}

pub async fn collections(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
) -> ApiResult {
    query(&state, move |conn, env| q::collections(conn, env, &c, &ws)).await
}

pub async fn collection(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
) -> ApiResult {
    query(&state, move |conn, env| {
        q::collection(conn, env, &c, &ws, &id)
    })
    .await
}

pub async fn create_collection(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<coll::CreateInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, j, env, c| coll::create(tx, j, env, c, &ws, body.body),
    )
    .await
}

pub async fn update_collection(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<coll::UpdateInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| coll::update(tx, j, env, c, &ws, &id, body.body),
    )
    .await
}

pub async fn archive_collection(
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
        move |tx, j, env, c| coll::set_archived(tx, j, env, c, &ws, &id, true),
    )
    .await
}

pub async fn restore_collection(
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
        move |tx, j, env, c| coll::set_archived(tx, j, env, c, &ws, &id, false),
    )
    .await
}

pub async fn add_field(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<uf::AddInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, j, env, c| uf::add(tx, j, env, c, &ws, &id, body.body),
    )
    .await
}

pub async fn update_field(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id, field)): Path<(String, String, String)>,
    body: Cmd<uf::UpdateInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| {
            let path = uf::FieldPath {
                ws: &ws,
                coll: &id,
                field: &field,
            };
            uf::update(tx, j, env, c, path, body.body)
        },
    )
    .await
}

pub async fn remove_field(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id, field)): Path<(String, String, String)>,
    body: Cmd<uf::RemoveInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| {
            let path = uf::FieldPath {
                ws: &ws,
                coll: &id,
                field: &field,
            };
            uf::remove(tx, j, env, c, path, body.body)
        },
    )
    .await
}

pub async fn restore_field(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id, field)): Path<(String, String, String)>,
    body: Cmd<uf::RemoveInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| {
            let path = uf::FieldPath {
                ws: &ws,
                coll: &id,
                field: &field,
            };
            uf::restore(tx, j, env, c, path, body.body)
        },
    )
    .await
}

pub async fn move_field(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id, field)): Path<(String, String, String)>,
    body: Cmd<uf::MoveInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| {
            let path = uf::FieldPath {
                ws: &ws,
                coll: &id,
                field: &field,
            };
            uf::move_to(tx, j, env, c, path, body.body)
        },
    )
    .await
}

pub async fn retype_field(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id, field)): Path<(String, String, String)>,
    body: Cmd<uf::AddInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| {
            let path = uf::FieldPath {
                ws: &ws,
                coll: &id,
                field: &field,
            };
            uf::retype(tx, j, env, c, path, body.body)
        },
    )
    .await
}
