//! Builds as callers see them (docs/072): the marketplace's list with its search, one's
//! own builds, and one build with its versions.

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use super::{content, is_admin};
use crate::commands::{Caller, Env};
use crate::db::market::{self, Build, Version};
use crate::db::market_people;
use crate::error::ApiError;

/// A build in a list: with how many times it was installed and whether the caller has
/// it in their collection.
#[derive(Serialize)]
pub struct Card {
    #[serde(flatten)]
    pub build: Build,
    pub installs: i64,
    pub collected: bool,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Search {
    pub category: Option<String>,
    pub kind: Option<String>,
    pub q: Option<String>,
}

fn matches(b: &Build, s: &Search) -> bool {
    if s.category
        .as_ref()
        .is_some_and(|c| b.category_id.as_ref() != Some(c))
    {
        return false;
    }
    if s.kind.as_ref().is_some_and(|k| *k != b.kind) {
        return false;
    }
    let Some(q) =
        s.q.as_ref()
            .map(|q| q.trim().to_lowercase())
            .filter(|q| !q.is_empty())
    else {
        return true;
    };
    [
        &b.title.ru,
        &b.title.en,
        &b.description.ru,
        &b.description.en,
        &b.kind,
    ]
    .iter()
    .any(|t| t.to_lowercase().contains(&q))
}

pub(super) fn cards(
    conn: &Connection,
    caller: &Caller,
    list: Vec<Build>,
) -> Result<Vec<Card>, ApiError> {
    let counts = market_people::install_counts(conn)?;
    let mine = market_people::collected_ids(conn, &caller.user.public_id)?;
    Ok(list
        .into_iter()
        .map(|b| Card {
            installs: counts.get(&b.id).copied().unwrap_or_default(),
            collected: mine.contains(&b.id),
            build: b,
        })
        .collect())
}

/// Published builds that match the search; a category's title matches as its ID.
pub fn list(conn: &Connection, caller: &Caller, s: &Search) -> Result<Vec<Card>, ApiError> {
    if s.kind
        .as_ref()
        .is_some_and(|k| !content::KINDS.contains(&k.as_str()))
    {
        return Err(ApiError::invalid("invalid_query", "unknown kind").field("kind"));
    }
    let list = market::published(conn)?
        .into_iter()
        .filter(|b| matches(b, s))
        .collect();
    cards(conn, caller, list)
}

/// The caller's own builds; an administrator's `all` lists everyone's.
pub fn mine(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    all: bool,
) -> Result<Vec<Card>, ApiError> {
    let list = if all && is_admin(env, caller) {
        market::all(conn)?
    } else {
        market::by_author(conn, &caller.user.public_id)?
    };
    cards(conn, caller, list)
}

#[derive(Serialize)]
pub struct Detail {
    #[serde(flatten)]
    pub card: Card,
    pub versions: Vec<Version>,
    /// May the caller change it.
    pub editable: bool,
    /// The draft has something to publish; told to an editor only.
    pub draft_is_new: bool,
    /// A section: its data packages (docs/079).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub packages: Vec<Card>,
    /// A data package: its plan and tables.
    #[serde(skip_serializing_if = "serde_json::Value::is_null")]
    pub data: serde_json::Value,
}

pub(super) fn own_or_admin(env: &Env, caller: &Caller, b: &Build) -> bool {
    is_admin(env, caller) || b.author_user_id.as_deref() == Some(caller.user.public_id.as_str())
}

/// A build the caller sees: published, or theirs, or any for an administrator.
pub fn seen(conn: &Connection, env: &Env, caller: &Caller, id: &str) -> Result<Build, ApiError> {
    market::get(conn, id)?
        .filter(|b| b.status == "published" || own_or_admin(env, caller, b))
        .ok_or_else(|| ApiError::not_found("build"))
}

pub fn get(conn: &Connection, env: &Env, caller: &Caller, id: &str) -> Result<Detail, ApiError> {
    let b = seen(conn, env, caller, id)?;
    let editable = own_or_admin(env, caller, &b);
    let versions = market::versions(conn, id)?;
    let draft_is_new = editable && market::draft_is_new(conn, id)?;
    let packages = if b.kind == content::SECTION {
        let list = market::parts(conn, id)?
            .iter()
            .filter_map(|p| market::get(conn, p).transpose())
            .collect::<anyhow::Result<Vec<Build>>>()?
            .into_iter()
            .filter(|p| {
                p.archived_at.is_none() && (p.status == "published" || own_or_admin(env, caller, p))
            })
            .collect();
        cards(conn, caller, list)?
    } else {
        Vec::new()
    };
    let data = if b.kind == content::DATA {
        super::data::show(&super::data::content_for(conn, &b, editable)?)
    } else {
        serde_json::Value::Null
    };
    let card = cards(conn, caller, vec![b])?
        .pop()
        .ok_or_else(|| ApiError::not_found("build"))?;
    Ok(Detail {
        card,
        versions,
        editable,
        draft_is_new,
        packages,
        data,
    })
}
