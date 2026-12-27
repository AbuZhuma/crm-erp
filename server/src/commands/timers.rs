//! Timed steps of processes (docs/021): when a record enters a state that a step with
//! `after` leaves, a job is put in the queue, in the same transaction; when it leaves the
//! state, the job goes. The job runner takes the step when the time comes. Scheduled
//! rules keep their next run in the same queue.

use rusqlite::Connection;
use serde_json::json;

use super::states::leading;
use super::values::Target;
use crate::db::jobs::{self, NewJob};
use crate::db::rules::RuleRow;
use crate::error::ApiError;
use crate::packages::Registry;
use crate::process::rule::Rule;
use crate::process::Process;

/// Keys of a record's timed steps of one process start so; one per step.
fn prefix(record: &str, process: &str) -> String {
    format!("step:{record}:{process}:")
}

/// The record is now in `state` of `p`: its old timed steps go, the new state's come.
pub fn entered(
    conn: &Connection,
    t: &Target,
    record: &str,
    p: &Process,
    state: &str,
    now: i64,
) -> Result<(), ApiError> {
    let prefix = prefix(record, &p.id);
    jobs::remove_prefix(conn, &prefix)?;
    for step in p
        .transitions
        .iter()
        .filter(|s| s.from.iter().any(|f| f == state))
    {
        let Some(after) = step.after_ms else { continue };
        let payload = json!({
            "record": record,
            "collection": t.coll.id,
            "process": p.id,
            "transition": step.id,
            "state": state,
            "since": now,
        });
        jobs::put(
            conn,
            &NewJob {
                workspace_id: &t.coll.workspace_id,
                kind: "step",
                key: &format!("{prefix}{}", step.id),
                due_at: now + after,
                payload: &payload,
                attempts: 0,
                now,
            },
        )?;
    }
    Ok(())
}

/// A new record starts in the initial state of every process leading it.
pub fn created(
    conn: &Connection,
    reg: &Registry,
    t: &Target,
    record: &str,
    now: i64,
) -> Result<(), ApiError> {
    for p in leading(reg, t) {
        entered(conn, t, record, p, &p.initial, now)?;
    }
    Ok(())
}

/// The process no longer leads the collection: its timed steps there are gone.
pub fn detached(conn: &Connection, collection: &str, process: &str) -> Result<(), ApiError> {
    jobs::remove_steps(conn, collection, process)?;
    Ok(())
}

/// The next run of a scheduled rule that is on goes into the queue; otherwise none.
pub fn plan_schedule(
    conn: &Connection,
    reg: &Registry,
    row: &RuleRow,
    now: i64,
) -> anyhow::Result<()> {
    let key = format!("schedule:{}", row.id);
    let schedule = crate::packages::own_logic::rule_of(reg, row).and_then(Rule::schedule);
    let (Some(s), true) = (schedule, row.enabled) else {
        return jobs::remove(conn, &key);
    };
    let tz = row.timezone.parse().unwrap_or(chrono_tz::UTC);
    let Some(due) = s.next_after(now, tz, row.enabled_at) else {
        return jobs::remove(conn, &key);
    };
    jobs::put(
        conn,
        &NewJob {
            workspace_id: &row.workspace_id,
            kind: "schedule",
            key: &key,
            due_at: due,
            payload: &json!({ "rule": row.id }),
            attempts: 0,
            now,
        },
    )
}
