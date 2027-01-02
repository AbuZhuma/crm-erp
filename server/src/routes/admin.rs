//! `/admin/users`: the accounts of the server, for its administrators (docs/051). Others
//! get «not found», as if the page did not exist.

use askama::Template;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Redirect},
    Form,
};
use serde::Deserialize;

use super::{pages, render, Shell};
use crate::auth::admin::{self, Action, Outcome};
use crate::auth::{links, password, PageUser};
use crate::db::auth_links::admin_log;
use crate::db::users::{self, User};
use crate::db::{self, ts};
use crate::error::AppResult;
use crate::i18n::Locale;
use crate::AppState;

const PATH: &str = "/admin/users";
const LOG_SHOWN: i64 = 50;

#[derive(Template)]
#[template(path = "admin_users.html")]
struct AdminTpl {
    t: Locale,
    shell: Shell,
    accounts: Vec<Row>,
    log: Vec<LogRow>,
    notice: Option<&'static str>,
    error: Option<&'static str>,
    /// A link just made, shown once: (whose login, address).
    link: Option<(String, String)>,
}

struct Row {
    id: String,
    login: String,
    name: Option<String>,
    admin: bool,
    blocked: bool,
    has_password: bool,
    created: String,
    last_login: Option<String>,
    me: bool,
}

struct LogRow {
    at: String,
    by: String,
    what: &'static str,
    whom: String,
}

fn action_words(t: &Locale, action: &str) -> &'static str {
    match action {
        "block" => t.admin_did_block,
        "unblock" => t.admin_did_unblock,
        "admin" => t.admin_did_admin,
        "unadmin" => t.admin_did_unadmin,
        "reset_link" => t.admin_did_reset,
        "create" => t.admin_did_create,
        _ => t.admin_did_other,
    }
}

async fn page(
    state: &AppState,
    t: Locale,
    user: User,
    status: StatusCode,
    notice: Option<&'static str>,
    error: Option<&'static str>,
    link: Option<(String, String)>,
) -> AppResult {
    let (list, entries) = state
        .db
        .read(|c| Ok((users::list_all(c)?, admin_log::latest(c, LOG_SHOWN)?)))
        .await?;
    let accounts = list
        .into_iter()
        .map(|l| Row {
            me: l.user.public_id == user.public_id,
            created: t.date(&l.user.account_created_at),
            last_login: (l.last_login_at > 0).then(|| t.date(&ts::format(l.last_login_at))),
            id: l.user.public_id,
            login: l.user.username,
            name: l.user.display_name,
            admin: l.user.is_admin,
            blocked: l.blocked_at.is_some(),
            has_password: l.has_password,
        })
        .collect();
    let log = entries
        .into_iter()
        .map(|e| LogRow {
            at: t.date(&ts::format(e.at)),
            by: e
                .admin_login
                .unwrap_or_else(|| t.admin_by_server.to_string()),
            what: action_words(&t, &e.action),
            whom: e.target_login,
        })
        .collect();
    let shell = Shell::watched(state, user, "admin", PATH, t.code).await;
    let page = AdminTpl {
        t,
        shell,
        accounts,
        log,
        notice,
        error,
        link,
    };
    render(status, page)
}

#[derive(Deserialize)]
pub struct Done {
    done: Option<String>,
}

pub async fn show(
    State(state): State<AppState>,
    t: Locale,
    PageUser(user): PageUser,
    Query(q): Query<Done>,
) -> AppResult {
    if !user.is_admin {
        return pages::not_found(t).await;
    }
    let notice = q.done.is_some().then_some(t.admin_done);
    page(&state, t, user, StatusCode::OK, notice, None, None).await
}

#[derive(Deserialize)]
pub struct NewAccountForm {
    #[serde(default)]
    login: String,
    #[serde(default)]
    name: String,
}

/// A new account without a password, and the link to set one, shown once.
pub async fn create(
    State(state): State<AppState>,
    t: Locale,
    PageUser(user): PageUser,
    Form(f): Form<NewAccountForm>,
) -> AppResult {
    if !user.is_admin {
        return pages::not_found(t).await;
    }
    let login = f.login.trim().to_string();
    let bad = StatusCode::UNPROCESSABLE_ENTITY;
    if !password::login_ok(&login) {
        let error = Some(t.auth_err_login);
        return page(&state, t, user, bad, None, error, None).await;
    }
    let Ok(name) = password::clean_name(&f.name) else {
        let error = Some(t.auth_err_name);
        return page(&state, t, user, bad, None, error, None).await;
    };
    let (by, tz, now) = (
        user.public_id.clone(),
        state.config.default_timezone.name().to_string(),
        db::now_ms(),
    );
    let l = login.clone();
    let made = state
        .db
        .write(move |c| admin::create(c, &by, &l, name.as_deref(), &tz, now))
        .await?;
    match made {
        (Outcome::Done, Some(code)) => {
            let link = Some((login, links::reset_url(&state.config.public_url, &code)));
            page(&state, t, user, StatusCode::OK, None, None, link).await
        }
        _ => {
            let error = Some(t.auth_err_taken);
            page(&state, t, user, StatusCode::CONFLICT, None, error, None).await
        }
    }
}

/// `reset` shows a link to set the password; the rest change the account and come back.
pub async fn act(
    State(state): State<AppState>,
    t: Locale,
    PageUser(user): PageUser,
    Path((id, action)): Path<(String, String)>,
) -> AppResult {
    if !user.is_admin {
        return pages::not_found(t).await;
    }
    let (by, now) = (user.public_id.clone(), db::now_ms());
    if action == "reset" {
        let target = id.clone();
        let made = state
            .db
            .write(move |c| {
                let code = admin::reset_link(c, Some(&by), &target, now)?;
                Ok(code.zip(users::get(c, &target)?))
            })
            .await?;
        return match made {
            Some((code, whose)) => {
                let link = Some((
                    whose.username,
                    links::reset_url(&state.config.public_url, &code),
                ));
                page(&state, t, user, StatusCode::OK, None, None, link).await
            }
            None => pages::not_found(t).await,
        };
    }
    let Some(action) = Action::parse(&action) else {
        return pages::not_found(t).await;
    };
    let outcome = state
        .db
        .write(move |c| admin::act(c, &by, &id, action, now))
        .await?;
    match outcome {
        Outcome::Done => Ok(Redirect::to(&format!("{PATH}?done=1")).into_response()),
        Outcome::Yourself => {
            let error = Some(t.admin_err_yourself);
            page(&state, t, user, StatusCode::CONFLICT, None, error, None).await
        }
        _ => pages::not_found(t).await,
    }
}
