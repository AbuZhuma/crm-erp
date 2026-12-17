//! The caller's account and API tokens.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};

use super::{json, read, ApiCaller, Cmd};
use crate::auth::caller::TOKEN_PREFIX;
use crate::auth::session::{new_token, token_hash};
use crate::commands::{access, clean_name, Caller, Via};
use crate::db::tokens::{self, Token};
use crate::db::{new_id, now_ms};
use crate::error::{ApiError, ApiResult};
use crate::AppState;

const MAX_TOKENS: i64 = 50;
const MAX_TOKEN_DAYS: i64 = 3650;

#[derive(Serialize)]
struct Me {
    public_id: String,
    username: String,
    timezone: String,
    lang: Option<String>,
    account_created_at: String,
    /// How this request was authenticated: `ui` (session) or `api` (token).
    via: &'static str,
    read_only: bool,
}

pub async fn me(ApiCaller(c): ApiCaller) -> ApiResult {
    json(Me {
        public_id: c.user.public_id,
        username: c.user.username,
        timezone: c.user.timezone,
        lang: c.user.lang,
        account_created_at: c.user.account_created_at,
        via: c.via.name(),
        read_only: c.read_only,
    })
}

/// Tokens are managed from a session only: a token cannot make or see other tokens.
fn session_only(c: &Caller) -> Result<(), ApiError> {
    if c.via == Via::Api {
        return Err(ApiError::forbidden(
            "session_required",
            "Manage API tokens from a signed-in session.",
        ));
    }
    Ok(())
}

pub async fn tokens(State(state): State<AppState>, ApiCaller(c): ApiCaller) -> ApiResult {
    session_only(&c)?;
    let user = c.user.public_id.clone();
    json(read(&state, move |conn| Ok(tokens::list(conn, &user)?)).await?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateToken {
    name: String,
    #[serde(default)]
    read_only: bool,
    /// Limit to these workspaces; absent: all of the user's.
    workspaces: Option<Vec<String>>,
    /// Absent: the token does not expire.
    expires_in_days: Option<i64>,
}

#[derive(Serialize)]
struct NewToken {
    /// Shown once; only its hash is kept.
    token: String,
    #[serde(flatten)]
    info: Token,
}

pub async fn create_token(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    cmd: Cmd<CreateToken>,
) -> ApiResult {
    session_only(&c)?;
    let input = cmd.body;
    let name = clean_name(&input.name, "name")?;
    if let Some(days) = input.expires_in_days {
        if !(1..=MAX_TOKEN_DAYS).contains(&days) {
            return Err(
                ApiError::invalid("invalid_expiry", format!("1..={MAX_TOKEN_DAYS} days"))
                    .field("expires_in_days"),
            );
        }
    }
    let secret = format!("{TOKEN_PREFIX}{}", new_token().0);
    let hash = token_hash(&secret);
    let now = now_ms();
    let token = Token {
        id: new_id(),
        user_id: c.user.public_id.clone(),
        name,
        read_only: input.read_only,
        workspaces: input.workspaces,
        created_at: now,
        expires_at: input.expires_in_days.map(|d| now + d * 24 * 3600 * 1000),
        last_used_at: None,
    };
    let saved = token.clone();
    let env = state.env();
    state
        .db
        .write(move |tx| {
            if tokens::count_live(tx, &saved.user_id)? >= MAX_TOKENS {
                return Err(ApiError::conflict(
                    "limit_reached",
                    format!("At most {MAX_TOKENS} API tokens; revoke one first."),
                )
                .into());
            }
            for ws in saved.workspaces.iter().flatten() {
                access::workspace(tx, &env, &c, ws, access::Need::Read)
                    .map_err(|e| e.field("workspaces"))?;
            }
            tokens::insert(tx, &saved, &hash)
        })
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(NewToken {
            token: secret,
            info: token,
        }),
    )
        .into_response())
}

pub async fn revoke_token(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(id): Path<String>,
) -> ApiResult {
    session_only(&c)?;
    let user = c.user.public_id.clone();
    let done = state
        .db
        .write(move |tx| tokens::revoke(tx, &user, &id, now_ms()))
        .await?;
    if !done {
        return Err(ApiError::not_found("token"));
    }
    Ok(StatusCode::NO_CONTENT.into_response())
}
