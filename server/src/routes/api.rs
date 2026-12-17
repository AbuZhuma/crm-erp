//! JSON API, `/api/v1`. The interface itself will work through it; for now it holds the
//! account of the caller. Errors: `{"code", "message"}` (see `error.rs`).

use axum::{response::IntoResponse, Json};
use serde::Serialize;

use crate::auth::ApiUser;
use crate::error::AppResult;

#[derive(Serialize)]
struct Me {
    public_id: String,
    username: String,
    timezone: String,
    lang: Option<String>,
    account_created_at: String,
}

pub async fn me(ApiUser(u): ApiUser) -> AppResult {
    Ok(Json(Me {
        public_id: u.public_id,
        username: u.username,
        timezone: u.timezone,
        lang: u.lang,
        account_created_at: u.account_created_at,
    })
    .into_response())
}
