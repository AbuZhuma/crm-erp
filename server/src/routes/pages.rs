//! Home page, language switch, 404 and the health check.

use askama::Template;
use axum::{
    extract::{OriginalUri, Path, Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Redirect, Response},
};
use serde::Deserialize;

use super::auth::MessageTpl;
use super::{render, Shell};
use crate::auth::{MaybeUser, PageUser};
use crate::db::users;
use crate::error::AppResult;
use crate::i18n::{self, Lang, Locale};
use crate::AppState;

#[derive(Template)]
#[template(path = "home.html")]
struct HomeTpl {
    t: Locale,
    shell: Shell,
}

pub async fn home(t: Locale, PageUser(user): PageUser, OriginalUri(uri): OriginalUri) -> AppResult {
    render(
        StatusCode::OK,
        HomeTpl {
            t,
            shell: Shell::new(user, "home", uri.path()),
        },
    )
}

#[derive(Template)]
#[template(path = "api_docs.html")]
struct ApiDocsTpl {
    t: Locale,
    shell: Shell,
}

/// The personal API reference as a page; the data comes from `/api/v1/discovery`.
pub async fn api_docs(
    t: Locale,
    PageUser(user): PageUser,
    OriginalUri(uri): OriginalUri,
) -> AppResult {
    render(
        StatusCode::OK,
        ApiDocsTpl {
            t,
            shell: Shell::new(user, "api", uri.path()),
        },
    )
}

#[derive(Deserialize)]
pub struct NextQuery {
    next: Option<String>,
}

/// `/lang/{code}?next=`: remember the language (cookie, and the profile when signed in)
/// and go back to the page. Works without JavaScript.
pub async fn switch_lang(
    State(state): State<AppState>,
    MaybeUser(user): MaybeUser,
    Path(code): Path<String>,
    Query(q): Query<NextQuery>,
) -> AppResult {
    let next = i18n::safe_next(q.next.as_deref()).to_string();
    let Some(lang) = Lang::from_tag(&code) else {
        return Ok(Redirect::to(&next).into_response());
    };
    if let Some(user) = user {
        let tz = user.timezone.clone();
        let id = user.public_id.clone();
        state
            .db
            .write(move |c| users::save_settings(c, &id, &tz, Some(lang.code())))
            .await?;
    }
    let mut resp = Redirect::to(&next).into_response();
    resp.headers_mut().insert(
        header::SET_COOKIE,
        i18n::set_cookie(lang, !state.config.dev),
    );
    Ok(resp)
}

pub async fn not_found(t: Locale) -> AppResult {
    let page = MessageTpl {
        title: t.not_found_title,
        text: t.not_found_text,
        link: "/",
        link_text: t.back_home,
        t,
    };
    render(StatusCode::NOT_FOUND, page)
}

/// For the container health check: the process answers and the database reads.
pub async fn health(State(state): State<AppState>) -> Response {
    let ok = state
        .db
        .read(|c| Ok(c.query_row("SELECT 1", [], |r| r.get::<_, i64>(0))?))
        .await
        .is_ok();
    if ok {
        (StatusCode::OK, "ok").into_response()
    } else {
        (StatusCode::SERVICE_UNAVAILABLE, "database").into_response()
    }
}
