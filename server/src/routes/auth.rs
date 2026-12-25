//! Signing in through abuzhuma and signing out.
//!
//! `/auth/login?next=` → abuzhuma `/oauth/authorize` → `/auth/callback?code&state` →
//! code exchanged server-to-server → session cookie → `next`.

use askama::Template;
use axum::{
    extract::{Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
};
use serde::Deserialize;
use subtle_eq::constant_time_eq;

use super::render;
use crate::auth::{accounts, session};
use crate::db::{sessions, users};
use crate::error::AppResult;
use crate::i18n::{self, Lang, Locale};
use crate::AppState;

/// A short page outside the application shell: signed out, sign-in failed.
#[derive(Template)]
#[template(path = "message.html")]
pub struct MessageTpl {
    pub t: Locale,
    pub title: &'static str,
    pub text: &'static str,
    pub link: &'static str,
    pub link_text: &'static str,
}

#[derive(Deserialize)]
pub struct LoginQuery {
    next: Option<String>,
}

pub async fn login(State(state): State<AppState>, Query(q): Query<LoginQuery>) -> Response {
    let next = i18n::safe_next(q.next.as_deref());
    let (sign_in_state, _) = session::new_token();
    let target = accounts::authorize_url(&state.config, &sign_in_state);
    let mut resp = Redirect::to(&target).into_response();
    resp.headers_mut().insert(
        header::SET_COOKIE,
        session::set_signin_cookie(&sign_in_state, next, !state.config.dev),
    );
    resp
}

#[derive(Deserialize)]
pub struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
}

pub async fn callback(
    State(state): State<AppState>,
    t: Locale,
    headers: HeaderMap,
    Query(q): Query<CallbackQuery>,
) -> AppResult {
    let expected = session::signin_state(&headers);
    let (Some(code), Some(got), Some((want, next))) = (q.code, q.state, expected) else {
        return failed(t);
    };
    if !constant_time_eq(got.as_bytes(), want.as_bytes()) {
        tracing::warn!("sign-in callback with a foreign state");
        return failed(t);
    }
    let who = match accounts::exchange_code(&state.http, &state.config, &code).await {
        Ok(who) => who,
        Err(e) => {
            tracing::warn!("sign-in failed: {e:#}");
            return failed(t);
        }
    };
    let (token, token_hash) = session::new_token();
    let default_tz = state.config.default_timezone.name().to_string();
    let user = state
        .db
        .write(move |c| {
            users::sign_in(c, &who, &default_tz)?;
            sessions::create(c, &token_hash, &who.public_id, session::SESSION_DAYS)?;
            users::get(c, &who.public_id)
        })
        .await?;
    let secure = !state.config.dev;
    let mut resp = Redirect::to(i18n::safe_next(Some(&next))).into_response();
    let h = resp.headers_mut();
    h.append(
        header::SET_COOKIE,
        session::set_session_cookie(&token, secure),
    );
    h.append(header::SET_COOKIE, session::clear_signin_cookie());
    // The language chosen in the profile follows the user to a new browser.
    if let Some(lang) = user.and_then(|u| u.lang).and_then(|l| Lang::from_tag(&l)) {
        h.append(header::SET_COOKIE, i18n::set_cookie(lang, secure));
    }
    Ok(resp)
}

fn failed(t: Locale) -> AppResult {
    let page = MessageTpl {
        title: t.signin_error_title,
        text: t.signin_error_text,
        link: "/auth/login",
        link_text: t.sign_in_again,
        t,
    };
    let mut resp = render(StatusCode::BAD_REQUEST, page)?;
    resp.headers_mut()
        .append(header::SET_COOKIE, session::clear_signin_cookie());
    Ok(resp)
}

pub async fn logout(State(state): State<AppState>, headers: HeaderMap) -> AppResult {
    if let Some(token) = session::session_token(&headers) {
        let hash = session::token_hash(token);
        state.db.write(move |c| sessions::delete(c, &hash)).await?;
    }
    // 307 keeps the POST: the account service signs the visitor out of abuzhuma too, so
    // the next sign-in asks for the password again (docs/028).
    let mut resp = Redirect::temporary(&accounts::logout_url(&state.config)).into_response();
    resp.headers_mut()
        .insert(header::SET_COOKIE, session::clear_session_cookie());
    Ok(resp)
}

/// Shown after signing out, when the account service sends the browser back. The
/// service worker wipes this device on the way here.
pub async fn signed_out(t: Locale) -> AppResult {
    let page = MessageTpl {
        title: t.signed_out_title,
        text: t.signed_out_text,
        link: "/auth/login",
        link_text: t.sign_in_again,
        t,
    };
    render(StatusCode::OK, page)
}

/// Comparison that takes the same time wherever the inputs differ.
mod subtle_eq {
    pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
        a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
    }
}
