//! The steps of a rule (docs/021): create a record, change one, take a step of a
//! process, each through the ordinary command, as the member the rule acts as.

use rusqlite::Connection;
use serde_json::{json, Map, Value as Json};

use super::run::{Cause, Trigger};
use crate::commands::records::{self, CreateInput, UpdateInput};
use crate::commands::transitions::{self, TransitionInput};
use crate::commands::{Env, Journal, Via};
use crate::db::rules::RuleRow;
use crate::error::ApiError;
use crate::events::Event;
use crate::process::rule::{Action, Context, RecordRef, Rule, Value};

fn values(fields: &std::collections::BTreeMap<String, Value>, cx: &Context) -> Map<String, Json> {
    fields
        .iter()
        .map(|(k, v)| (k.clone(), v.resolve(cx)))
        .collect()
}

/// The record a step works on: the trigger, or the one its reference field points to,
/// which must be in a collection the rule is bound to.
fn record_of(
    conn: &Connection,
    env: &Env,
    row: &RuleRow,
    trigger: Option<&Trigger>,
    r: &RecordRef,
) -> Result<(String, i64), ApiError> {
    let trigger =
        trigger.ok_or_else(|| ApiError::invalid("no_record", "a scheduled rule has no record"))?;
    let id = match r {
        RecordRef::Trigger => trigger.id.clone(),
        RecordRef::Field(f) => trigger
            .fields
            .get(f)
            .and_then(Json::as_str)
            .map(str::to_string)
            .ok_or_else(|| {
                ApiError::invalid("no_record", format!("`{f}` is empty: no record to change"))
            })?,
    };
    let (t, rec) = records::find_any(conn, &env.reg, &row.workspace_id, &id)?;
    if !row.targets.values().any(|c| *c == t.coll.id) {
        return Err(ApiError::invalid(
            "not_in_target",
            "The record is in a table this rule is not bound to.",
        ));
    }
    Ok((id, rec.revision))
}

/// The member a rule or a timed step acts as; refused if they are no longer active.
pub fn acting_as(
    conn: &Connection,
    ws: &str,
    member: &str,
    via: Via,
    now: i64,
) -> Result<crate::commands::Caller, ApiError> {
    let gone = || {
        ApiError::forbidden(
            "member_gone",
            "The member it acts as is no longer in the workspace.",
        )
    };
    let m = crate::db::members::get(conn, ws, member, now)?
        .filter(|m| m.is("active"))
        .ok_or_else(gone)?;
    let user = crate::db::users::get(conn, &m.user.public_id)?.ok_or_else(gone)?;
    Ok(crate::commands::Caller {
        user,
        via,
        read_only: false,
        workspaces: None,
    })
}

/// The steps of the rule, as its member. Returns what the journal got.
pub(super) fn steps(
    conn: &Connection,
    env: &Env,
    row: &RuleRow,
    rule: &Rule,
    trigger: Option<&Trigger>,
    cause: &Cause,
    now: i64,
) -> Result<(Vec<i64>, Vec<Event>), ApiError> {
    let caller = acting_as(conn, &row.workspace_id, &row.enabled_by, Via::Rule, now)?;
    let mut chain = cause.chain.clone();
    chain.push(row.id.clone());
    let tag = json!({ "rule": rule.id, "rule_id": row.id, "cause": cause.seq, "chain": chain });
    let key = match cause.seq {
        Some(seq) => format!("rule:{}:{seq}", row.id),
        None => format!("rule:{}:at:{now}", row.id),
    };
    let mut j = Journal::automatic(Via::Rule, key, now, Some(tag));
    let cx = Context {
        now,
        tz: row.timezone.parse().unwrap_or(chrono_tz::UTC),
        record_id: trigger.map(|t| t.id.as_str()),
        record: trigger.map(|t| &t.fields),
    };
    let ws = row.workspace_id.as_str();
    for a in &rule.actions {
        match a {
            Action::Create { target, fields } => {
                let coll = row
                    .targets
                    .get(target)
                    .ok_or_else(|| anyhow::anyhow!("{}: target {target} is not bound", rule.id))?;
                let input = CreateInput {
                    id: None,
                    fields: values(fields, &cx),
                    extra: Map::new(),
                };
                records::create(conn, &mut j, env, &caller, ws, coll, input)?;
            }
            Action::Update { record, fields } => {
                let (id, revision) = record_of(conn, env, row, trigger, record)?;
                let input = UpdateInput {
                    revision,
                    fields: values(fields, &cx),
                    extra: Map::new(),
                };
                records::update(conn, &mut j, env, &caller, ws, &id, input)?;
            }
            Action::Transition {
                record,
                process,
                transition,
                comment,
            } => {
                let (id, revision) = record_of(conn, env, row, trigger, record)?;
                let input = TransitionInput {
                    process: process.clone(),
                    transition: transition.clone(),
                    revision,
                    comment: comment
                        .as_ref()
                        .and_then(|c| c.resolve(&cx).as_str().map(str::to_string)),
                };
                transitions::take(conn, &mut j, env, &caller, (ws, &id), input)?;
            }
        }
    }
    Ok((j.seqs(), j.take_events()))
}
