//! «Сегодня» (docs/023): one day from every table of the workspace, and the report of a
//! task on a day.

use axum::{
    extract::{Path, State},
    http::StatusCode,
};

use super::{command, query, ApiCaller, Cmd, Params};
use crate::commands::today;
use crate::error::ApiResult;
use crate::AppState;

/// Query parameter: `day=YYYY-MM-DD`, the member's today without it.
pub async fn day(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    p: Params,
) -> ApiResult {
    query(&state, move |conn, env| {
        today::day(conn, env, &c, &ws, &p.0)
    })
    .await
}

/// Query parameters: `from`, `to` (this week without them), `by` (`direction`).
pub async fn plan(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    p: Params,
) -> ApiResult {
    query(&state, move |conn, env| {
        crate::commands::today_plan(conn, env, &c, &ws, &p.0)
    })
    .await
}

pub async fn report(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<today::ReportInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| today::report(tx, j, env, c, &ws, body.body),
    )
    .await
}
