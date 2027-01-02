//! Who is making the request. Accounts are this service's own (docs/051): a login and a
//! password (`local.rs`), a browser session (`session.rs`) or an API token (`caller.rs`).
//!
//! Handlers declare what they need by extractor:
//! - [`PageUser`]: a page for signed-in people; others are sent to sign in and come back;
//! - [`ApiCaller`]: an API call, by session or API token; others get `401` JSON.

pub mod admin;
pub mod caller;
pub mod client_ip;
pub mod limits;
pub mod links;
pub mod local;
pub mod password;
pub mod session;

pub use caller::ApiCaller;
pub use client_ip::ClientIp;

use axum::{
    extract::{FromRequestParts, OriginalUri},
    http::{request::Parts, HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
};

use crate::db::{sessions, users::User};
use crate::AppState;

async fn session_user(headers: &HeaderMap, state: &AppState) -> Result<Option<User>, Response> {
    let Some(token) = session::session_token(headers) else {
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
        if let Some(user) = session_user(&parts.headers, state).await? {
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

/// The signed-in user if there is one; never rejects. For pages open to everyone.
pub struct MaybeUser(pub Option<User>);

impl FromRequestParts<AppState> for MaybeUser {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Response> {
        Ok(MaybeUser(session_user(&parts.headers, state).await?))
    }
}
