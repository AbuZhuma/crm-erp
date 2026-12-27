//! What processes allow when a record is written by hand (docs/021): the state field is
//! changed only by steps, and the state decides what else may change. One rule for the
//! interface, the API, offline queues and (stage 5.2) rules.

use serde_json::{json, Map, Value as Json};

use super::values::{Changed, Target};
use crate::db::records::Record;
use crate::error::ApiError;
use crate::packages::own_logic::process_of;
use crate::packages::Registry;
use crate::process::Process;

/// The processes leading a collection's records.
pub fn leading<'a>(reg: &'a Registry, t: &'a Target) -> Vec<&'a Process> {
    t.coll
        .processes
        .iter()
        .filter_map(|a| process_of(reg, a))
        .collect()
}

fn managed(p: &Process) -> ApiError {
    ApiError::invalid(
        "field_managed",
        format!(
            "This field is the state of `{}`; take a step instead.",
            p.id
        ),
    )
    .field(format!("fields.{}", p.field))
    .details(json!({ "process": p.id }))
}

fn forbidden(p: &Process, state: Option<&str>, field: Option<String>) -> ApiError {
    let e = ApiError::invalid(
        "state_forbids_edit",
        format!(
            "In the state `{}` of `{}` this cannot be changed.",
            state.unwrap_or_default(),
            p.id
        ),
    )
    .details(json!({ "process": p.id, "state": state }));
    match field {
        Some(f) => e.field(f),
        None => e,
    }
}

pub(super) fn state_of<'r>(p: &Process, r: &'r Record) -> Option<&'r str> {
    r.fields.get(&p.field).and_then(Json::as_str)
}

/// A new record starts in the initial state of each process; another state is refused.
pub fn on_create(
    reg: &Registry,
    t: &Target,
    fields: &Map<String, Json>,
) -> Result<Map<String, Json>, ApiError> {
    let mut out = fields.clone();
    for p in leading(reg, t) {
        match out.get(&p.field) {
            None | Some(Json::Null) => {
                out.insert(p.field.clone(), json!(p.initial));
            }
            Some(v) if v == &json!(p.initial) => {}
            Some(_) => return Err(managed(p)),
        }
    }
    Ok(out)
}

/// A change by hand: not the state, and only what the current state lets edit.
pub fn on_update(reg: &Registry, t: &Target, old: &Record, c: &Changed) -> Result<(), ApiError> {
    for p in leading(reg, t) {
        if c.after.contains_key(&p.field) {
            return Err(managed(p));
        }
        let state = state_of(p, old);
        let edit = p.edit_in(state);
        if let Some(k) = c.after.keys().find(|k| !edit.allows_field(k)) {
            return Err(forbidden(p, state, Some(format!("fields.{k}"))));
        }
        if let Some(k) = c.extra_after.keys().find(|_| !edit.allows_extra()) {
            return Err(forbidden(p, state, Some(format!("extra.{k}"))));
        }
    }
    Ok(())
}

/// Deleting needs a state that edits freely.
pub fn on_delete(reg: &Registry, t: &Target, old: &Record) -> Result<(), ApiError> {
    for p in leading(reg, t) {
        let state = state_of(p, old);
        if !p.edit_in(state).allows_delete() {
            return Err(forbidden(p, state, None));
        }
    }
    Ok(())
}
