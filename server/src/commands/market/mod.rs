//! The marketplace (docs/065, docs/072): builds kept in the database, made from one's own
//! workspace, section or blocks, published in versions, collected by accounts and
//! installed into their workspaces as ordinary own structures.
//!
//! Rights live at the level of the platform, not of a workspace:
//! - anyone signed in sees what is published, collects it and installs it;
//! - a publisher makes builds of their own and publishes them;
//! - an administrator (`MARKET_ADMINS`) changes and hides any build, keeps the
//!   directions and names the publishers; an administrator is a publisher too.

pub mod builds;
pub mod content;
pub mod data;
pub mod install;
pub mod install_blocks;
pub mod people;
mod preview;
pub mod reads;
mod snap_blocks;
mod snapshot;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use super::access::{self, read_only, Need};
use super::{Caller, Env};
use crate::db::market_people;
use crate::error::ApiError;
use crate::fields::I18n;
use content::Content;

/// What the caller may do in the marketplace.
#[derive(Serialize)]
pub struct Me {
    pub admin: bool,
    pub publisher: bool,
}

pub fn is_admin(env: &Env, caller: &Caller) -> bool {
    env.market_admins.contains(&caller.user.public_id)
}

pub fn me(conn: &Connection, env: &Env, caller: &Caller) -> Result<Me, ApiError> {
    let admin = is_admin(env, caller);
    Ok(Me {
        admin,
        publisher: admin || market_people::is_publisher(conn, &caller.user.public_id)?,
    })
}

/// A change: not with a token that only reads.
fn writes(caller: &Caller) -> Result<(), ApiError> {
    if caller.read_only {
        return Err(read_only());
    }
    Ok(())
}

pub fn require_admin(env: &Env, caller: &Caller) -> Result<(), ApiError> {
    writes(caller)?;
    if is_admin(env, caller) {
        Ok(())
    } else {
        Err(ApiError::forbidden(
            "not_market_admin",
            "Only an administrator of the marketplace may do this.",
        ))
    }
}

pub fn require_publisher(conn: &Connection, env: &Env, caller: &Caller) -> Result<(), ApiError> {
    writes(caller)?;
    if me(conn, env, caller)?.publisher {
        Ok(())
    } else {
        Err(ApiError::forbidden(
            "not_publisher",
            "Only a publisher may make builds; an administrator of the marketplace grants it.",
        ))
    }
}

/// What a build is made from: a workspace, one of its sections, or blocks of a page.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct From {
    pub workspace: String,
    pub section: Option<String>,
    pub page: Option<String>,
    /// Indexes of the page's blocks; all of them when left out.
    pub blocks: Option<Vec<usize>>,
    /// A data package of the section's records (docs/079).
    #[serde(default)]
    pub data: bool,
    /// Data: records of the workspace's other tables to take as well.
    #[serde(default)]
    pub records: Vec<String>,
}

impl From {
    pub fn kind(&self) -> Result<&'static str, ApiError> {
        match (&self.section, &self.page) {
            (Some(_), None) if self.data && self.blocks.is_none() => Ok(content::DATA),
            _ if self.data || !self.records.is_empty() => Err(ApiError::invalid(
                "invalid_source",
                "data is taken from a section",
            )
            .field("from")),
            (None, None) if self.blocks.is_none() => Ok(content::SPACE),
            (Some(_), None) if self.blocks.is_none() => Ok(content::SECTION),
            (None, Some(_)) => Ok(content::BLOCKS),
            _ => Err(ApiError::invalid(
                "invalid_source",
                "name a workspace, a section of it, or a page with blocks",
            )
            .field("from")),
        }
    }
}

/// The content taken from the source, and its summary.
pub fn take(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    from: &From,
) -> Result<(Content, serde_json::Value), ApiError> {
    let kind = from.kind()?;
    let a = access::workspace(conn, env, caller, &from.workspace, Need::Read)?;
    let content = match kind {
        content::SPACE => snapshot::space(conn, env, &a)?,
        content::SECTION => {
            snapshot::section(conn, env, &a, from.section.as_deref().unwrap_or_default())?
        }
        content::DATA => {
            let section = from.section.as_deref().unwrap_or_default();
            let pack = data::take(conn, env, &a, section, &from.records)?;
            let name = crate::db::sections::get(conn, &a.ws.id, section)?
                .map(|s| s.name)
                .unwrap_or_default();
            content::Content {
                format: content::FORMAT.into(),
                kind: content::DATA.into(),
                name,
                workspace: a.ws.id.clone(),
                members: Vec::new(),
                schemas: Default::default(),
                tables: Default::default(),
                blocks: Vec::new(),
                slots: Vec::new(),
                data: Some(pack),
            }
        }
        _ => snap_blocks::blocks(
            conn,
            env,
            &a,
            from.page.as_deref().unwrap_or_default(),
            from.blocks.as_deref(),
        )?,
    };
    let preview = preview::of(conn, env, &a.ws.id, &content)?;
    Ok((content, preview))
}

/// Words in two languages as typed: at least one; the other takes its text.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Words {
    pub ru: Option<String>,
    pub en: Option<String>,
}

impl Words {
    /// Both languages, each at most `max` characters; `required` refuses none at all.
    pub fn clean(self, field: &str, max: usize, required: bool) -> Result<I18n, ApiError> {
        let tidy = |s: Option<String>| s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let (ru, en) = (tidy(self.ru), tidy(self.en));
        let (ru, en) = match (ru, en) {
            (Some(r), Some(e)) => (r, e),
            (Some(r), None) => (r.clone(), r),
            (None, Some(e)) => (e.clone(), e),
            (None, None) if !required => (String::new(), String::new()),
            (None, None) => {
                return Err(
                    ApiError::invalid("invalid_text", "write it in at least one language")
                        .field(field),
                )
            }
        };
        for (lang, s) in [("ru", &ru), ("en", &en)] {
            if s.chars().count() > max {
                return Err(
                    ApiError::invalid("invalid_text", format!("at most {max} characters"))
                        .field(format!("{field}.{lang}")),
                );
            }
        }
        Ok(I18n { ru, en })
    }
}
