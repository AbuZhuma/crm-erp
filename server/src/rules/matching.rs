//! Does a change of the journal set a rule off? The event, the watched collection, the
//! fields that changed, the step of the process, and the rule's `where` on the record.

use rusqlite::Connection;
use serde_json::{Map, Value as Json};

use super::run::Trigger;
use crate::commands::step_checks::conditions;
use crate::commands::{records, Env};
use crate::db::changes::Change;
use crate::db::record_list;
use crate::db::rules::RuleRow;
use crate::error::ApiError;
use crate::process::rule::{EventKind, Rule};

fn changed_fields(change: &Change) -> Vec<&str> {
    change
        .after
        .as_ref()
        .and_then(|a| a.get("fields"))
        .and_then(Json::as_object)
        .map(|m| m.keys().map(String::as_str).collect())
        .unwrap_or_default()
}

fn meta<'a>(change: &'a Change, key: &str) -> Option<&'a str> {
    change.meta.as_ref()?.get(key)?.as_str()
}

/// Without the database: the kind of change, the collection, the fields, the step.
fn fits(row: &RuleRow, rule: &Rule, change: &Change) -> bool {
    let Some(on) = rule.on() else { return false };
    if change.entity != "record" || change.seq <= row.start_seq {
        return false;
    }
    let watched = row.targets.get(&on.target);
    if change.collection_id.as_ref() != watched || change.op != on.event.op() {
        return false;
    }
    // Starting a process is a setup step, not someone changing the record.
    if on.event == EventKind::Updated
        && change
            .meta
            .as_ref()
            .is_some_and(|m| m.get("started").is_some())
    {
        return false;
    }
    if !on.changed.is_empty()
        && !changed_fields(change)
            .iter()
            .any(|f| on.changed.iter().any(|c| c == f))
    {
        return false;
    }
    if let Some(p) = &on.process {
        if meta(change, "process") != Some(p) {
            return false;
        }
    }
    if let Some(t) = &on.transition {
        if meta(change, "transition") != Some(t) {
            return false;
        }
    }
    true
}

/// The record that set the rule off, if the change does and the record meets `where`.
pub fn sets_off(
    conn: &Connection,
    env: &Env,
    row: &RuleRow,
    rule: &Rule,
    change: &Change,
) -> Result<Option<Trigger>, ApiError> {
    if !fits(row, rule, change) {
        return Ok(None);
    }
    let (t, rec) = match records::find_any(conn, &env.reg, &row.workspace_id, &change.entity_id) {
        Ok(found) => found,
        // Gone for good (an emptied trash): nothing to work on.
        Err(e) if e.status == axum::http::StatusCode::NOT_FOUND => return Ok(None),
        Err(e) => return Err(e),
    };
    let filters = rule
        .on()
        .map(|on| on.filters.as_slice())
        .unwrap_or_default();
    if !filters.is_empty()
        && !record_list::matches(conn, &t.schema, &rec.id, &conditions(&t, filters)?)?
    {
        return Ok(None);
    }
    let fields: Map<String, Json> = rec.fields.into_iter().collect();
    Ok(Some(Trigger { id: rec.id, fields }))
}
