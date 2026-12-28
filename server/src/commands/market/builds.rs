//! Builds: made from a source by a publisher, described, published in versions, hidden
//! and deleted (docs/072). The draft is the build's content; publishing copies it into
//! the next version, which is what installs take.

use rusqlite::Connection;
use serde::Deserialize;

use super::reads::{own_or_admin, seen};
use super::{content, require_admin, require_publisher, take, From, Words};
use crate::commands::{double_option, Caller, Env};
use crate::db::market::{self, Build, Draft};
use crate::db::{market_people, now_ms};
use crate::error::ApiError;

pub const MAX_TITLE: usize = 120;
pub const MAX_DESCRIPTION: usize = 20_000;
/// Bytes of a build's content at most.
pub const MAX_CONTENT: usize = 16 << 20;

/// A build the caller may change: theirs while they publish, or any for an
/// administrator.
fn editable(conn: &Connection, env: &Env, caller: &Caller, id: &str) -> Result<Build, ApiError> {
    require_publisher(conn, env, caller)?;
    let b = seen(conn, env, caller, id)?;
    if !own_or_admin(env, caller, &b) {
        return Err(ApiError::forbidden(
            "not_author",
            "Only its author or an administrator may change a build.",
        ));
    }
    Ok(b)
}

fn category(conn: &Connection, id: Option<&str>) -> Result<(), ApiError> {
    let Some(id) = id else { return Ok(()) };
    if market_people::categories(conn, false)?
        .iter()
        .any(|c| c.id == id)
    {
        Ok(())
    } else {
        Err(ApiError::invalid("unknown_category", "no such direction").field("category"))
    }
}

/// The content and its summary as stored text.
fn stored(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    from: &From,
) -> Result<(String, String, &'static str), ApiError> {
    let kind = from.kind()?;
    let (c, preview) = take(conn, env, caller, from)?;
    let text = serde_json::to_string(&c)?;
    if text.len() > MAX_CONTENT {
        return Err(ApiError::invalid(
            "too_large",
            format!(
                "A build holds at most {} MB of structure.",
                MAX_CONTENT >> 20
            ),
        )
        .field("from"));
    }
    Ok((text, preview.to_string(), kind))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateInput {
    pub from: From,
    pub title: Words,
    #[serde(default)]
    pub description: Words,
    pub category: Option<String>,
}

pub fn create(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    input: CreateInput,
) -> Result<Build, ApiError> {
    require_publisher(conn, env, caller)?;
    let title = input.title.clean("title", MAX_TITLE, true)?;
    let description = input
        .description
        .clean("description", MAX_DESCRIPTION, false)?;
    category(conn, input.category.as_deref())?;
    let (text, preview, kind) = stored(conn, env, caller, &input.from)?;
    let id = crate::db::new_id();
    let draft = Draft {
        kind,
        category_id: input.category.as_deref(),
        title: &title,
        description: &description,
        content: &text,
        format: content::VERSION,
        preview: &preview,
    };
    market::insert(conn, &id, &caller.user.public_id, &draft, now_ms())?;
    market::get(conn, &id)?.ok_or_else(|| ApiError::not_found("build"))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AboutInput {
    pub title: Option<Words>,
    pub description: Option<Words>,
    #[serde(default, deserialize_with = "double_option")]
    pub category: Option<Option<String>>,
    /// `true`: the build becomes the system's, with no author; administrators only, and
    /// there is no way back (docs/074).
    pub system: Option<bool>,
}

pub fn about(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    id: &str,
    input: AboutInput,
) -> Result<Build, ApiError> {
    let b = editable(conn, env, caller, id)?;
    let title = match input.title {
        Some(t) => t.clean("title", MAX_TITLE, true)?,
        None => b.title.clone(),
    };
    let description = match input.description {
        Some(d) => d.clean("description", MAX_DESCRIPTION, false)?,
        None => b.description.clone(),
    };
    let category_id = match input.category {
        Some(c) => c,
        None => b.category_id.clone(),
    };
    category(conn, category_id.as_deref())?;
    match input.system {
        Some(true) => {
            require_admin(env, caller)?;
            market::make_system(conn, id)?;
        }
        Some(false) if b.author_user_id.is_none() => {
            return Err(ApiError::invalid(
                "system_stays",
                "a build of the system cannot get an author",
            )
            .field("system"))
        }
        _ => {}
    }
    market::set_about(
        conn,
        id,
        category_id.as_deref(),
        &title,
        &description,
        now_ms(),
    )?;
    market::get(conn, id)?.ok_or_else(|| ApiError::not_found("build"))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContentInput {
    pub from: From,
}

/// The draft taken again from a source of the same kind.
pub fn retake(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    id: &str,
    input: ContentInput,
) -> Result<Build, ApiError> {
    let b = editable(conn, env, caller, id)?;
    if input.from.kind()? != b.kind {
        return Err(ApiError::invalid(
            "kind_differs",
            format!("this build is of kind `{}`", b.kind),
        )
        .field("from"));
    }
    let (mut text, preview, kind) = stored(conn, env, caller, &input.from)?;
    if kind == content::DATA {
        let mut c: content::Content = serde_json::from_str(&text)?;
        super::data::carry_plan(conn, id, &mut c)?;
        text = serde_json::to_string(&c)?;
    }
    market::set_content(conn, id, &text, content::VERSION, &preview, now_ms())?;
    market::get(conn, id)?.ok_or_else(|| ApiError::not_found("build"))
}

/// The draft as the next version; the build shows in the marketplace.
pub fn publish(conn: &Connection, env: &Env, caller: &Caller, id: &str) -> Result<Build, ApiError> {
    let b = editable(conn, env, caller, id)?;
    if b.category_id.is_none() {
        return Err(
            ApiError::invalid("no_category", "choose a direction before publishing")
                .field("category"),
        );
    }
    super::data::publishable(conn, &b)?;
    market::publish(conn, id, &caller.user.public_id, now_ms())?;
    market::get(conn, id)?.ok_or_else(|| ApiError::not_found("build"))
}

/// Hidden from the marketplace, or shown again; collections keep it either way.
pub fn set_hidden(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    id: &str,
    hidden: bool,
) -> Result<Build, ApiError> {
    let b = editable(conn, env, caller, id)?;
    let status = match (hidden, b.version) {
        (true, _) => "hidden",
        (false, 0) => {
            return Err(ApiError::conflict(
                "not_published",
                "Publish the build first.",
            ))
        }
        (false, _) => "published",
    };
    market::set_status(conn, id, status, now_ms())?;
    market::get(conn, id)?.ok_or_else(|| ApiError::not_found("build"))
}

pub fn delete(conn: &Connection, env: &Env, caller: &Caller, id: &str) -> Result<(), ApiError> {
    editable(conn, env, caller, id)?;
    market::archive(conn, id, now_ms())?;
    Ok(())
}

/// The plan of a data package's draft: its form and how the answers move the data
/// (docs/079).
pub fn plan(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    id: &str,
    plan: super::data::Plan,
) -> Result<Build, ApiError> {
    let b = editable(conn, env, caller, id)?;
    super::data::set_plan(conn, &b, plan, now_ms())
}
