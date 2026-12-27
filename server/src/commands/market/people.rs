//! Directions and publishers, kept by administrators, and each account's collection
//! (docs/072).

use std::sync::LazyLock;

use regex::Regex;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use super::content::SPACE;
use super::reads::{seen, Card};
use super::{require_admin, Words};
use crate::commands::{Caller, Env};
use crate::db::market::Build;
use crate::db::market_people::{self as people, Category, Publisher};
use crate::db::{market, new_id, now_ms};
use crate::error::ApiError;

static SLUG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z0-9][a-z0-9-]{0,39}$").expect("slug pattern"));

static ACCOUNT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^AZ-[0-9A-Z]{8}$").expect("account pattern"));

const MAX_CATEGORY_TITLE: usize = 60;

/// Directions: administrators see the archived ones too.
pub fn categories(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
) -> Result<Vec<Category>, ApiError> {
    Ok(people::categories(conn, super::is_admin(env, caller))?)
}

fn slug(conn: &Connection, s: &str, id: &str) -> Result<String, ApiError> {
    let s = s.trim().to_lowercase();
    if !SLUG.is_match(&s) {
        return Err(ApiError::invalid(
            "invalid_slug",
            "1 to 40 small Latin letters, digits and dashes",
        )
        .field("slug"));
    }
    if people::slug_taken(conn, &s, id)? {
        return Err(
            ApiError::conflict("slug_taken", "Another direction has this slug.").field("slug"),
        );
    }
    Ok(s)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CategoryInput {
    pub slug: Option<String>,
    pub title: Option<Words>,
    pub position: Option<i64>,
    pub archived: Option<bool>,
}

pub fn create_category(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    input: CategoryInput,
) -> Result<Category, ApiError> {
    require_admin(env, caller)?;
    let id = new_id();
    let slug = slug(conn, input.slug.as_deref().unwrap_or_default(), &id)?;
    let title = input
        .title
        .unwrap_or_default()
        .clean("title", MAX_CATEGORY_TITLE, true)?;
    let position = match input.position {
        Some(p) => p,
        None => people::categories(conn, true)?.len() as i64,
    };
    let c = Category {
        id,
        slug,
        title,
        position,
        archived_at: None,
    };
    people::category_insert(conn, &c, now_ms())?;
    Ok(c)
}

pub fn update_category(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    id: &str,
    input: CategoryInput,
) -> Result<Category, ApiError> {
    require_admin(env, caller)?;
    let mut c = people::categories(conn, true)?
        .into_iter()
        .find(|c| c.id == id)
        .ok_or_else(|| ApiError::not_found("category"))?;
    if let Some(s) = &input.slug {
        c.slug = slug(conn, s, id)?;
    }
    if let Some(t) = input.title {
        c.title = t.clean("title", MAX_CATEGORY_TITLE, true)?;
    }
    if let Some(p) = input.position {
        c.position = p;
    }
    match input.archived {
        Some(true) if c.archived_at.is_none() => c.archived_at = Some(now_ms()),
        Some(false) => c.archived_at = None,
        _ => {}
    }
    people::category_update(conn, &c)?;
    Ok(c)
}

pub fn publishers(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
) -> Result<Vec<Publisher>, ApiError> {
    if !super::is_admin(env, caller) {
        return Err(ApiError::forbidden(
            "not_market_admin",
            "Only an administrator of the marketplace may do this.",
        ));
    }
    Ok(people::publishers(conn)?)
}

/// The right to publish, to an account that has signed in here at least once.
pub fn grant(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    user: &str,
) -> Result<Vec<Publisher>, ApiError> {
    require_admin(env, caller)?;
    let user = user.trim().to_uppercase();
    if !ACCOUNT.is_match(&user) {
        return Err(
            ApiError::invalid("invalid_account", "an account ID like AZ-00000000").field("user"),
        );
    }
    if !people::user_exists(conn, &user)? {
        return Err(ApiError::not_found("user"));
    }
    people::grant(conn, &user, &caller.user.public_id, now_ms())?;
    Ok(people::publishers(conn)?)
}

pub fn revoke(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    user: &str,
) -> Result<Vec<Publisher>, ApiError> {
    require_admin(env, caller)?;
    if !people::revoke(conn, &user.trim().to_uppercase())? {
        return Err(ApiError::not_found("publisher"));
    }
    Ok(people::publishers(conn)?)
}

#[derive(Serialize)]
pub struct Collected {
    #[serde(flatten)]
    pub card: Card,
    #[serde(serialize_with = "crate::db::ts::serialize")]
    pub added_at: i64,
}

/// The caller's collection, newest added first.
pub fn collection(conn: &Connection, caller: &Caller) -> Result<Vec<Collected>, ApiError> {
    let counts = people::install_counts(conn)?;
    Ok(market::collected(conn, &caller.user.public_id)?
        .into_iter()
        .map(|(b, added_at)| Collected {
            card: Card {
                installs: counts.get(&b.id).copied().unwrap_or_default(),
                collected: true,
                build: b,
            },
            added_at,
        })
        .collect())
}

fn changes(caller: &Caller) -> Result<(), ApiError> {
    if caller.read_only {
        return Err(crate::commands::access::read_only());
    }
    Ok(())
}

pub fn collect(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    id: &str,
) -> Result<Vec<Collected>, ApiError> {
    changes(caller)?;
    seen(conn, env, caller, id)?;
    people::collect(conn, &caller.user.public_id, id, now_ms())?;
    collection(conn, caller)
}

pub fn uncollect(conn: &Connection, caller: &Caller, id: &str) -> Result<Vec<Collected>, ApiError> {
    changes(caller)?;
    if !people::uncollect(conn, &caller.user.public_id, id)? {
        return Err(ApiError::not_found("build"));
    }
    collection(conn, caller)
}

/// Space builds of the caller's collection they may install: published, or their own.
pub fn installable_spaces(conn: &Connection, caller: &Caller) -> anyhow::Result<Vec<Build>> {
    let me = caller.user.public_id.as_str();
    Ok(market::collected(conn, me)?
        .into_iter()
        .map(|(b, _)| b)
        .filter(|b| b.kind == SPACE)
        .filter(|b| b.status == "published" || b.author_user_id.as_deref() == Some(me))
        .collect())
}
