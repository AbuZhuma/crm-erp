//! `/invitations`: invitations to other people's workspaces, accepted or declined with
//! a plain form (no script). The same commands as `/api/v1/invitations`.

use askama::Template;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Redirect},
};
use serde::Deserialize;

use super::{render, Shell};
use crate::auth::PageUser;
use crate::commands::{self, members, read, Caller, Via};
use crate::db::{ts, users::User};
use crate::error::AppResult;
use crate::i18n::Locale;
use crate::AppState;

const PATH: &str = "/invitations";

struct Row {
    id: String,
    workspace: String,
    invited_by: Option<String>,
    invited_at: String,
    expires_at: String,
}

#[derive(Template)]
#[template(path = "invitations.html")]
struct InvitationsTpl {
    t: Locale,
    shell: Shell,
    invitations: Vec<Row>,
    notice: Option<&'static str>,
    failed: bool,
}

#[derive(Deserialize)]
pub struct Done {
    done: Option<String>,
}

fn caller(user: User) -> Caller {
    Caller {
        user,
        via: Via::Ui,
        read_only: false,
        workspaces: None,
    }
}

pub async fn show(
    State(state): State<AppState>,
    t: Locale,
    PageUser(user): PageUser,
    Query(q): Query<Done>,
) -> AppResult {
    let c = caller(user.clone());
    let list = state
        .db
        .read(move |conn| read::invitations(conn, &c).map_err(anyhow::Error::from))
        .await?;
    let invitations = list
        .into_iter()
        .map(|i| Row {
            id: i.id,
            workspace: i.workspace.name,
            invited_by: i.invited_by,
            invited_at: ts::format(i.invited_at),
            expires_at: ts::format(i.expires_at),
        })
        .collect();
    let (notice, failed) = match q.done.as_deref() {
        Some("accept") => (Some(t.inv_accepted), false),
        Some("decline") => (Some(t.inv_declined), false),
        Some(_) => (Some(t.inv_failed), true),
        None => (None, false),
    };
    let shell = Shell::watched(&state, user, "invitations", PATH, t.code).await;
    let page = InvitationsTpl {
        t,
        shell,
        invitations,
        notice,
        failed,
    };
    render(StatusCode::OK, page)
}

/// `accept` or `decline`, then back to the list with the outcome.
pub async fn answer(
    State(state): State<AppState>,
    PageUser(user): PageUser,
    Path((id, answer)): Path<(String, String)>,
) -> AppResult {
    let accept = match answer.as_str() {
        "accept" => true,
        "decline" => false,
        _ => return Ok(StatusCode::NOT_FOUND.into_response()),
    };
    let c = caller(user);
    let resp = commands::run(&state, &c, None, StatusCode::OK, move |tx, j, c| {
        members::answer(tx, j, c, &id, accept)
    })
    .await;
    let done = match resp {
        Ok(r) if r.status().is_success() => answer.as_str(),
        _ => "failed",
    };
    Ok(Redirect::to(&format!("{PATH}?done={done}")).into_response())
}
