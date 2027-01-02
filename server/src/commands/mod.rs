//! The command pipeline (docs/007). Every change, from any source, goes one way:
//!
//! ```text
//! command → who (Caller) → rights (access.rs) → edit locks (locks.rs) → data checks
//!         → one transaction: the change + its journal entries
//!         → after commit: events
//! ```
//!
//! [`run`] owns the transaction, the idempotency key and the events; a command is a
//! closure that checks and changes, and writes to the [`Journal`]. Returning an error
//! from it rolls everything back. Reads do not pass here (see `read.rs`).

pub mod access;
mod action_run;
pub mod actions;
mod blocks;
pub mod collections;
pub mod compatible;
pub mod convert;
pub mod course_calendar;
mod course_close;
pub mod course_day;
pub mod course_group;
pub mod course_read;
pub mod course_review;
pub mod course_time;
pub mod course_topics;
mod entries;
pub mod export;
pub mod export_blocks;
mod export_items;
mod export_labels;
mod export_plan;
pub mod export_sheet;
mod export_table;
mod export_xlsx;
pub mod feed;
pub mod field_values;
pub mod files;
pub mod flashcards;
pub mod forms;
pub mod goals;
pub mod grants;
pub mod invite_links;
mod journal;
mod leaving;
pub mod list;
pub mod locks;
pub mod market;
pub mod members;
mod metric_query;
pub mod metrics;
pub mod mine;
pub mod page_moves;
pub mod pages;
pub mod positions;
pub mod processes;
pub mod read;
pub mod reading;
mod record_state;
pub mod records;
pub mod roles;
pub mod rules;
pub mod sections;
pub mod spaces;
mod states;
pub mod step_checks;
pub mod stopwatch;
pub mod stopwatch_pause;
pub mod templates;
pub mod timers;
pub mod today;
mod today_plan;
pub mod transfer;
pub use today_plan::plan as today_plan;
pub mod block_defs;
pub mod own_fields;
pub mod own_interfaces;
pub mod own_logic;
pub mod transitions;
pub mod user_fields;
mod values;
mod widget_blocks;
pub mod widget_data;
mod widget_specs;
pub mod workspaces;

use axum::http::{header, HeaderValue, StatusCode};
use axum::response::IntoResponse;
use rusqlite::Transaction;
use serde::{Deserialize, Deserializer, Serialize};
use std::sync::Arc;

pub use entries::{Entry, Journal};

use crate::db::{self, now_ms, users::User};
use crate::error::{ApiError, ApiResult};
use crate::events::Event;
use crate::packages::Registry;
use crate::AppState;

pub const MAX_SECTIONS: i64 = 500;
pub const MAX_COLLECTIONS: i64 = 500;
pub const MAX_USER_FIELDS: usize = 100;
/// Own tables of a workspace and fields of one (docs/056), removed ones included.
pub const MAX_OWN_TABLES: i64 = 500;
pub const MAX_OWN_FIELDS: usize = 200;
const NAME_MAX: usize = 100;

/// What commands and queries need besides the database and the caller.
#[derive(Clone)]
pub struct Env {
    pub reg: Arc<Registry>,
    pub access: Arc<crate::access::Cache>,
    /// Edit locks (docs/019).
    pub locks: Arc<crate::locks::Table>,
    /// Counted metrics (docs/023).
    pub metrics: Arc<crate::metrics::cache::Cache>,
    /// Active workspaces one user may own.
    pub max_own_workspaces: i64,
    /// For accounts first seen through an invitation.
    pub default_timezone: String,
    /// Uploaded files (docs/034).
    pub files: crate::files::Store,
    /// Accounts that administer the marketplace (docs/072).
    pub market_admins: Arc<Vec<String>>,
}

/// Who sends a command or a query.
#[derive(Clone, Debug)]
pub struct Caller {
    pub user: User,
    pub via: Via,
    /// API tokens may be limited to reading and to some workspaces.
    pub read_only: bool,
    pub workspaces: Option<Vec<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Via {
    /// The interface, with a browser session.
    Ui,
    /// An API token.
    Api,
    /// A rule, as the member who turned it on (docs/021).
    Rule,
    /// A timed step of a process, as the member who attached the process.
    Timer,
}

impl Via {
    pub fn name(self) -> &'static str {
        match self {
            Via::Ui => "ui",
            Via::Api => "api",
            Via::Rule => "rule",
            Via::Timer => "timer",
        }
    }
}

/// Idempotency: the client's key and a hash of the request it was first sent with.
pub struct CommandKey {
    pub id: String,
    pub request_hash: String,
}

struct Outcome {
    status: u16,
    body: String,
    events: Vec<Event>,
    replay: bool,
}

/// Run a command in one transaction and answer with its JSON result and `status`.
/// With a key, a repeat of the same request returns the first answer without running
/// again; the same key with a different request is refused.
pub async fn run<T, F>(
    state: &AppState,
    caller: &Caller,
    key: Option<CommandKey>,
    status: StatusCode,
    f: F,
) -> ApiResult
where
    T: Serialize,
    F: FnOnce(&Transaction, &mut Journal, &Caller) -> Result<T, ApiError> + Send + 'static,
{
    let caller = caller.clone();
    let outcome = state
        .db
        .write(move |tx| {
            let now = now_ms();
            let user_id = caller.user.public_id.clone();
            if let Some(k) = &key {
                if let Some(prev) = db::commands::find(tx, &user_id, &k.id)? {
                    if prev.request_hash != k.request_hash {
                        return Err(ApiError::invalid(
                            "command_id_reused",
                            "This Idempotency-Key was already used for a different request.",
                        )
                        .into());
                    }
                    return Ok(Outcome {
                        status: prev.status,
                        body: prev.response,
                        events: Vec::new(),
                        replay: true,
                    });
                }
            }
            let mut journal =
                Journal::for_command(caller.via, key.as_ref().map(|k| k.id.clone()), now);
            let value = f(tx, &mut journal, &caller)?;
            let body = serde_json::to_string(&value)?;
            if let Some(k) = &key {
                let stored = db::commands::Stored {
                    request_hash: k.request_hash.clone(),
                    status: status.as_u16(),
                    response: body.clone(),
                };
                db::commands::save(tx, &user_id, &k.id, &stored, now)?;
            }
            Ok(Outcome {
                status: status.as_u16(),
                body,
                events: journal.take_events(),
                replay: false,
            })
        })
        .await?;
    state.events.publish(outcome.events);
    let mut resp = (
        StatusCode::from_u16(outcome.status).unwrap_or(StatusCode::OK),
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        )],
        outcome.body,
    )
        .into_response();
    if outcome.replay {
        resp.headers_mut()
            .insert("idempotent-replayed", HeaderValue::from_static("true"));
    }
    Ok(resp)
}

/// A name given by a user: trimmed, 1..=100 characters, one line.
pub fn clean_name(name: &str, field: &str) -> Result<String, ApiError> {
    let name = name.trim();
    let len = name.chars().count();
    if len == 0 || len > NAME_MAX || name.chars().any(char::is_control) {
        return Err(ApiError::invalid(
            "invalid_name",
            format!("1 to {NAME_MAX} characters, one line"),
        )
        .field(field));
    }
    Ok(name.to_string())
}

/// The entity changed since the client read it.
pub fn check_revision(current: i64, sent: i64) -> Result<(), ApiError> {
    if current == sent {
        Ok(())
    } else {
        Err(ApiError::conflict(
            "revision_conflict",
            "Changed by someone else since you read it; reload and try again.",
        )
        .details(serde_json::json!({ "revision": current })))
    }
}

/// Where to put an item among `count` siblings: the end by default.
pub fn place(position: Option<i64>, count: usize) -> usize {
    position.map_or(count, |p| p.clamp(0, count as i64) as usize)
}

/// For PATCH bodies: a missing key is `None`, `null` is `Some(None)`.
pub fn double_option<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}
