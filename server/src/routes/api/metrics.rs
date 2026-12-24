//! Metrics and widgets (docs/023): a metric over any table that fits it, and what a
//! widget block of a page shows.

use axum::extract::{Path, State};

use super::{query, ApiCaller, Cmd, Params};
use crate::commands::{metrics, widget_data};
use crate::error::ApiResult;
use crate::AppState;

/// Query parameters: `period=day|week|month|quarter|year`, `from`, `to` (`YYYY-MM-DD`),
/// `range=all`, `compare=1`, `transform=cumulative|avg7`.
pub async fn of_collection(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, coll, metric)): Path<(String, String, String)>,
    p: Params,
) -> ApiResult {
    query(&state, move |conn, env| {
        metrics::of_collection(conn, env, &c, &ws, &coll, &metric, &p.0)
    })
    .await
}

pub async fn block_data(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, page, n)): Path<(String, String, usize)>,
    p: Params,
) -> ApiResult {
    query(&state, move |conn, env| {
        widget_data::block(conn, env, &c, &ws, &page, n, &p.0)
    })
    .await
}

/// What the analytics screen counts in a table.
pub async fn query_collection(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, coll)): Path<(String, String)>,
    input: Cmd<metrics::QueryInput>,
) -> ApiResult {
    // A question, not a change: read like a GET; a key would mean nothing.
    query(&state, move |conn, env| {
        metrics::query(conn, env, &c, &ws, &coll, input.body)
    })
    .await
}
