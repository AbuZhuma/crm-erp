//! JSON API, `/api/v1` (docs/007). The interface will use it too.
//!
//! - Access: session cookie or `Authorization: Bearer crm_...` ([`ApiCaller`]).
//! - Commands take a JSON body and an optional `Idempotency-Key` header ([`Cmd`]).
//! - Errors: `{"code", "message", "field"?, "details"?}` ([`ApiError`]).

mod access;
mod actions;
mod builder;
mod catalog;
mod discovery;
mod export;
mod files;
mod interfaces;
mod live;
mod locks;
mod market;
mod me;
mod members;
mod metrics;
mod org;
mod own_logic;
mod paths;
mod processes;
mod records;
mod rules;
mod stopwatch;
mod structure;
mod today;
mod transfer;
mod workspaces;

pub use paths::router;
pub use transfer::receive;

use axum::{
    body::Bytes,
    extract::{FromRequest, Query, Request},
    http::{header, Method, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use rusqlite::Connection;
use serde::{de::DeserializeOwned, Serialize};
use sha2::{Digest, Sha256};

use crate::commands::{self, Caller, CommandKey, Env, Journal};
use crate::error::{ApiError, ApiResult};
use crate::AppState;

pub use crate::auth::ApiCaller;

const KEY_MAX: usize = 100;

pub fn json<T: Serialize>(value: T) -> ApiResult {
    Ok(Json(value).into_response())
}

/// Run a query on a reader connection.
pub async fn read<T, F>(state: &AppState, f: F) -> ApiResult<T>
where
    T: Send + 'static,
    F: FnOnce(&Connection) -> Result<T, ApiError> + Send + 'static,
{
    Ok(state
        .db
        .read(move |c| f(c).map_err(anyhow::Error::from))
        .await?)
}

/// Run a query with the commands' environment on a reader connection.
pub async fn query<T, F>(state: &AppState, f: F) -> ApiResult
where
    T: Serialize + Send + 'static,
    F: FnOnce(&Connection, &Env) -> Result<T, ApiError> + Send + 'static,
{
    let env = state.env();
    json(read(state, move |conn| f(conn, &env)).await?)
}

/// Run a command through the pipeline with the commands' environment.
pub async fn command<T, F>(
    state: &AppState,
    caller: &Caller,
    key: Option<CommandKey>,
    status: StatusCode,
    f: F,
) -> ApiResult
where
    T: Serialize,
    F: FnOnce(&rusqlite::Transaction, &mut Journal, &Env, &Caller) -> Result<T, ApiError>
        + Send
        + 'static,
{
    let env = state.env();
    commands::run(state, caller, key, status, move |tx, j, c| {
        f(tx, j, &env, c)
    })
    .await
}

/// A command body: JSON (an empty body counts as `{}`) and the idempotency key.
pub struct Cmd<T> {
    pub body: T,
    pub key: Option<CommandKey>,
}

impl<T: DeserializeOwned> FromRequest<AppState> for Cmd<T> {
    type Rejection = Response;

    async fn from_request(req: Request, state: &AppState) -> Result<Self, Response> {
        let method = req.method().clone();
        let path = req.uri().path().to_string();
        let key = match req.headers().get("idempotency-key") {
            None => None,
            Some(v) => {
                let id = v
                    .to_str()
                    .ok()
                    .filter(|s| !s.is_empty() && s.len() <= KEY_MAX)
                    .ok_or_else(|| {
                        ApiError::bad_request(
                            "invalid_idempotency_key",
                            format!("1 to {KEY_MAX} visible ASCII characters"),
                        )
                        .into_response()
                    })?;
                Some(id.to_string())
            }
        };
        let is_json = req
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| {
                v.split(';')
                    .next()
                    .is_some_and(|m| m.trim() == "application/json")
            });
        let bytes = Bytes::from_request(req, state)
            .await
            .map_err(IntoResponse::into_response)?;
        if !bytes.is_empty() && !is_json {
            return Err(ApiError::new(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "json_required",
                "Send the body as application/json.",
            )
            .into_response());
        }
        let text: &[u8] = if bytes.is_empty() { b"{}" } else { &bytes };
        let body: T = serde_json::from_slice(text)
            .map_err(|e| ApiError::bad_request("invalid_body", e.to_string()).into_response())?;
        let key = key.map(|id| {
            let mut h = Sha256::new();
            h.update(method.as_str());
            h.update(b"\n");
            h.update(path.as_bytes());
            h.update(b"\n");
            h.update(&bytes);
            CommandKey {
                id,
                request_hash: hex::encode(h.finalize()),
            }
        });
        if method == Method::GET {
            return Err(
                ApiError::bad_request("invalid_method", "commands are not GET").into_response(),
            );
        }
        Ok(Cmd { body, key })
    }
}

/// The body of commands that take no input: nothing, or `{}`.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Empty {}

/// Query parameters as a list: filters may repeat (`f.day=gte:...&f.day=lt:...`).
pub struct Params(pub Vec<(String, String)>);

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for Params {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        _: &S,
    ) -> Result<Self, ApiError> {
        Query::<Vec<(String, String)>>::try_from_uri(&parts.uri)
            .map(|Query(q)| Params(q))
            .map_err(|e| ApiError::bad_request("invalid_query", e.body_text()))
    }
}

impl Params {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// Refuse parameters outside `allowed`.
    pub fn only(&self, allowed: &[&str]) -> Result<(), ApiError> {
        match self.0.iter().find(|(k, _)| !allowed.contains(&k.as_str())) {
            Some((k, _)) => Err(ApiError::bad_request(
                "unknown_parameter",
                "unknown query parameter",
            )
            .field(k.clone())),
            None => Ok(()),
        }
    }

    pub fn int(&self, key: &str) -> Result<Option<i64>, ApiError> {
        self.get(key)
            .map(|v| {
                v.parse::<i64>().map_err(|_| {
                    ApiError::bad_request("invalid_parameter", "expected a whole number").field(key)
                })
            })
            .transpose()
    }
}
