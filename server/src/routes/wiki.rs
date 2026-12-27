//! `/wiki` and `/wiki/{id}`: pages of the core's details (docs/015, docs/066).

use askama::Template;
use axum::{
    extract::{OriginalUri, Path, State},
    http::StatusCode,
};

use super::{pages, render, Shell};
use crate::auth::PageUser;
use crate::error::AppResult;
use crate::i18n::Locale;
use crate::wiki::{self, IndexGroup, Page};
use crate::AppState;

#[derive(Template)]
#[template(path = "wiki.html")]
struct IndexTpl {
    t: Locale,
    shell: Shell,
    groups: Vec<IndexGroup>,
}

#[derive(Template)]
#[template(path = "wiki_page.html")]
struct PageTpl {
    t: Locale,
    shell: Shell,
    page: Page,
}

pub async fn index(
    State(state): State<AppState>,
    t: Locale,
    PageUser(user): PageUser,
    OriginalUri(uri): OriginalUri,
) -> AppResult {
    let groups = wiki::index(&state.registry, &t);
    let shell = Shell::watched(&state, user, "wiki", uri.path(), t.code).await;
    render(StatusCode::OK, IndexTpl { t, shell, groups })
}

pub async fn page(
    State(state): State<AppState>,
    t: Locale,
    PageUser(user): PageUser,
    Path(id): Path<String>,
    OriginalUri(uri): OriginalUri,
) -> AppResult {
    let Some(page) = wiki::page(&state.registry, &id, &t) else {
        return pages::not_found(t).await;
    };
    let shell = Shell::watched(&state, user, "wiki", uri.path(), t.code).await;
    render(StatusCode::OK, PageTpl { t, shell, page })
}
