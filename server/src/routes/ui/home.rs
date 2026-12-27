//! `/`: the user's workspaces, a form to create one and to restore an archived one.
//! Plain forms, no script: the same commands as the API.

use askama::Template;
use axum::{
    extract::{Multipart, Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Redirect},
    Form,
};
use serde::Deserialize;

use super::outcome;
use crate::auth::PageUser;
use crate::commands::{self, market, read, stopwatch, transfer, workspaces, Caller, Via};
use crate::db::{ts, users::User};
use crate::error::ApiError;
use crate::error::AppResult;
use crate::i18n::Locale;
use crate::routes::{personal, render, Shell};
use crate::AppState;

pub struct Row {
    pub id: String,
    pub name: String,
    pub mine: bool,
    pub archived: bool,
    pub created_at: String,
}

#[derive(Template)]
#[template(path = "home.html")]
struct HomeTpl {
    t: Locale,
    shell: Shell,
    active: Vec<Row>,
    archived: Vec<Row>,
    limit_text: String,
    error: Option<String>,
    name: String,
    /// The build chosen before a refusal; empty for none.
    build: String,
    spaces: Vec<SpaceItem>,
    /// A workspace file that was not loaded: why, and its problems.
    load_error: Option<String>,
    load_problems: Vec<String>,
}

/// Why a workspace file was not loaded, as the page shows it.
#[derive(Default)]
struct Refusal {
    error: Option<String>,
    problems: Vec<String>,
}

/// A space build of the caller's collection as the form offers it (docs/074).
struct SpaceItem {
    id: String,
    title: String,
    description: String,
    sections: String,
}

#[derive(Deserialize)]
pub struct HomeQuery {
    error: Option<String>,
}

#[derive(Deserialize, Default)]
pub struct NewWorkspace {
    name: String,
    /// A space build of the marketplace; empty for none.
    #[serde(default)]
    build: String,
}

/// A text of a build in `lang`, or the other language's when it is empty.
fn words(w: &crate::fields::I18n, lang: &str) -> String {
    let s = w.get(lang);
    if s.trim().is_empty() {
        w.get(if lang == "en" { "ru" } else { "en" })
    } else {
        s
    }
    .to_string()
}

/// The first paragraph of a markdown description, without its marks, cut for a card.
fn brief(text: &str) -> String {
    let first = text.split("\n\n").next().unwrap_or_default();
    let plain: String = first
        .lines()
        .map(|l| l.trim_start_matches(['#', '-', ' ']).trim())
        .collect::<Vec<_>>()
        .join(" ")
        .replace(['*', '_', '`'], "");
    match plain.char_indices().nth(180) {
        Some((at, _)) => format!("{}…", plain[..at].trim_end()),
        None => plain,
    }
}

pub fn caller(user: User) -> Caller {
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
    Query(q): Query<HomeQuery>,
) -> AppResult {
    let code = q.error.as_deref().map(known_error);
    let who = user.clone();
    personal(
        page(
            &state,
            t,
            user,
            code,
            NewWorkspace::default(),
            Refusal::default(),
        )
        .await,
        &who,
    )
}

/// Error codes come back through the address, so only known ones are shown.
fn known_error(code: &str) -> &'static str {
    [
        "limit_reached",
        "invalid_name",
        "not_found",
        "unknown_template",
    ]
    .into_iter()
    .find(|c| *c == code)
    .unwrap_or("internal")
}

fn error_text(t: &Locale, code: &str, limit: i64) -> String {
    match code {
        "limit_reached" => t.home_err_limit.replace("{}", &limit.to_string()),
        "invalid_name" => t.home_err_name.to_string(),
        _ => t.home_err_other.to_string(),
    }
}

async fn page(
    state: &AppState,
    t: Locale,
    user: User,
    error: Option<&'static str>,
    typed: NewWorkspace,
    refusal: Refusal,
) -> AppResult {
    let c = caller(user.clone());
    let env = state.env();
    let (list, watches, collected) = state
        .db
        .read(move |conn| {
            let list = read::workspaces(conn, &c).map_err(anyhow::Error::from)?;
            let watches = stopwatch::of_user(conn, &env, &c).map_err(anyhow::Error::from)?;
            let collected = market::people::installable_spaces(conn, &c)?;
            Ok((list, watches, collected))
        })
        .await?;
    let (archived, active): (Vec<Row>, Vec<Row>) = list
        .into_iter()
        .map(|w| Row {
            mine: w.owner_user_id == user.public_id,
            archived: w.archived_at.is_some(),
            created_at: t.date(&ts::format(w.created_at)),
            id: w.id,
            name: w.name,
        })
        .partition(|r| r.archived);
    let limit = state.config.max_own_workspaces;
    let spaces = collected
        .into_iter()
        .map(|b| SpaceItem {
            title: words(&b.title, t.code),
            description: brief(&words(&b.description, t.code)),
            sections: t.home_template_sections.replace(
                "{}",
                &b.preview["counts"]["sections"]
                    .as_i64()
                    .unwrap_or(0)
                    .to_string(),
            ),
            id: b.id,
        })
        .collect();
    let page = HomeTpl {
        spaces,
        shell: Shell::new(user, "home", "/").with_stopwatch(watches, t.code),
        error: error.map(|code| error_text(&t, code, limit)),
        limit_text: t.home_limit.replace("{}", &limit.to_string()),
        active,
        archived,
        name: typed.name,
        build: typed.build,
        load_error: refusal.error,
        load_problems: refusal.problems,
        t,
    };
    render(StatusCode::OK, page)
}

/// `POST /workspaces/new`: create, then open it. A refusal (the limit, an empty name)
/// comes back on the same page with the typed name kept.
pub async fn create(
    State(state): State<AppState>,
    t: Locale,
    PageUser(user): PageUser,
    Form(form): Form<NewWorkspace>,
) -> AppResult {
    let c = caller(user.clone());
    let env = state.env();
    let name = form.name.clone();
    let build = form.build.clone();
    let resp = commands::run(&state, &c, None, StatusCode::CREATED, move |tx, j, c| {
        if build.is_empty() {
            let input = workspaces::CreateInput {
                name,
                template: None,
            };
            return Ok(serde_json::to_value(workspaces::create(
                tx, j, &env, c, input,
            )?)?);
        }
        let input = market::install::InstallInput {
            name: Some(name),
            ..Default::default()
        };
        let done = market::install::install(tx, j, &env, c, &build, input)?;
        Ok(serde_json::json!({ "id": done.workspace }))
    })
    .await;
    match outcome(resp).await {
        Ok(ws) => {
            let id = ws["id"].as_str().unwrap_or_default();
            Ok(Redirect::to(&format!("/w/{id}")).into_response())
        }
        Err(code) => page(&state, t, user, Some(code), form, Refusal::default()).await,
    }
}

/// `POST /w/{ws}/restore`: bring an archived workspace back and open it.
pub async fn restore(
    State(state): State<AppState>,
    PageUser(user): PageUser,
    Path(ws): Path<String>,
) -> AppResult {
    let c = caller(user);
    let env = state.env();
    let id = ws.clone();
    let resp = commands::run(&state, &c, None, StatusCode::OK, move |tx, j, c| {
        workspaces::set_archived(tx, j, &env, c, &id, false)
    })
    .await;
    let to = match outcome(resp).await {
        Ok(_) => format!("/w/{ws}"),
        Err(code) => format!("/?error={code}"),
    };
    Ok(Redirect::to(&to).into_response())
}

/// `POST /w/{ws}/delete`: delete the workspace for good (docs/060), then home.
pub async fn delete(
    State(state): State<AppState>,
    PageUser(user): PageUser,
    Path(ws): Path<String>,
) -> AppResult {
    let c = caller(user);
    let env = state.env();
    let dir = env.files.workspace_dir(&ws);
    let id = ws.clone();
    let resp = commands::run(&state, &c, None, StatusCode::OK, move |tx, _j, c| {
        workspaces::delete(tx, &env, c, &id)
    })
    .await;
    let to = match outcome(resp).await {
        Ok(_) => {
            crate::routes::remove_workspace_files(&dir);
            "/".to_string()
        }
        Err(code) => format!("/?error={code}"),
    };
    Ok(Redirect::to(&to).into_response())
}

fn refusal(t: &Locale, e: ApiError, state: &AppState) -> Refusal {
    let mb = |n: u64| (n / 1024 / 1024).to_string();
    let error = match e.code {
        "invalid_file" => t.home_load_err_file.to_string(),
        "file_too_large" => t
            .home_load_err_size
            .replace("{}", &mb(state.config.max_import)),
        "no_file" => t.home_load_err_no_file.to_string(),
        "limit_reached" => t
            .home_err_limit
            .replace("{}", &state.config.max_own_workspaces.to_string()),
        "invalid_name" => t.home_err_name.to_string(),
        _ => t.home_err_other.to_string(),
    };
    let problems = e
        .details
        .as_ref()
        .and_then(|d| d["problems"].as_array())
        .map(|list| {
            list.iter()
                .filter_map(|p| p.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    Refusal {
        error: Some(error),
        problems,
    }
}

/// `POST /workspaces/import`: a workspace file (docs/046) as a new workspace, then open
/// it. A refusal comes back on the same page with the file's problems listed.
pub async fn import(
    State(state): State<AppState>,
    t: Locale,
    PageUser(user): PageUser,
    form: Multipart,
) -> AppResult {
    let c = caller(user.clone());
    let done = match crate::routes::api::receive(&state, form).await {
        Ok(r) => transfer::import(&state, &c, r.temp.0.clone(), r.file_name, r.name).await,
        Err(e) => Err(e),
    };
    let done = match done {
        Ok(resp) => outcome(Ok(resp))
            .await
            .map_err(|code| ApiError::invalid(code, "")),
        Err(e) => Err(e),
    };
    match done {
        Ok(v) => {
            let id = v["workspace"]["id"].as_str().unwrap_or_default();
            Ok(Redirect::to(&format!("/w/{id}")).into_response())
        }
        Err(e) => {
            let r = refusal(&t, e, &state);
            page(&state, t, user, None, NewWorkspace::default(), r).await
        }
    }
}
