//! Who is making the request. This service has no accounts of its own: people sign in
//! through abuzhuma (`accounts.rs`) and get a session of this service (`session.rs`).
//!
//! Handlers declare what they need by extractor:
//! - [`PageUser`]: a page for signed-in people; others are sent to sign in and come back;
//! - [`ApiUser`]: an API call; others get `401` JSON.

pub mod accounts;
pub mod session;

use axum::{
    extract::{FromRequestParts, OriginalUri},
    http::{request::Parts, StatusCode},
    response::{IntoResponse, Redirect, Response},
};

use crate::db::{sessions, users::User};
use crate::error::api_error;
use crate::AppState;

async fn session_user(parts: &Parts, state: &AppState) -> Result<Option<User>, Response> {
    let Some(token) = session::session_token(&parts.headers) else {
        return Ok(None);
    };
    let hash = session::token_hash(token);
    state
        .db
        .read(move |c| sessions::user(c, &hash))
        .await
        .map_err(|e| {
            tracing::error!("session lookup: {e:#}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        })
}

/// Percent-encode a path for the `next` query value.
pub fn encode_next(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for b in path.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub struct PageUser(pub User);

impl FromRequestParts<AppState> for PageUser {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Response> {
        if let Some(user) = session_user(parts, state).await? {
            return Ok(PageUser(user));
        }
        let here = parts
            .extensions
            .get::<OriginalUri>()
            .and_then(|u| u.0.path_and_query().map(|p| p.as_str().to_string()))
            .unwrap_or_else(|| "/".to_string());
        let login = format!("/auth/login?next={}", encode_next(&here));
        Err(Redirect::to(&login).into_response())
    }
}

pub struct ApiUser(pub User);

impl FromRequestParts<AppState> for ApiUser {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Response> {
        match session_user(parts, state).await? {
            Some(user) => Ok(ApiUser(user)),
            None => Err(api_error(
                StatusCode::UNAUTHORIZED,
                "unauthorized",
                "Sign in first.",
            )),
        }
    }
}

/// The signed-in user if there is one; never rejects. For pages open to everyone.
pub struct MaybeUser(pub Option<User>);

impl FromRequestParts<AppState> for MaybeUser {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Response> {
        Ok(MaybeUser(session_user(parts, state).await?))
    }
}
