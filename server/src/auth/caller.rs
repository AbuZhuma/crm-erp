//! Who calls the API: a browser session (`crm_sid` cookie) or an API token
//! (`Authorization: Bearer crm_...`). Either way the result is a [`Caller`], and every
//! caller passes the request limit.

use axum::{
    extract::FromRequestParts,
    http::{header, request::Parts, HeaderMap},
    response::{IntoResponse, Response},
};

use super::session::token_hash;
use crate::commands::{Caller, Via};
use crate::db::{now_ms, tokens};
use crate::error::ApiError;
use crate::AppState;

/// Prefix of API tokens, so a leaked one is easy to recognise.
pub const TOKEN_PREFIX: &str = "crm_";
/// `last_used_at` is refreshed at most this often, to keep reads free of writes.
const TOUCH_EVERY_MS: i64 = 60_000;

pub struct ApiCaller(pub Caller);

fn internal(e: anyhow::Error) -> Response {
    ApiError::from(e).into_response()
}

async fn from_token(state: &AppState, value: &str) -> Result<(Caller, String), Response> {
    let token = value
        .strip_prefix("Bearer ")
        .filter(|t| t.starts_with(TOKEN_PREFIX))
        .ok_or_else(|| ApiError::unauthorized().into_response())?;
    let hash = token_hash(token);
    let now = now_ms();
    let (token, user) = state
        .db
        .read(move |c| tokens::find_live(c, &hash, now))
        .await
        .map_err(internal)?
        .ok_or_else(|| ApiError::unauthorized().into_response())?;
    if token.last_used_at.is_none_or(|t| now - t > TOUCH_EVERY_MS) {
        let db = state.db.clone();
        let id = token.id.clone();
        tokio::spawn(async move {
            if let Err(e) = db.write(move |c| tokens::touch(c, &id, now)).await {
                tracing::warn!("token last use: {e:#}");
            }
        });
    }
    let key = format!("t:{}", token.id);
    Ok((
        Caller {
            user,
            via: Via::Api,
            read_only: token.read_only,
            workspaces: token.workspaces,
        },
        key,
    ))
}

/// Who sends these headers: an API token, else a browser session; `401` for neither.
/// Also the `key` their requests are counted under.
pub async fn identify(state: &AppState, headers: &HeaderMap) -> Result<(Caller, String), Response> {
    if let Some(v) = headers.get(header::AUTHORIZATION) {
        return from_token(state, v.to_str().unwrap_or_default()).await;
    }
    let user = super::session_user(headers, state)
        .await?
        .ok_or_else(|| ApiError::unauthorized().into_response())?;
    let key = format!("u:{}", user.public_id);
    Ok((
        Caller {
            user,
            via: Via::Ui,
            read_only: false,
            workspaces: None,
        },
        key,
    ))
}

impl FromRequestParts<AppState> for ApiCaller {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Response> {
        let (caller, key) = identify(state, &parts.headers).await?;
        if let Err(retry) = state.limiter.check(&key) {
            let mut resp = ApiError::new(
                axum::http::StatusCode::TOO_MANY_REQUESTS,
                "rate_limited",
                format!("Too many requests; retry in {retry} s."),
            )
            .into_response();
            resp.headers_mut().insert(header::RETRY_AFTER, retry.into());
            return Err(resp);
        }
        Ok(ApiCaller(caller))
    }
}
