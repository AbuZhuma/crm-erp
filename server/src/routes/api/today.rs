//! «Сегодня» (docs/023): one day from every table of the workspace, and the report of a
//! task on a day.

use axum::{
    extract::{Path, State},
    http::StatusCode,
};

use super::{command, query, ApiCaller, Cmd, Params};
use crate::commands::{course_calendar, course_day, course_review, flashcards, today};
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

/// Query parameter: `day=YYYY-MM-DD`, the member's today without it.
pub async fn course_day(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    p: Params,
) -> ApiResult {
    query(&state, move |conn, env| {
        course_day::day(conn, env, &c, &ws, &p.0)
    })
    .await
}

/// Query parameter: `month=YYYY-MM`, the member's current month without it.
pub async fn course_calendar(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    p: Params,
) -> ApiResult {
    query(&state, move |conn, env| {
        course_calendar::month(conn, env, &c, &ws, &p.0)
    })
    .await
}

pub async fn course_review(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<course_review::ReviewInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| course_review::review(tx, j, env, c, &ws, body.body),
    )
    .await
}

pub async fn course_weak(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<course_review::WeakInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| course_review::weak(tx, j, env, c, &ws, body.body),
    )
    .await
}

pub async fn flashcard_answer(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    body: Cmd<flashcards::AnswerInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| flashcards::answer(tx, j, env, c, &ws, &id, body.body),
    )
    .await
}
