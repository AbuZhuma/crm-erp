//! One run of a rule: its steps, as commands of the member who turned it on, inside the
//! runner's transaction. A run that fails is rolled back alone (a savepoint) and written
//! down with its reason; the changes after it are read on.

use rusqlite::Connection;
use serde_json::{json, Map, Value as Json};

pub use super::steps::acting_as;
use super::steps::steps;
use crate::commands::{Env, Journal, Via};
use crate::db::changes::Change;
use crate::db::jobs::{self, NewJob};
use crate::db::rules::{self as db_rules, NewRun, RuleRow};
use crate::error::ApiError;
use crate::events::Event;
use crate::process::rule::Rule;

/// A chain of rules setting each other off stops here.
pub const MAX_CHAIN: usize = 5;
/// When a held record is tried again: after 10 s, 1 min, 5 min; then the run fails.
const RETRY_AFTER_MS: [i64; 3] = [10_000, 60_000, 300_000];

/// The record that set the rule off.
pub struct Trigger {
    pub id: String,
    pub fields: Map<String, Json>,
}

/// Why a rule runs: the change and the rules that led to it.
pub struct Cause {
    pub seq: Option<i64>,
    pub chain: Vec<String>,
}

impl Cause {
    pub fn of(change: &Change) -> Self {
        let chain = change
            .meta
            .as_ref()
            .and_then(|m| m.get("chain"))
            .and_then(Json::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        Cause {
            seq: Some(change.seq),
            chain,
        }
    }
}

/// How a run ended, besides what it changed.
pub enum Ended {
    Done,
    /// A record was held by someone: tried again later.
    Waiting,
    Failed,
    /// The member it acts as lost the right or left: the rule is off now.
    Stopped,
}

fn savepoint(conn: &Connection, sql: &str) -> anyhow::Result<()> {
    conn.execute_batch(sql)?;
    Ok(())
}

/// Run the rule once, alone: its changes stay only if every step went through.
#[allow(clippy::too_many_arguments)]
pub fn run(
    conn: &Connection,
    env: &Env,
    row: &RuleRow,
    rule: &Rule,
    trigger: Option<&Trigger>,
    cause: &Cause,
    attempt: usize,
    now: i64,
    events: &mut Vec<Event>,
) -> anyhow::Result<Ended> {
    let note = |status: &str, code: Option<&str>, message: Option<&str>, made: &[i64]| {
        db_rules::add_run(
            conn,
            &NewRun {
                rule_id: &row.id,
                at: now,
                cause_seq: cause.seq,
                status,
                code,
                message,
                made,
            },
        )
    };
    if cause.chain.contains(&row.id) {
        note(
            "skipped",
            Some("loop"),
            Some("the rule set itself off through its own change"),
            &[],
        )?;
        return Ok(Ended::Failed);
    }
    if cause.chain.len() >= MAX_CHAIN {
        note(
            "failed",
            Some("chain_too_long"),
            Some("rules set each other off more than 5 times in a row"),
            &[],
        )?;
        return Ok(Ended::Failed);
    }
    savepoint(conn, "SAVEPOINT rule_run")?;
    match steps(conn, env, row, rule, trigger, cause, now) {
        Ok((made, ev)) => {
            savepoint(conn, "RELEASE rule_run")?;
            events.extend(ev);
            note("done", None, None, &made)?;
            Ok(Ended::Done)
        }
        Err(e) => {
            savepoint(conn, "ROLLBACK TO rule_run; RELEASE rule_run")?;
            let held = e.status == axum::http::StatusCode::LOCKED;
            if held && attempt < RETRY_AFTER_MS.len() {
                if let Some(seq) = cause.seq {
                    retry_later(conn, row, seq, attempt, now)?;
                    note("waiting", Some(e.code), Some(&e.message), &[])?;
                    return Ok(Ended::Waiting);
                }
            }
            note("failed", Some(e.code), Some(&e.message), &[])?;
            if e.status == axum::http::StatusCode::FORBIDDEN {
                stop(conn, row, &e, now, events)?;
                return Ok(Ended::Stopped);
            }
            Ok(Ended::Failed)
        }
    }
}

fn retry_later(
    conn: &Connection,
    row: &RuleRow,
    seq: i64,
    attempt: usize,
    now: i64,
) -> anyhow::Result<()> {
    jobs::put(
        conn,
        &NewJob {
            workspace_id: &row.workspace_id,
            kind: "retry",
            key: &format!("retry:{}:{seq}", row.id),
            due_at: now + RETRY_AFTER_MS[attempt],
            payload: &json!({ "rule": row.id, "seq": seq }),
            attempts: attempt as i64 + 1,
            now,
        },
    )
}

/// The rule turns itself off with the reason; the journal says so, as its member.
fn stop(
    conn: &Connection,
    row: &RuleRow,
    e: &ApiError,
    now: i64,
    events: &mut Vec<Event>,
) -> anyhow::Result<()> {
    let mut off = row.clone();
    off.enabled = false;
    off.stopped = Some(json!({ "code": e.code, "message": e.message }));
    db_rules::save(conn, &off)?;
    jobs::remove(conn, &format!("schedule:{}", row.id))?;
    jobs::remove_prefix(conn, &format!("retry:{}:", row.id))?;
    let mut j = Journal::automatic(Via::Rule, format!("rule:{}:stop:{now}", row.id), now, None);
    let shown = |r: &RuleRow| json!({ "enabled": r.enabled, "stopped": r.stopped });
    j.record_with(
        conn,
        &row.workspace_id,
        &row.enabled_by,
        crate::commands::Entry {
            entity: "rule",
            entity_id: &row.id,
            collection_id: None,
            op: "rule_disable",
            before: Some(shown(row)),
            after: Some(shown(&off)),
        },
        Some(json!({ "rule": row.rule, "section": row.section_id })),
    )?;
    events.extend(j.take_events());
    Ok(())
}
