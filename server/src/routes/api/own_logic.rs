//! Own processes, actions and rules (docs/058): made, changed and deleted in a workspace.
//! Detaching an own process or action is the same call as for a package one.

use axum::{
    extract::{Path, State},
    http::StatusCode,
};
use serde::Deserialize;

use super::{command, ApiCaller, Cmd};
use crate::commands::own_logic as own;
use crate::error::ApiResult;
use crate::AppState;

pub async fn create_process(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, coll)): Path<(String, String)>,
    body: Cmd<own::ProcessInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, j, env, c| own::create_process(tx, j, env, c, (&ws, &coll), body.body),
    )
    .await
}

pub async fn update_process(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, coll, id)): Path<(String, String, String)>,
    body: Cmd<own::ProcessInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| own::update_process(tx, j, env, c, (&ws, &coll, &id), body.body),
    )
    .await
}

pub async fn create_action(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, coll)): Path<(String, String)>,
    body: Cmd<own::ActionInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, j, env, c| own::create_action(tx, j, env, c, (&ws, &coll), body.body),
    )
    .await
}

pub async fn update_action(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, coll, id)): Path<(String, String, String)>,
    body: Cmd<own::ActionInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| own::update_action(tx, j, env, c, (&ws, &coll, &id), body.body),
    )
    .await
}

pub async fn create_rule(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, section)): Path<(String, String)>,
    body: Cmd<own::RuleInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, j, env, c| own::create_rule(tx, j, env, c, (&ws, &section), body.body),
    )
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeleteInput {
    pub revision: i64,
}

pub async fn delete_rule(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<DeleteInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| own::delete_rule(tx, j, env, c, (&ws, &id), body.body.revision),
    )
    .await
}
