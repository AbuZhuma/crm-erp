//! Own actions (docs/058): a button made on any table, kept with its attachment. Its
//! targets are bound to tables when it is made; their schemas go into the file.

use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Value as Json};
use std::collections::BTreeMap;

use super::{file_with, invalid, shown, targets_file};
use crate::commands::processes::open;
use crate::commands::rules::check_targets;
use crate::commands::{check_revision, Caller, Entry, Env, Journal};
use crate::db::collections::{self, AttachedAction, Collection};
use crate::error::ApiError;
use crate::packages::checks::action_def_problems;
use crate::packages::own_logic::{new_id, OwnDef, Workspace, ACTION_PREFIX};
use crate::process::action::ActionDef;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionInput {
    pub revision: i64,
    /// An action file as JSON, without `id`, `requires` and `targets`.
    pub action: Json,
    /// Collections for its other targets, by key; `create = "@self"` is the table of
    /// the button itself.
    #[serde(default)]
    pub targets: BTreeMap<String, String>,
}

/// Read the file for this collection, bound to `targets`, and check it.
fn read(
    env: &Env,
    all: &[Collection],
    c: &Collection,
    id: &str,
    input: &ActionInput,
) -> Result<OwnDef<ActionDef>, ApiError> {
    let file = file_with(
        input.action.clone(),
        &[
            ("id", json!(id)),
            ("requires", json!([c.schema_id])),
            ("targets", targets_file(all, &input.targets)),
        ],
    )?;
    let def = OwnDef::<ActionDef>::read(file).map_err(|m| invalid(vec![m]))?;
    let d = def
        .get()
        .ok_or_else(|| invalid(vec!["does not read".into()]))?;
    let problems = action_def_problems(&Workspace::new(&env.reg, all), d);
    if !problems.is_empty() {
        return Err(invalid(problems));
    }
    Ok(def)
}

fn journal(
    conn: &Connection,
    j: &mut Journal,
    (a, c): (&crate::commands::access::Access, &Collection),
    op: &'static str,
    (before, after): (Option<Json>, &Json),
    id: &str,
) -> Result<(), ApiError> {
    let entry = Entry {
        entity: "collection",
        entity_id: &c.id,
        collection_id: Some(&c.id),
        op,
        before,
        after: Some(shown(after)),
    };
    j.record_with(
        conn,
        &a.ws.id,
        &a.member_id,
        entry,
        Some(json!({ "action": id })),
    )?;
    Ok(())
}

pub fn create(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    (ws, coll_id): (&str, &str),
    input: ActionInput,
) -> Result<Collection, ApiError> {
    let (a, c) = open(conn, env, caller, ws, coll_id)?;
    check_revision(c.revision, input.revision)?;
    let all = collections::list(conn, &a.ws.id)?;
    let id = new_id(ACTION_PREFIX);
    let def = read(env, &all, &c, &id, &input)?;
    let d = def
        .get()
        .ok_or_else(|| invalid(vec!["does not read".into()]))?;
    check_targets(conn, &env.reg, &a, &d.targets, &input.targets, false)?;
    let mut list = c.actions.clone();
    list.push(AttachedAction {
        action: id.clone(),
        by: a.member_id.clone(),
        targets: input.targets.clone(),
        def: Some(def.clone()),
    });
    collections::set_actions(conn, &c.id, &list)?;
    journal(conn, j, (&a, &c), "action_create", (None, &def.file), &id)?;
    crate::commands::collections::find(conn, &a, &c.id)
}

/// A new definition or other tables. Who changes it now acts for it, as with rules.
pub fn update(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    (ws, coll_id, id): (&str, &str, &str),
    input: ActionInput,
) -> Result<Collection, ApiError> {
    let (a, c) = open(conn, env, caller, ws, coll_id)?;
    check_revision(c.revision, input.revision)?;
    let old = c
        .actions
        .iter()
        .find(|x| x.action == id && x.def.is_some())
        .ok_or_else(|| ApiError::not_found("action"))?;
    let all = collections::list(conn, &a.ws.id)?;
    let def = read(env, &all, &c, id, &input)?;
    let d = def
        .get()
        .ok_or_else(|| invalid(vec!["does not read".into()]))?;
    check_targets(conn, &env.reg, &a, &d.targets, &input.targets, false)?;
    let before = old.def.as_ref().map(|d| shown(&d.file));
    let actions: Vec<AttachedAction> = c
        .actions
        .iter()
        .map(|x| match x.action == id {
            true => AttachedAction {
                action: id.to_string(),
                by: a.member_id.clone(),
                targets: input.targets.clone(),
                def: Some(def.clone()),
            },
            false => x.clone(),
        })
        .collect();
    collections::set_actions(conn, &c.id, &actions)?;
    journal(conn, j, (&a, &c), "action_update", (before, &def.file), id)?;
    crate::commands::collections::find(conn, &a, &c.id)
}
