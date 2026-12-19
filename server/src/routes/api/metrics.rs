//! Metrics and widgets (docs/023): a metric over any table that fits it, and what a
//! widget block of a page shows.

use axum::extract::{Path, State};

use super::{query, ApiCaller, Params};
use crate::commands::{metrics, widget_data};
use crate::error::ApiResult;
use crate::AppState;

/// Query parameters: `period=day|week|month`, `from`, `to` (`YYYY-MM-DD`).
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
) -> ApiResult {
    query(&state, move |conn, env| {
        widget_data::block(conn, env, &c, &ws, &page, n)
    })
    .await
}
