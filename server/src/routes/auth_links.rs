//! Pages of one-time links (docs/051): joining a workspace by an invitation link, with a
//! new account or the one signed in, and setting a new password by a reset link.

use askama::Template;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Redirect},
    Form,
};
use serde::Deserialize;

use super::auth::{check_account, check_new_password, enter, AccountForm, MessageTpl};
use super::render;
use crate::auth::local::{self, Registered};
use crate::auth::{links, ClientIp, MaybeUser};
use crate::commands::{self, members::join as join_cmd, Caller, Via};
use crate::db::users::User;
use crate::db::{self, auth_links, users, workspaces};
use crate::error::AppResult;
use crate::i18n::Locale;
use crate::AppState;

#[derive(Template)]
#[template(path = "auth_join.html")]
struct JoinTpl {
    t: Locale,
    code: String,
    invited_to: String,
    from: Option<String>,
    /// Signed in already: joins with one button.
    me: Option<String>,
    form: AccountForm,
    error: Option<&'static str>,
}

#[derive(Template)]
#[template(path = "auth_reset.html")]
struct ResetTpl {
    t: Locale,
    code: String,
    account: String,
    error: Option<&'static str>,
}

/// Where a live invitation link leads: the workspace and who made the link.
struct Invite {
    workspace_id: String,
    workspace: String,
    from: Option<String>,
}

async fn invite_of(state: &AppState, code: &str) -> anyhow::Result<Option<Invite>> {
    let hash = links::code_hash(code);
    let now = db::now_ms();
    state
        .db
        .read(move |c| {
            let Some(link) = auth_links::live(c, &hash, auth_links::INVITE, now)? else {
                return Ok(None);
            };
            let Some(ws_id) = link.workspace_id else {
                return Ok(None);
            };
            let Some(ws) = workspaces::get(c, &ws_id)? else {
                return Ok(None);
            };
            let from = match &link.created_by {
                Some(id) => users::get(c, id)?.map(|u| u.name().to_string()),
                None => None,
            };
            Ok(Some(Invite {
                workspace_id: ws.id,
                workspace: ws.name,
                from,
            }))
        })
        .await
}

fn link_gone(t: Locale) -> AppResult {
    let page = MessageTpl {
        title: t.auth_link_gone_title,
        text: t.auth_link_gone_text,
        link: "/",
        link_text: t.back_home,
        t,
    };
    render(StatusCode::NOT_FOUND, page)
}

pub async fn join_page(
    State(state): State<AppState>,
    t: Locale,
    MaybeUser(user): MaybeUser,
    Path(code): Path<String>,
) -> AppResult {
    let Some(invite) = invite_of(&state, &code).await? else {
        return link_gone(t);
    };
    let page = JoinTpl {
        t,
        code,
        invited_to: invite.workspace,
        from: invite.from,
        me: user.map(|u| u.name().to_string()),
        form: AccountForm::default(),
        error: None,
    };
    render(StatusCode::OK, page)
}

/// Join by the link as `user`; `false` if the link was used or revoked meanwhile.
async fn join_as(state: &AppState, user: User, code: &str) -> anyhow::Result<bool> {
    let caller = Caller {
        user,
        via: Via::Ui,
        read_only: false,
        workspaces: None,
    };
    let hash = links::code_hash(code);
    let resp = commands::run(state, &caller, None, StatusCode::OK, move |tx, j, c| {
        join_cmd(tx, j, c, &hash)
    })
    .await;
    Ok(matches!(resp, Ok(r) if r.status().is_success()))
}

pub async fn join(
    State(state): State<AppState>,
    t: Locale,
    MaybeUser(user): MaybeUser,
    ClientIp(ip): ClientIp,
    Path(code): Path<String>,
    Form(f): Form<AccountForm>,
) -> AppResult {
    let Some(invite) = invite_of(&state, &code).await? else {
        return link_gone(t);
    };
    let there = format!("/w/{}", invite.workspace_id);
    if let Some(user) = user {
        if !join_as(&state, user, &code).await? {
            return link_gone(t);
        }
        return Ok(Redirect::to(&there).into_response());
    }
    let error = match check_account(&t, &f) {
        Err(e) => (StatusCode::UNPROCESSABLE_ENTITY, e),
        Ok(acc) => match local::register(&state, acc, ip).await? {
            Registered::Done(user) => {
                let joined = join_as(&state, user.clone(), &code).await?;
                return enter(&state, &user, if joined { &there } else { "/" }).await;
            }
            Registered::Taken => (StatusCode::CONFLICT, t.auth_err_taken),
            Registered::TooMany => (StatusCode::TOO_MANY_REQUESTS, t.auth_err_register_limit),
        },
    };
    let page = JoinTpl {
        t,
        code,
        invited_to: invite.workspace,
        from: invite.from,
        me: None,
        form: f.kept(),
        error: Some(error.1),
    };
    render(error.0, page)
}

pub async fn reset_page(
    State(state): State<AppState>,
    t: Locale,
    Path(code): Path<String>,
) -> AppResult {
    let Some(user) = local::reset_target(&state, &code).await? else {
        return link_gone(t);
    };
    let page = ResetTpl {
        t,
        code,
        account: user.username,
        error: None,
    };
    render(StatusCode::OK, page)
}

#[derive(Deserialize)]
pub struct ResetForm {
    #[serde(default)]
    password: String,
    #[serde(default)]
    password2: String,
}

pub async fn reset(
    State(state): State<AppState>,
    t: Locale,
    Path(code): Path<String>,
    Form(f): Form<ResetForm>,
) -> AppResult {
    if let Err(error) = check_new_password(&t, &f.password, &f.password2) {
        let Some(user) = local::reset_target(&state, &code).await? else {
            return link_gone(t);
        };
        let page = ResetTpl {
            t,
            code,
            account: user.username,
            error: Some(error),
        };
        return render(StatusCode::UNPROCESSABLE_ENTITY, page);
    }
    match local::reset_password(&state, &code, f.password).await? {
        Some(user) => enter(&state, &user, "/").await,
        None => link_gone(t),
    }
}
