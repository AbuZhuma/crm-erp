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
