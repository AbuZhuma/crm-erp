//! `/wiki` and `/wiki/{id}`: pages of packages and details (docs/015).

use askama::Template;
use axum::{
    extract::{OriginalUri, Path, State},
    http::StatusCode,
};

use super::{pages, render, Shell};
use crate::auth::PageUser;
use crate::error::AppResult;
use crate::i18n::Locale;
use crate::wiki::{self, IndexPackage, Page};
use crate::AppState;

#[derive(Template)]
#[template(path = "wiki.html")]
struct IndexTpl {
    t: Locale,
    shell: Shell,
    packages: Vec<IndexPackage>,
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
    let packages = wiki::index(&state.registry, &t);
    let shell = Shell::watched(&state, user, "wiki", uri.path(), t.code).await;
    render(StatusCode::OK, IndexTpl { t, shell, packages })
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
