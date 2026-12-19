//! HTTP handlers. They check input, call the database layer and render; no SQL here.

pub mod api;
pub mod auth;
pub mod invitations;
pub mod pages;
pub mod profile;
pub mod ui;
pub mod wiki;

use askama::Template;
use axum::{
    http::StatusCode,
    response::{Html, IntoResponse},
};

use crate::db::users::User;
use crate::error::AppResult;

pub fn render<T: Template>(status: StatusCode, page: T) -> AppResult {
    Ok((status, Html(page.render()?)).into_response())
}

/// Marks a page with whom it was made for: the service worker keeps pages for working
/// offline per person (`web/js/offline/sw.js`), so one person never gets another's.
pub fn personal(page: AppResult, user: &User) -> AppResult {
    let mut resp = page?;
    if let Ok(v) = axum::http::HeaderValue::from_str(&user.public_id) {
        resp.headers_mut().insert("x-crm-user", v);
    }
    Ok(resp)
}

/// What the application shell (top bar, side panel) needs on every signed-in page.
pub struct Shell {
    pub user: User,
    /// Side panel item to highlight: "home", "profile".
    pub active: &'static str,
    /// This page, for the language switcher to come back to.
    pub here: String,
    /// On workspace pages: its ID and name, for the switcher in the top bar.
    pub workspace: Option<(String, String)>,
}

impl Shell {
    pub fn new(user: User, active: &'static str, here: &str) -> Self {
        Shell {
            user,
            active,
            here: crate::auth::encode_next(here),
            workspace: None,
        }
    }
}
