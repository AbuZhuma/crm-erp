//! `/catalog`: packages and details. The same for everyone, built once at start.

use axum::{
    extract::{Path, State},
    http::header,
    response::IntoResponse,
};

use super::{json, ApiCaller};
use crate::error::{ApiError, ApiResult};
use crate::AppState;

pub async fn list(State(state): State<AppState>, _: ApiCaller) -> ApiResult {
    Ok((
        [(header::CONTENT_TYPE, "application/json")],
        state.catalog.as_str().to_owned(),
    )
        .into_response())
}

pub async fn detail(
    State(state): State<AppState>,
    _: ApiCaller,
    Path(id): Path<String>,
) -> ApiResult {
    match crate::catalog::detail(&state.registry, &id) {
        Some(v) => json(v),
        None => Err(ApiError::not_found("detail")),
    }
}
