//! Sections, collections and user fields of a workspace.

use axum::{
    extract::{Path, State},
    http::StatusCode,
};

use super::{json, read, ApiCaller, Cmd, Empty};
use crate::commands::{self, collections as coll, read as q, sections as sec, user_fields as uf};
use crate::error::ApiResult;
use crate::AppState;

pub async fn sections(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
) -> ApiResult {
    json(read(&state, move |conn| q::sections(conn, &c, &ws)).await?)
}

pub async fn section(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
) -> ApiResult {
    json(read(&state, move |conn| q::section(conn, &c, &ws, &id)).await?)
}

pub async fn create_section(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<sec::CreateInput>,
) -> ApiResult {
    commands::run(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, j, c| sec::create(tx, j, c, &ws, body.body),
    )
    .await
}

pub async fn update_section(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<sec::UpdateInput>,
) -> ApiResult {
    commands::run(&state, &c, body.key, StatusCode::OK, move |tx, j, c| {
        sec::update(tx, j, c, &ws, &id, body.body)
    })
    .await
}

pub async fn archive_section(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<Empty>,
) -> ApiResult {
    commands::run(&state, &c, body.key, StatusCode::OK, move |tx, j, c| {
        sec::set_archived(tx, j, c, &ws, &id, true)
    })
    .await
}

pub async fn restore_section(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<Empty>,
) -> ApiResult {
    commands::run(&state, &c, body.key, StatusCode::OK, move |tx, j, c| {
        sec::set_archived(tx, j, c, &ws, &id, false)
    })
    .await
}

pub async fn collections(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
) -> ApiResult {
    json(read(&state, move |conn| q::collections(conn, &c, &ws)).await?)
}

pub async fn collection(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
) -> ApiResult {
    json(read(&state, move |conn| q::collection(conn, &c, &ws, &id)).await?)
}

pub async fn create_collection(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<coll::CreateInput>,
) -> ApiResult {
    let reg = state.registry.clone();
    commands::run(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, j, c| coll::create(tx, j, c, &reg, &ws, body.body),
    )
    .await
}

pub async fn update_collection(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<coll::UpdateInput>,
) -> ApiResult {
    commands::run(&state, &c, body.key, StatusCode::OK, move |tx, j, c| {
        coll::update(tx, j, c, &ws, &id, body.body)
    })
    .await
}

pub async fn archive_collection(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<Empty>,
) -> ApiResult {
    commands::run(&state, &c, body.key, StatusCode::OK, move |tx, j, c| {
        coll::set_archived(tx, j, c, &ws, &id, true)
    })
    .await
}

pub async fn restore_collection(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<Empty>,
) -> ApiResult {
    commands::run(&state, &c, body.key, StatusCode::OK, move |tx, j, c| {
        coll::set_archived(tx, j, c, &ws, &id, false)
    })
    .await
}

pub async fn add_field(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<uf::AddInput>,
) -> ApiResult {
    let reg = state.registry.clone();
    commands::run(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, j, c| uf::add(tx, j, c, &reg, &ws, &id, body.body),
    )
    .await
}

pub async fn update_field(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id, field)): Path<(String, String, String)>,
    body: Cmd<uf::UpdateInput>,
) -> ApiResult {
    let reg = state.registry.clone();
    commands::run(&state, &c, body.key, StatusCode::OK, move |tx, j, c| {
        uf::update(
            tx,
            j,
            c,
            &reg,
            uf::FieldPath {
                ws: &ws,
                coll: &id,
                field: &field,
            },
            body.body,
        )
    })
    .await
}

pub async fn remove_field(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id, field)): Path<(String, String, String)>,
    body: Cmd<uf::RemoveInput>,
) -> ApiResult {
    let reg = state.registry.clone();
    commands::run(&state, &c, body.key, StatusCode::OK, move |tx, j, c| {
        uf::remove(
            tx,
            j,
            c,
            &reg,
            uf::FieldPath {
                ws: &ws,
                coll: &id,
                field: &field,
            },
            body.body,
        )
    })
    .await
}
