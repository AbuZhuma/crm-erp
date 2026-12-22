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
use std::collections::BTreeMap;

fn values(fields: &BTreeMap<String, Value>, cx: &Context) -> Map<String, Json> {
    fields
        .iter()
        .map(|(k, v)| (k.clone(), v.resolve(cx)))
        .collect()
}

/// What steps work on: the collections bound to their targets (key → collection ID), the
/// record they are about (what set a rule off, the record an action's button is on) and
/// the fields of an action's dialog.
pub struct Scope<'a> {
    pub ws: &'a str,
    pub targets: &'a BTreeMap<String, String>,
    pub record: Option<&'a Trigger>,
    pub input: Option<&'a Map<String, Json>>,
}

/// The record a step works on, which must be in a collection bound to a target.
/// `made`: what each step before made, by step; the record and its revision now.
fn record_of(
    conn: &Connection,
    env: &Env,
    scope: &Scope,
    r: &RecordRef,
    made: &[Option<String>],
) -> Result<(String, i64), ApiError> {
    let no_record = || ApiError::invalid("no_record", "there is no record to change");
    let id = match r {
        RecordRef::Created(n) => made.get(n - 1).cloned().flatten().ok_or_else(no_record)?,
        RecordRef::Trigger => scope.record.ok_or_else(no_record)?.id.clone(),
        RecordRef::Field(f) | RecordRef::Input(f) => {
            let from = match r {
                RecordRef::Field(_) => scope.record.map(|t| &t.fields),
                _ => scope.input,
            };
            from.and_then(|m| m.get(f))
                .and_then(Json::as_str)
                .map(str::to_string)
                .ok_or_else(|| {
                    ApiError::invalid("no_record", format!("`{f}` is empty: no record to change"))
                })?
        }
    };
    let (t, rec) = records::find_any(conn, &env.reg, scope.ws, &id)?;
    if !scope.targets.values().any(|c| *c == t.coll.id) {
        return Err(ApiError::invalid(
            "not_in_target",
            "The record is in a table these steps are not bound to.",
        ));
    }
    Ok((id, rec.revision))
}

/// Do the steps, one by one, as `caller`, writing to `j`: a rule's or an action's.
pub fn perform(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &crate::commands::Caller,
    scope: &Scope,
    actions: &[Action],
    cx: &Context,
) -> Result<(), ApiError> {
    let mut made: Vec<Option<String>> = Vec::with_capacity(actions.len());
    for a in actions {
        let mut created = None;
        match a {
            Action::Create { target, fields } => {
                let coll = scope
                    .targets
                    .get(target)
                    .ok_or_else(|| anyhow::anyhow!("target {target} is not bound"))?;
                let input = CreateInput {
                    id: None,
                    fields: values(fields, cx),
                    extra: Map::new(),
                };
                created = Some(records::create(conn, j, env, caller, scope.ws, coll, input)?.id);
            }
            Action::Update { record, fields } => {
                let (id, revision) = record_of(conn, env, scope, record, &made)?;
                let input = UpdateInput {
                    revision,
                    fields: values(fields, cx),
                    extra: Map::new(),
                };
                records::update(conn, j, env, caller, scope.ws, &id, input)?;
            }
            Action::Transition {
                record,
                process,
                transition,
                comment,
            } => {
                let (id, revision) = record_of(conn, env, scope, record, &made)?;
                let input = TransitionInput {
                    process: process.clone(),
                    transition: transition.clone(),
                    revision,
                    comment: comment
                        .as_ref()
                        .and_then(|c| c.resolve(cx).as_str().map(str::to_string)),
                };
                transitions::take(conn, j, env, caller, (scope.ws, &id), input)?;
            }
        }
        made.push(created);
    }
    Ok(())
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
        input: None,
        me: Some(&row.enabled_by),
        members: None,
    };
    let scope = Scope {
        ws: &row.workspace_id,
        targets: &row.targets,
        record: trigger,
        input: None,
    };
    perform(conn, &mut j, env, &caller, &scope, &rule.actions, &cx)?;
    Ok((j.seqs(), j.take_events()))
}
