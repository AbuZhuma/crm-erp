//! The marketplace (docs/072): directions, builds, the caller's collection, installs and
//! publishers. None of it belongs to one workspace; installs write into one.

use axum::{
    extract::{Path, State},
    http::StatusCode,
};

use super::{command, query, ApiCaller, Cmd, Empty, Params};
use crate::commands::market::{self as m, builds, install, install_blocks, people, reads};
use crate::error::{ApiError, ApiResult};
use crate::AppState;

pub async fn me(State(state): State<AppState>, ApiCaller(c): ApiCaller) -> ApiResult {
    query(&state, move |conn, env| m::me(conn, env, &c)).await
}

pub async fn categories(State(state): State<AppState>, ApiCaller(c): ApiCaller) -> ApiResult {
    query(&state, move |conn, env| people::categories(conn, env, &c)).await
}

pub async fn create_category(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    body: Cmd<people::CategoryInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, _, env, c| people::create_category(tx, env, c, body.body),
    )
    .await
}

pub async fn update_category(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(id): Path<String>,
    body: Cmd<people::CategoryInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, _, env, c| people::update_category(tx, env, c, &id, body.body),
    )
    .await
}

pub async fn list(State(state): State<AppState>, ApiCaller(c): ApiCaller, p: Params) -> ApiResult {
    p.only(&["category", "kind", "q"])?;
    let s = reads::Search {
        category: p.get("category").map(str::to_string),
        kind: p.get("kind").map(str::to_string),
        q: p.get("q").map(str::to_string),
    };
    query(&state, move |conn, _| reads::list(conn, &c, &s)).await
}

pub async fn mine(State(state): State<AppState>, ApiCaller(c): ApiCaller, p: Params) -> ApiResult {
    p.only(&["all"])?;
    let all = match p.get("all") {
        None | Some("false") => false,
        Some("true") => true,
        Some(_) => {
            return Err(ApiError::invalid("invalid_query", "`all` is true or false").field("all"))
        }
    };
    query(&state, move |conn, env| reads::mine(conn, env, &c, all)).await
}

pub async fn get(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(id): Path<String>,
) -> ApiResult {
    query(&state, move |conn, env| reads::get(conn, env, &c, &id)).await
}

pub async fn create(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    body: Cmd<builds::CreateInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, _, env, c| builds::create(tx, env, c, body.body),
    )
    .await
}

pub async fn about(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(id): Path<String>,
    body: Cmd<builds::AboutInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, _, env, c| builds::about(tx, env, c, &id, body.body),
    )
    .await
}

pub async fn retake(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(id): Path<String>,
    body: Cmd<builds::ContentInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, _, env, c| builds::retake(tx, env, c, &id, body.body),
    )
    .await
}

pub async fn publish(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(id): Path<String>,
    body: Cmd<Empty>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, _, env, c| builds::publish(tx, env, c, &id),
    )
    .await
}

pub async fn hide(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(id): Path<String>,
    body: Cmd<Empty>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, _, env, c| builds::set_hidden(tx, env, c, &id, true),
    )
    .await
}

pub async fn show(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(id): Path<String>,
    body: Cmd<Empty>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, _, env, c| builds::set_hidden(tx, env, c, &id, false),
    )
    .await
}

pub async fn delete(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(id): Path<String>,
    body: Cmd<Empty>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, _, env, c| {
            builds::delete(tx, env, c, &id).map(|()| serde_json::json!({ "deleted": id }))
        },
    )
    .await
}

pub async fn install(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(id): Path<String>,
    body: Cmd<install::InstallInput>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::CREATED,
        move |tx, j, env, c| install::install(tx, j, env, c, &id, body.body),
    )
    .await
}

pub async fn fit(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(id): Path<String>,
    p: Params,
) -> ApiResult {
    p.only(&["workspace", "page"])?;
    let need = |k: &str| {
        p.get(k).map(str::to_string).ok_or_else(|| {
            ApiError::invalid("invalid_query", format!("`{k}` is required")).field(k)
        })
    };
    let (ws, page) = (need("workspace")?, need("page")?);
    query(&state, move |conn, env| {
        install_blocks::fit(conn, env, &c, &id, &ws, &page)
    })
    .await
}

pub async fn collection(State(state): State<AppState>, ApiCaller(c): ApiCaller) -> ApiResult {
    query(&state, move |conn, _| people::collection(conn, &c)).await
}

pub async fn collect(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(id): Path<String>,
    body: Cmd<Empty>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, _, env, c| people::collect(tx, env, c, &id),
    )
    .await
}

pub async fn uncollect(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(id): Path<String>,
    body: Cmd<Empty>,
) -> ApiResult {
    command(&state, &c, body.key, StatusCode::OK, move |tx, _, _, c| {
        people::uncollect(tx, c, &id)
    })
    .await
}

pub async fn publishers(State(state): State<AppState>, ApiCaller(c): ApiCaller) -> ApiResult {
    query(&state, move |conn, env| people::publishers(conn, env, &c)).await
}

pub async fn grant(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(user): Path<String>,
    body: Cmd<Empty>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, _, env, c| people::grant(tx, env, c, &user),
    )
    .await
}

pub async fn revoke(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(user): Path<String>,
    body: Cmd<Empty>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, _, env, c| people::revoke(tx, env, c, &user),
    )
    .await
}

pub async fn plan(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(id): Path<String>,
    body: Cmd<crate::commands::market::data::Plan>,
) -> ApiResult {
    command(
        &state,
        &c,
        body.key,
        StatusCode::OK,
        move |tx, _, env, c| builds::plan(tx, env, c, &id, body.body),
    )
    .await
}

pub async fn preview(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(id): Path<String>,
    body: Cmd<crate::commands::market::data::PreviewInput>,
) -> ApiResult {
    query(&state, move |conn, env| {
        install::preview(conn, env, &c, &id, body.body)
    })
    .await
}
