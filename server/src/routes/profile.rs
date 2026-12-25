//! `/profile`: the account (from abuzhuma) and this service's settings.

use askama::Template;
use axum::{
    extract::{Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Redirect},
    Form,
};
use serde::Deserialize;

use super::{render, Shell};
use crate::auth::PageUser;
use crate::db::{tokens, users, workspaces};
use crate::error::AppResult;
use crate::i18n::{self, Lang, Locale};
use crate::AppState;

const PATH: &str = "/profile";

#[derive(Template)]
#[template(path = "profile.html")]
struct ProfileTpl {
    t: Locale,
    shell: Shell,
    accounts_url: String,
    timezones: Vec<&'static str>,
    saved: bool,
    error: Option<&'static str>,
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

/// The user's live tokens and the workspaces a new one may be limited to.
async fn token_lists(
    state: &AppState,
    t: &Locale,
    user_id: &str,
) -> anyhow::Result<(Vec<TokenRow>, Vec<(String, String)>)> {
    let id = user_id.to_string();
    let (list, spaces) = state
        .db
        .read(move |c| Ok((tokens::list(c, &id)?, workspaces::list_for_user(c, &id)?)))
        .await?;
    let spaces: Vec<(String, String)> = spaces
        .into_iter()
        .filter(|w| w.archived_at.is_none())
        .map(|w| (w.id, w.name))
        .collect();
    let rows = list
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
    Ok((rows, spaces))
}

impl ProfileTpl {
    fn lang_selected(&self, code: &str) -> bool {
        self.shell.user.lang.as_deref() == Some(code)
    }
}

fn timezones() -> Vec<&'static str> {
    chrono_tz::TZ_VARIANTS.iter().map(|tz| tz.name()).collect()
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
    let (tokens, spaces) = token_lists(&state, &t, &user.public_id).await?;
    let shell = Shell::watched(&state, user, "profile", PATH, t.code).await;
    let page = ProfileTpl {
        tokens,
        spaces,
        t,
        shell,
        accounts_url: state.config.accounts_url.clone(),
        timezones: timezones(),
        saved: q.saved.is_some(),
        error: None,
    };
    render(StatusCode::OK, page)
}

#[derive(Deserialize)]
pub struct ProfileForm {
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
        let (tokens, spaces) = token_lists(&state, &t, &user.public_id).await?;
        let page = ProfileTpl {
            tokens,
            spaces,
            error: Some(t.profile_err_timezone),
            t,
            shell: Shell::new(user, "profile", PATH),
            accounts_url: state.config.accounts_url.clone(),
            timezones: timezones(),
            saved: false,
        };
        return render(StatusCode::UNPROCESSABLE_ENTITY, page);
    };
    let lang = Lang::from_tag(&f.lang);
    let id = user.public_id.clone();
    state
        .db
        .write(move |c| users::save_settings(c, &id, tz.name(), lang.map(Lang::code)))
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
