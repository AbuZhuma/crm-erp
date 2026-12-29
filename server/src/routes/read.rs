//! `/read/{ws}/{record}/{field}`: a long text alone on a white page, to read (docs/089).
//! Outside `/w/` on purpose: the service worker keeps `/w/` pages as the workspace's
//! screen, and this page is not one.

use askama::Template;
use axum::{
    extract::{Path, State},
    http::StatusCode,
};

use super::{pages, render};
use crate::auth::PageUser;
use crate::commands::reading;
use crate::error::AppResult;
use crate::i18n::Locale;
use crate::routes::ui::home::caller;
use crate::AppState;

#[derive(Template)]
#[template(path = "read.html")]
struct ReadTpl {
    t: Locale,
    name: String,
    field: String,
    /// Made safe by the wiki's Markdown: raw HTML in the text shows as text.
    html: String,
}

pub async fn show(
    State(state): State<AppState>,
    t: Locale,
    PageUser(user): PageUser,
    Path((ws, record, field)): Path<(String, String, String)>,
) -> AppResult {
    let c = caller(user);
    let env = state.env();
    let lang = t.lang.code();
    let found = state
        .db
        .read(move |conn| Ok(reading::text(conn, &env, &c, &ws, &record, &field, lang)))
        .await?;
    let Ok(r) = found else {
        return pages::not_found(t).await;
    };
    let html = crate::wiki::markdown_html(&r.text);
    render(
        StatusCode::OK,
        ReadTpl {
            t,
            name: r.name,
            field: r.field,
            html,
        },
    )
}
