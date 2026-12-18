//! Role assignments, grants, visibility rules and `explain`.

use axum::{
    extract::{Path, State},
    http::StatusCode,
};
use serde_json::json;

use super::{command, query, ApiCaller, Cmd, Empty, Params};
use crate::access::Scope;
use crate::commands::grants as g;
use crate::commands::read::{self as q, Question};
use crate::db::grants::Kind;
use crate::error::{ApiError, ApiResult};
use crate::AppState;

/// All assignments, grants and visibility rules at once.
pub async fn all(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
) -> ApiResult {
    query(&state, move |conn, env| g::list(conn, env, &c, &ws)).await
}

/// The caller's own rights in the workspace, for the interface.
pub async fn mine(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
) -> ApiResult {
    query(&state, move |conn, env| {
        crate::commands::mine::mine(conn, env, &c, &ws)
    })
    .await
}

/// One kind of the three, from the same list.
async fn one_kind(
    state: AppState,
    c: crate::commands::Caller,
    ws: String,
    kind: Kind,
) -> ApiResult {
    query(&state, move |conn, env| {
        let all = g::list(conn, env, &c, &ws)?;
        Ok(match kind {
            Kind::Assignment => json!(all.assignments),
            Kind::Grant => json!(all.grants),
            Kind::Rule => json!(all.visibility),
        })
    })
    .await
}

pub async fn assignments(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
) -> ApiResult {
    one_kind(state, c, ws, Kind::Assignment).await
}

pub async fn grants(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
) -> ApiResult {
    one_kind(state, c, ws, Kind::Grant).await
}

pub async fn visibility(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
) -> ApiResult {
    one_kind(state, c, ws, Kind::Rule).await
}

pub async fn assign(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<g::AssignInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, j, env, c| g::assign(tx, j, env, c, &ws, body.body),
    )
    .await
}

pub async fn grant(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<g::GrantInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, j, env, c| g::grant(tx, j, env, c, &ws, body.body),
    )
    .await
}

pub async fn rule(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<g::RuleInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, j, env, c| g::rule(tx, j, env, c, &ws, body.body),
    )
    .await
}

async fn delete(
    state: AppState,
    c: crate::commands::Caller,
    (ws, id): (String, String),
    body: Cmd<Empty>,
    kind: Kind,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, j, env, c| g::delete(tx, j, env, c, (&ws, &id), kind),
    )
    .await
}

pub async fn unassign(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(path): Path<(String, String)>,
    body: Cmd<Empty>,
) -> ApiResult {
    delete(state, c, path, body, Kind::Assignment).await
}

pub async fn ungrant(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(path): Path<(String, String)>,
    body: Cmd<Empty>,
) -> ApiResult {
    delete(state, c, path, body, Kind::Grant).await
}

pub async fn unrule(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(path): Path<(String, String)>,
    body: Cmd<Empty>,
) -> ApiResult {
    delete(state, c, path, body, Kind::Rule).await
}

/// `?member=&permission=&scope=` or `?member=&record=`; without `member`, about yourself.
pub async fn explain(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    p: Params,
) -> ApiResult {
    p.only(&["member", "permission", "scope", "record"])?;
    let bad = |m: &str, f: &str| ApiError::bad_request("invalid_parameter", m.to_string()).field(f);
    let question = match (p.get("permission"), p.get("scope"), p.get("record")) {
        (Some(atom), scope, None) => Question::Permission {
            atom: atom.to_string(),
            scope: Scope::parse(scope.unwrap_or("workspace")).ok_or_else(|| {
                bad(
                    "workspace, section:<id>, collection:<id> or field:<collection>:<field>",
                    "scope",
                )
            })?,
        },
        (None, None, Some(record)) => Question::Record(record.to_string()),
        _ => {
            return Err(bad(
                "ask about `permission` (and `scope`) or about a `record`",
                "permission",
            ))
        }
    };
    let member = p.get("member").map(str::to_string);
    query(&state, move |conn, env| {
        q::explain(conn, env, &c, &ws, member.as_deref(), question)
    })
    .await
}
