//! `/profile`: the account, its password and sessions, this service's settings and API
//! tokens (docs/051).

use askama::Template;
use axum::{
    extract::{Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Redirect},
    Form,
};
use serde::Deserialize;

use super::{render, Shell};
use crate::auth::local::{self, Change};
use crate::auth::{password, session, ClientIp, PageUser};
use crate::db::users::User;
use crate::db::{sessions, tokens, users, workspaces};
use crate::error::AppResult;
use crate::i18n::{self, Lang, Locale};
use crate::AppState;

const PATH: &str = "/profile";

#[derive(Template)]
#[template(path = "profile.html")]
struct ProfileTpl {
    t: Locale,
    shell: Shell,
    tokens_hint: String,
    timezones: Vec<&'static str>,
    notice: Option<&'static str>,
    error: Option<&'static str>,
    sessions: i64,
    tokens: Vec<TokenRow>,
    spaces: Vec<(String, String)>,
}

/// An API token as the profile lists it; dates already in words.
struct TokenRow {
    id: String,
    name: String,
    space: Option<String>,
    read_only: bool,
    until: Option<String>,
    used: Option<String>,
}

fn iso(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|d| d.to_rfc3339())
        .unwrap_or_default()
}

/// What the page lists: live tokens, the workspaces a new one may be limited to, and the
/// number of open sessions.
struct Lists {
    tokens: Vec<TokenRow>,
    spaces: Vec<(String, String)>,
    sessions: i64,
}

async fn lists(state: &AppState, t: &Locale, user_id: &str) -> anyhow::Result<Lists> {
    let id = user_id.to_string();
    let (list, spaces, open) = state
        .db
        .read(move |c| {
            Ok((
                tokens::list(c, &id)?,
                workspaces::list_for_user(c, &id)?,
                sessions::count_for_user(c, &id)?,
            ))
        })
        .await?;
    let spaces: Vec<(String, String)> = spaces
        .into_iter()
        .filter(|w| w.archived_at.is_none())
        .map(|w| (w.id, w.name))
        .collect();
    let tokens = list
        .into_iter()
        .map(|tk| TokenRow {
            space: tk.workspaces.as_ref().map(|ids| {
                ids.iter()
                    .map(|i| {
                        spaces
                            .iter()
                            .find(|(id, _)| id == i)
                            .map_or(i.as_str(), |(_, n)| n.as_str())
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            }),
            until: tk.expires_at.map(|ms| t.date(&iso(ms))),
            used: tk.last_used_at.map(|ms| t.date(&iso(ms))),
            id: tk.id,
            name: tk.name,
            read_only: tk.read_only,
        })
        .collect();
    Ok(Lists {
        tokens,
        spaces,
        sessions: open,
    })
}

impl ProfileTpl {
    fn lang_selected(&self, code: &str) -> bool {
        self.shell.user.lang.as_deref() == Some(code)
    }

    fn display_name(&self) -> &str {
        self.shell.user.display_name.as_deref().unwrap_or_default()
    }
}

fn timezones() -> Vec<&'static str> {
    chrono_tz::TZ_VARIANTS.iter().map(|tz| tz.name()).collect()
}

/// The page with a notice or an error.
async fn page(
    state: &AppState,
    t: Locale,
    user: User,
    status: StatusCode,
    notice: Option<&'static str>,
    error: Option<&'static str>,
) -> AppResult {
    let l = lists(state, &t, &user.public_id).await?;
    let shell = Shell::watched(state, user, "profile", PATH, t.code).await;
    let page = ProfileTpl {
        tokens_hint: t.tokens_hint.replacen("{}", &state.config.public_url, 1),
        t,
        shell,
        timezones: timezones(),
        notice,
        error,
        sessions: l.sessions,
        tokens: l.tokens,
        spaces: l.spaces,
    };
    render(status, page)
}

#[derive(Deserialize)]
pub struct ProfileQuery {
    saved: Option<String>,
}

pub async fn show(
    State(state): State<AppState>,
    t: Locale,
    PageUser(user): PageUser,
    Query(q): Query<ProfileQuery>,
) -> AppResult {
    let notice = match q.saved.as_deref() {
        Some("password") => Some(t.profile_password_saved),
        Some("sessions") => Some(t.profile_sessions_closed),
        Some(_) => Some(t.profile_saved),
        None => None,
    };
    page(&state, t, user, StatusCode::OK, notice, None).await
}

#[derive(Deserialize)]
pub struct ProfileForm {
    #[serde(default)]
    name: String,
    #[serde(default)]
    timezone: String,
    #[serde(default)]
    lang: String,
}

pub async fn save(
    State(state): State<AppState>,
    t: Locale,
    PageUser(user): PageUser,
    Form(f): Form<ProfileForm>,
) -> AppResult {
    let Ok(tz) = f.timezone.parse::<chrono_tz::Tz>() else {
        let error = Some(t.profile_err_timezone);
        return page(
            &state,
            t,
            user,
            StatusCode::UNPROCESSABLE_ENTITY,
            None,
            error,
        )
        .await;
    };
    let Ok(name) = password::clean_name(&f.name) else {
        let error = Some(t.auth_err_name);
        return page(
            &state,
            t,
            user,
            StatusCode::UNPROCESSABLE_ENTITY,
            None,
            error,
        )
        .await;
    };
    let lang = Lang::from_tag(&f.lang);
    let id = user.public_id.clone();
    state
        .db
        .write(move |c| {
            users::save_settings(c, &id, name.as_deref(), tz.name(), lang.map(Lang::code))
        })
        .await?;
    let mut resp = Redirect::to("/profile?saved=1").into_response();
    let secure = !state.config.dev;
    let cookie = match lang {
        Some(lang) => i18n::set_cookie(lang, secure),
        // "As in the browser": drop the cookie so Accept-Language decides.
        None => header::HeaderValue::from_static("lang=; Path=/; SameSite=Lax; Max-Age=0"),
    };
    resp.headers_mut().insert(header::SET_COOKIE, cookie);
    Ok(resp)
}

#[derive(Deserialize)]
pub struct PasswordForm {
    #[serde(default)]
    current: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    password2: String,
}

/// The hash of the session in use, which a password change keeps open.
fn this_session(headers: &HeaderMap) -> String {
    session::session_token(headers)
        .map(session::token_hash)
        .unwrap_or_default()
}

pub async fn password(
    State(state): State<AppState>,
    t: Locale,
    PageUser(user): PageUser,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Form(f): Form<PasswordForm>,
) -> AppResult {
    if let Err(error) = super::auth::check_new_password(&t, &f.password, &f.password2) {
        return page(
            &state,
            t,
            user,
            StatusCode::UNPROCESSABLE_ENTITY,
            None,
            Some(error),
        )
        .await;
    }
    let keep = this_session(&headers);
    let outcome = local::change_password(&state, &user, f.current, f.password, ip, keep).await?;
    let (status, error) = match outcome {
        Change::Done => return Ok(Redirect::to("/profile?saved=password").into_response()),
        Change::Wrong => (StatusCode::UNPROCESSABLE_ENTITY, t.profile_err_current),
        Change::TooMany => (StatusCode::TOO_MANY_REQUESTS, t.auth_err_too_many),
    };
    page(&state, t, user, status, None, Some(error)).await
}

/// «Sign out on other devices»: every session but this one is closed.
pub async fn sessions(
    State(state): State<AppState>,
    PageUser(user): PageUser,
    headers: HeaderMap,
) -> AppResult {
    let keep = this_session(&headers);
    let id = user.public_id;
    state
        .db
        .write(move |c| sessions::delete_for_user(c, &id, Some(&keep)))
        .await?;
    Ok(Redirect::to("/profile?saved=sessions").into_response())
}
