//! Actions (docs/023): attaching them to collections, which ones a record or a table has,
//! and running them.

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
};
use serde::Deserialize;

use super::{command, query, ApiCaller, Cmd};
use crate::commands::actions::{self, Over};
use crate::error::ApiResult;
use crate::AppState;

pub async fn attach(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, coll)): Path<(String, String)>,
    body: Cmd<actions::AttachInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| actions::attach(tx, j, env, c, (&ws, &coll), body.body),
    )
    .await
}

pub async fn detach(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, coll, action)): Path<(String, String, String)>,
    body: Cmd<actions::DetachInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| actions::detach(tx, j, env, c, (&ws, &coll, &action), body.body),
    )
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AvailableQuery {
    /// A record of the collection: whether each action can run on it now.
    record: Option<String>,
}

pub async fn available(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, coll)): Path<(String, String)>,
    Query(q): Query<AvailableQuery>,
) -> ApiResult {
    query(&state, move |conn, env| {
        actions::available(conn, env, &c, &ws, &coll, q.record.as_deref())
    })
    .await
}

pub async fn run_on_record(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id, action)): Path<(String, String, String)>,
    body: Cmd<actions::RunInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| {
            actions::run(tx, j, env, c, &ws, (Over::Record(&id), &action), body.body)
        },
    )
    .await
}

pub async fn run_on_collection(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, coll, action)): Path<(String, String, String)>,
    body: Cmd<actions::RunInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| {
            actions::run(
                tx,
                j,
                env,
                c,
                &ws,
                (Over::Collection(&coll), &action),
                body.body,
            )
        },
    )
    .await
}
