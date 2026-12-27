//! `/market`, `/market/b/{id}`, `/market/mine`, `/market/admin` and `/collection`
//! (docs/072): one page whose script draws the marketplace from the API.

use askama::Template;
use axum::{
    extract::{OriginalUri, Path, State},
    http::StatusCode,
};

use super::{render, Shell};
use crate::auth::PageUser;
use crate::error::AppResult;
use crate::i18n::Locale;
use crate::AppState;

#[derive(Template)]
#[template(path = "market.html")]
struct MarketTpl {
    t: Locale,
    shell: Shell,
    /// What the script draws: list, build, mine, admin or collection.
    view: &'static str,
    id: String,
    heading: &'static str,
}

async fn page(
    state: AppState,
    t: Locale,
    user: crate::db::users::User,
    here: &str,
    view: &'static str,
    id: String,
) -> AppResult {
    let active = if view == "collection" {
        "collection"
    } else {
        "market"
    };
    let shell = Shell::watched(&state, user, active, here, t.code).await;
    let heading = if view == "collection" {
        t.collection_title
    } else {
        t.market_title
    };
    render(
        StatusCode::OK,
        MarketTpl {
            t,
            shell,
            view,
            id,
            heading,
        },
    )
}

pub async fn list(
    State(state): State<AppState>,
    t: Locale,
    PageUser(user): PageUser,
    OriginalUri(uri): OriginalUri,
) -> AppResult {
    page(state, t, user, uri.path(), "list", String::new()).await
}

pub async fn build(
    State(state): State<AppState>,
    t: Locale,
    PageUser(user): PageUser,
    Path(id): Path<String>,
    OriginalUri(uri): OriginalUri,
) -> AppResult {
    page(state, t, user, uri.path(), "build", id).await
}

pub async fn mine(
    State(state): State<AppState>,
    t: Locale,
    PageUser(user): PageUser,
    OriginalUri(uri): OriginalUri,
) -> AppResult {
    page(state, t, user, uri.path(), "mine", String::new()).await
}

pub async fn admin(
    State(state): State<AppState>,
    t: Locale,
    PageUser(user): PageUser,
    OriginalUri(uri): OriginalUri,
) -> AppResult {
    page(state, t, user, uri.path(), "admin", String::new()).await
}

pub async fn collection(
    State(state): State<AppState>,
    t: Locale,
    PageUser(user): PageUser,
    OriginalUri(uri): OriginalUri,
) -> AppResult {
    page(state, t, user, uri.path(), "collection", String::new()).await
}
