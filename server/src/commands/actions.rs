//! Actions (docs/023): attaching one to a collection, as a change of the section's setup.
//! Running them is in `action_run.rs`.

use rusqlite::Connection;
use serde::Deserialize;
use serde_json::json;
use std::collections::BTreeMap;

use super::access::Access;
use super::processes::open;
use super::rules::check_targets;
use super::{check_revision, Caller, Entry, Env, Journal};
use crate::db::collections::{self, AttachedAction, Collection};
use crate::error::ApiError;
use crate::process::action::ActionDef;

pub use super::action_run::{available, run, Over, RunInput};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttachInput {
    pub action: String,
    /// Collections for the action's own targets, by key.
    #[serde(default)]
    pub targets: BTreeMap<String, String>,
    pub revision: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DetachInput {
    pub revision: i64,
}

pub(super) fn def<'a>(env: &'a Env, id: &str) -> Result<&'a ActionDef, ApiError> {
    env.reg
        .actions
        .get(id)
        .ok_or_else(|| ApiError::invalid("unknown_action", "no such action").field("action"))
}

fn ids(list: &[AttachedAction]) -> Vec<&str> {
    list.iter().map(|x| x.action.as_str()).collect()
}

fn journal_setup(
    conn: &Connection,
    j: &mut Journal,
    a: &Access,
    c: &Collection,
    list: &[AttachedAction],
    op: &'static str,
    action: &str,
) -> Result<(), ApiError> {
    let entry = Entry {
        entity: "collection",
        entity_id: &c.id,
        collection_id: Some(&c.id),
        op,
        before: Some(json!({ "actions": ids(&c.actions) })),
        after: Some(json!({ "actions": ids(list) })),
    };
    j.record_with(
        conn,
        &a.ws.id,
        &a.member_id,
        entry,
        Some(json!({ "action": action })),
    )?;
    Ok(())
}

pub fn attach(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    (ws, coll_id): (&str, &str),
    input: AttachInput,
) -> Result<Collection, ApiError> {
    let (a, c) = open(conn, env, caller, ws, coll_id)?;
    check_revision(c.revision, input.revision)?;
    let d = def(env, &input.action)?;
    attach_checked(conn, j, env, &a, &c, d, input.targets, false)
}

/// Attach after the rights were checked (templates check theirs). `made_here`: the
/// target collections were just made by the same command.
#[allow(clippy::too_many_arguments)]
pub(super) fn attach_checked(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    a: &Access,
    c: &Collection,
    d: &ActionDef,
    targets: BTreeMap<String, String>,
    made_here: bool,
) -> Result<Collection, ApiError> {
    if !env.reg.fits(&c.schema_id, &d.requires) {
        return Err(ApiError::invalid(
            "action_does_not_fit",
            format!(
                "`{}` is for `{}`; this collection is `{}`",
                d.id, d.requires, c.schema_id
            ),
        )
        .field("action"));
    }
    if c.actions.iter().any(|x| x.action == d.id) {
        return Err(ApiError::conflict(
            "already_attached",
            "This action is already on the collection.",
        ));
    }
    check_targets(conn, &env.reg, a, &d.targets, &targets, made_here)?;
    let mut list = c.actions.clone();
    list.push(AttachedAction {
        def: None,
        action: d.id.clone(),
        by: a.member_id.clone(),
        targets,
    });
    collections::set_actions(conn, &c.id, &list)?;
    journal_setup(conn, j, a, c, &list, "action_attach", &d.id)?;
    super::collections::find(conn, a, &c.id)
}

pub fn detach(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    (ws, coll_id, action): (&str, &str, &str),
    input: DetachInput,
) -> Result<Collection, ApiError> {
    let (a, c) = open(conn, env, caller, ws, coll_id)?;
    check_revision(c.revision, input.revision)?;
    if !c.actions.iter().any(|x| x.action == action) {
        return Err(ApiError::not_found("action"));
    }
    let list: Vec<AttachedAction> = c
        .actions
        .iter()
        .filter(|x| x.action != action)
        .cloned()
        .collect();
    collections::set_actions(conn, &c.id, &list)?;
    journal_setup(conn, j, &a, &c, &list, "action_detach", action)?;
    super::collections::find(conn, &a, &c.id)
}
