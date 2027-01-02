//! HTTP handlers. They check input, call the database layer and render; no SQL here.

pub mod admin;
pub mod api;
pub mod auth;
pub mod auth_links;
pub mod invitations;
pub mod market;
pub mod pages;
pub mod profile;
pub mod read;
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
    /// The running stopwatch the top bar shows (docs/027).
    pub stopwatch: Option<Chip>,
}

/// A running stopwatch in the top bar: this workspace's, or else the first of another.
pub struct Chip {
    pub ws: String,
    pub label: String,
    /// "00:42:15" as the page was made; the script ticks from there.
    pub elapsed: String,
    pub started_ms: i64,
    pub now_ms: i64,
    pub paused: bool,
    /// Of the workspace on screen: it can be stopped here.
    pub here: bool,
}

impl Shell {
    pub fn new(user: User, active: &'static str, here: &str) -> Self {
        Shell {
            user,
            active,
            here: crate::auth::encode_next(here),
            workspace: None,
            stopwatch: None,
        }
    }

    /// A page outside a workspace, with the person's running stopwatch: it stays in sight
    /// everywhere (docs/027). If it cannot be read, the page goes without it.
    pub async fn watched(
        state: &crate::AppState,
        user: User,
        active: &'static str,
        here: &str,
        lang: &str,
    ) -> Self {
        let caller = crate::routes::ui::home::caller(user.clone());
        let env = state.env();
        let list = state
            .db
            .read(move |conn| {
                crate::commands::stopwatch::of_user(conn, &env, &caller)
                    .map_err(anyhow::Error::from)
            })
            .await
            .unwrap_or_else(|e| {
                tracing::warn!("stopwatch for the top bar: {e:#}");
                Vec::new()
            });
        Shell::new(user, active, here).with_stopwatch(list, lang)
    }

    /// Show a running stopwatch: the one of the workspace on screen first.
    pub fn with_stopwatch(
        mut self,
        list: Vec<crate::commands::stopwatch::View>,
        lang: &str,
    ) -> Self {
        let here = self.workspace.as_ref().map(|(id, _)| id.clone());
        let first = list
            .iter()
            .position(|v| Some(&v.sw.workspace_id) == here.as_ref())
            .or(if list.is_empty() { None } else { Some(0) });
        self.stopwatch = first.map(|i| {
            let v = &list[i];
            let now = crate::db::now_ms();
            let secs = v.sw.ran_ms(now) / 1000;
            Chip {
                ws: v.sw.workspace_id.clone(),
                label: v.label.get(lang).to_string(),
                elapsed: format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60),
                // The face ticks from a start moved by the pauses; a paused one stands still.
                started_ms: v.sw.started_at + v.sw.paused_ms,
                paused: v.sw.paused_at.is_some(),
                now_ms: now,
                here: Some(&v.sw.workspace_id) == here.as_ref(),
            }
        });
        self
    }
}

/// The files of a deleted workspace leave the disk once its rows are gone (docs/060).
pub fn remove_workspace_files(dir: &std::path::Path) {
    if let Err(e) = std::fs::remove_dir_all(dir) {
        if e.kind() != std::io::ErrorKind::NotFound {
            tracing::warn!("files of a deleted workspace {}: {e}", dir.display());
        }
    }
}
