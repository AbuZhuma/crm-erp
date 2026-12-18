//! What the interface scripts load once per server version: their strings and the
//! package catalog. Both are fixed while the server runs, and the version is part of the
//! address, so browsers keep them for good.

use axum::{
    extract::{Path, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
};

use crate::auth::PageUser;
use crate::i18n::Lang;
use crate::AppState;

const FOREVER: &str = "private, max-age=31536000, immutable";

fn json(body: String) -> Response {
    (
        [
            (header::CONTENT_TYPE, "application/json"),
            (header::CACHE_CONTROL, FOREVER),
        ],
        body,
    )
        .into_response()
}

/// `/ui/<version>/strings/<lang>`: interface strings for scripts, `{"key": "text"}`.
pub async fn strings(Path(lang): Path<String>) -> Response {
    let Some(lang) = Lang::from_tag(&lang) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let map: serde_json::Map<String, serde_json::Value> = lang
        .ui()
        .iter()
        .map(|(k, v)| (k.to_string(), (*v).into()))
        .collect();
    json(serde_json::Value::Object(map).to_string())
}

/// `/ui/<version>/catalog`: the same catalog as `/api/v1/catalog`.
pub async fn catalog(State(state): State<AppState>, _user: PageUser) -> Response {
    json(state.catalog.as_str().to_string())
}
