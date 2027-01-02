//! Signing in and out and registering (docs/051). Plain forms, no scripts; the rules are
//! in `auth::local`. Pages of one-time links are in `auth_links.rs`.

use askama::Template;
use axum::{
    extract::{Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    Form,
};
use serde::Deserialize;

use super::render;
use crate::auth::local::{self, NewAccount, Registered, SignIn};
use crate::auth::{password, session, ClientIp, MaybeUser};
use crate::db::users::User;
use crate::db::{sessions, users};
use crate::error::AppResult;
use crate::i18n::{self, Lang, Locale};
use crate::AppState;

/// A short page outside the application shell: a link that does not work, a missing page.
#[derive(Template)]
#[template(path = "message.html")]
pub struct MessageTpl {
    pub t: Locale,
    pub title: &'static str,
    pub text: &'static str,
    pub link: &'static str,
    pub link_text: &'static str,
}

#[derive(Template)]
#[template(path = "auth_login.html")]
struct LoginTpl {
    t: Locale,
    next: String,
    login: String,
    error: Option<&'static str>,
    signed_out: bool,
}

#[derive(Template)]
#[template(path = "auth_register.html")]
struct RegisterTpl {
    t: Locale,
    next: String,
    form: AccountForm,
    error: Option<&'static str>,
    first: bool,
}

/// Fields of a new account, as registering and joining by a link send them.
#[derive(Default, Deserialize)]
pub struct AccountForm {
    #[serde(default)]
    pub login: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub password2: String,
    #[serde(default)]
    pub next: String,
}

impl AccountForm {
    /// Only the login and the name go back into a form shown again.
    pub fn kept(self) -> Self {
        AccountForm {
            login: self.login,
            name: self.name,
            ..AccountForm::default()
        }
    }
}

pub fn check_account(t: &Locale, f: &AccountForm) -> Result<NewAccount, &'static str> {
    let login = f.login.trim();
    if !password::login_ok(login) {
        return Err(t.auth_err_login);
    }
    let Ok(display_name) = password::clean_name(&f.name) else {
        return Err(t.auth_err_name);
    };
    check_new_password(t, &f.password, &f.password2)?;
    Ok(NewAccount {
        login: login.to_string(),
        display_name,
        password: f.password.clone(),
    })
}

pub fn check_new_password(t: &Locale, password: &str, again: &str) -> Result<(), &'static str> {
    if !password::password_ok(password) {
        return Err(t.auth_err_password);
    }
    if password != again {
        return Err(t.auth_err_repeat);
    }
    Ok(())
}

/// A new session and its cookie, the language of the profile, and on to `next`.
pub async fn enter(state: &AppState, user: &User, next: &str) -> AppResult {
    let token = local::open_session(state, &user.public_id).await?;
    let secure = !state.config.dev;
    let mut resp = Redirect::to(next).into_response();
    let h = resp.headers_mut();
    h.append(
        header::SET_COOKIE,
        session::set_session_cookie(&token, secure),
    );
    // The language chosen in the profile follows the user to a new browser.
    if let Some(lang) = user.lang.as_deref().and_then(Lang::from_tag) {
        h.append(header::SET_COOKIE, i18n::set_cookie(lang, secure));
    }
    Ok(resp)
}

#[derive(Deserialize)]
pub struct LoginQuery {
    next: Option<String>,
    /// Just signed out: the service worker wipes this device on the way here.
    out: Option<String>,
}

pub async fn login_page(
    t: Locale,
    MaybeUser(user): MaybeUser,
    Query(q): Query<LoginQuery>,
) -> AppResult {
    let next = i18n::safe_next(q.next.as_deref()).to_string();
    if user.is_some() {
        return Ok(Redirect::to(&next).into_response());
    }
    let page = LoginTpl {
        t,
        next,
        login: String::new(),
        error: None,
        signed_out: q.out.is_some(),
    };
    render(StatusCode::OK, page)
}

#[derive(Deserialize)]
pub struct LoginForm {
    #[serde(default)]
    login: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    next: String,
}

pub async fn login(
    State(state): State<AppState>,
    t: Locale,
    ClientIp(ip): ClientIp,
    Form(f): Form<LoginForm>,
) -> AppResult {
    let next = i18n::safe_next(Some(&f.next)).to_string();
    let login = f.login.trim().to_string();
    let outcome = local::sign_in(&state, login.clone(), f.password, ip).await?;
    let (status, error) = match outcome {
        SignIn::Done(user) => return enter(&state, &user, &next).await,
        SignIn::Wrong => (StatusCode::UNAUTHORIZED, t.auth_err_wrong),
        SignIn::TooMany => (StatusCode::TOO_MANY_REQUESTS, t.auth_err_too_many),
        SignIn::Blocked => (StatusCode::FORBIDDEN, t.auth_err_blocked),
    };
    let page = LoginTpl {
        t,
        next,
        login,
        error: Some(error),
        signed_out: false,
    };
    render(status, page)
}

#[derive(Deserialize)]
pub struct NextQuery {
    next: Option<String>,
}

async fn no_accounts_yet(state: &AppState) -> anyhow::Result<bool> {
    Ok(state.db.read(users::count).await? == 0)
}

pub async fn register_page(
    State(state): State<AppState>,
    t: Locale,
    MaybeUser(user): MaybeUser,
    Query(q): Query<NextQuery>,
) -> AppResult {
    let next = i18n::safe_next(q.next.as_deref()).to_string();
    if user.is_some() {
        return Ok(Redirect::to(&next).into_response());
    }
    let page = RegisterTpl {
        t,
        next,
        form: AccountForm::default(),
        error: None,
        first: no_accounts_yet(&state).await?,
    };
    render(StatusCode::OK, page)
}

pub async fn register(
    State(state): State<AppState>,
    t: Locale,
    ClientIp(ip): ClientIp,
    Form(f): Form<AccountForm>,
) -> AppResult {
    let next = i18n::safe_next(Some(&f.next)).to_string();
    let error = match check_account(&t, &f) {
        Err(e) => (StatusCode::UNPROCESSABLE_ENTITY, e),
        Ok(acc) => match local::register(&state, acc, ip).await? {
            Registered::Done(user) => return enter(&state, &user, &next).await,
            Registered::Taken => (StatusCode::CONFLICT, t.auth_err_taken),
            Registered::TooMany => (StatusCode::TOO_MANY_REQUESTS, t.auth_err_register_limit),
        },
    };
    let page = RegisterTpl {
        first: no_accounts_yet(&state).await?,
        t,
        next,
        form: f.kept(),
        error: Some(error.1),
    };
    render(error.0, page)
}

pub async fn logout(State(state): State<AppState>, headers: HeaderMap) -> AppResult {
    if let Some(token) = session::session_token(&headers) {
        let hash = session::token_hash(token);
        state.db.write(move |c| sessions::delete(c, &hash)).await?;
    }
    let mut resp: Response = Redirect::to("/auth/login?out=1").into_response();
    resp.headers_mut()
        .insert(header::SET_COOKIE, session::clear_session_cookie());
    Ok(resp)
}
