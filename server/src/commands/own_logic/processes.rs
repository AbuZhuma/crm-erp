//! Own processes (docs/058): made on an own table, kept with their attachment. The state
//! field stays the one the process was made with; a state that records are in stays.

use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Value as Json};
use std::sync::Arc;

use super::{broken, file_with, in_use, invalid, shown};
use crate::commands::processes::{attach_with, open};
use crate::commands::{check_revision, values, Caller, Entry, Env, Journal};
use crate::db::collections::{self, Attached, Collection};
use crate::db::{own_tables, rules as db_rules};
use crate::error::ApiError;
use crate::packages::checks::process_problems;
use crate::packages::own_logic::{new_id, OwnDef, Workspace, PROCESS_PREFIX};
use crate::process::Process;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProcessInput {
    pub revision: i64,
    /// A process file as JSON, without `id` and `requires`.
    pub process: Json,
}

/// Read the file for this collection and check it against the workspace as it would be.
fn read(
    env: &Env,
    all: &[Collection],
    c: &Collection,
    id: &str,
    file: Json,
) -> Result<(OwnDef<Process>, Arc<Process>), ApiError> {
    let file = file_with(
        file,
        &[("id", json!(id)), ("requires", json!([c.schema_id]))],
    )?;
    let def = OwnDef::<Process>::read(file).map_err(|m| invalid(vec![m]))?;
    let p = def
        .def
        .clone()
        .ok_or_else(|| invalid(vec!["does not read".into()]))?;
    let world = Workspace::new(&env.reg, all).with_process(id, Some(p.clone()));
    let problems = process_problems(&world, &p);
    if !problems.is_empty() {
        return Err(invalid(problems));
    }
    Ok((def, p))
}

fn own_table(c: &Collection) -> Result<(), ApiError> {
    match c.own {
        Some(_) => Ok(()),
        None => Err(ApiError::invalid(
            "not_own_table",
            "An own process leads an own table; a table of a schema takes the processes of its package.",
        )),
    }
}

pub fn create(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    (ws, coll_id): (&str, &str),
    input: ProcessInput,
) -> Result<Collection, ApiError> {
    let (a, c) = open(conn, env, caller, ws, coll_id)?;
    check_revision(c.revision, input.revision)?;
    own_table(&c)?;
    let all = collections::list(conn, &a.ws.id)?;
    let id = new_id(PROCESS_PREFIX);
    let (def, p) = read(env, &all, &c, &id, input.process)?;
    attach_with(conn, j, &env.reg, &a, &c, &p, Some(def))
}

/// A new definition of an own process. Records in a state it no longer has keep it until
/// they are moved: such a change is refused while any record, in the trash too, is there.
pub fn update(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    (ws, coll_id, id): (&str, &str, &str),
    input: ProcessInput,
) -> Result<Collection, ApiError> {
    let (a, c) = open(conn, env, caller, ws, coll_id)?;
    check_revision(c.revision, input.revision)?;
    let old = c
        .processes
        .iter()
        .find(|x| x.process == id && x.def.is_some())
        .ok_or_else(|| ApiError::not_found("process"))?;
    let old_p = old.def.as_ref().and_then(|d| d.get());
    if let Some(op) = old_p {
        if input.process.get("field").and_then(Json::as_str) != Some(op.field.as_str()) {
            return Err(ApiError::invalid(
                "field_fixed",
                format!(
                    "The state stays in `{}`; make a new process for another field.",
                    op.field
                ),
            )
            .field("process.field"));
        }
    }
    let all = collections::list(conn, &a.ws.id)?;
    let (def, p) = read(env, &all, &c, id, input.process)?;
    if let Some(op) = old_p {
        let t = values::load(conn, &env.reg, &a.ws.id, &c.id)?;
        for gone in op.states.iter().filter(|s| p.state(&s.id).is_none()) {
            let n =
                own_tables::with_option(conn, &t.schema.table, &c.id, &p.field, &gone.id, false)?;
            if n > 0 {
                return Err(ApiError::conflict(
                    "state_in_use",
                    format!(
                        "{n} record(s) are in the state `{}`; move them first.",
                        gone.id
                    ),
                )
                .details(json!({ "state": gone.id, "records": n })));
            }
        }
    }
    let rules = db_rules::list(conn, &a.ws.id)?;
    let world = Workspace::new(&env.reg, &all).with_process(id, Some(p.clone()));
    let list = broken(&world, &all, &rules, id);
    if !list.is_empty() {
        return Err(in_use("process_in_use", list));
    }
    let before = shown(&old.def.as_ref().map(|d| d.file.clone()).unwrap_or_default());
    let after = shown(&def.file);
    let processes: Vec<Attached> = c
        .processes
        .iter()
        .map(|x| match x.process == id {
            true => Attached {
                def: Some(def.clone()),
                ..x.clone()
            },
            false => x.clone(),
        })
        .collect();
    collections::set_processes(conn, &c.id, &processes)?;
    let entry = Entry {
        entity: "collection",
        entity_id: &c.id,
        collection_id: Some(&c.id),
        op: "process_update",
        before: Some(before),
        after: Some(after),
    };
    j.record_with(
        conn,
        &a.ws.id,
        &a.member_id,
        entry,
        Some(json!({ "process": id })),
    )?;
    crate::db::access::bump(conn, &a.ws.id)?;
    if old_p.is_none_or(|op| timed_steps(op) != timed_steps(&p)) {
        replan(conn, env, &a.ws.id, &c.id, &p, j.now)?;
    }
    crate::commands::collections::find(conn, &a, &c.id)
}

/// What decides the timed steps: which step leaves which state after how long.
fn timed_steps(p: &Process) -> Vec<(&str, &[String], Option<i64>)> {
    p.transitions
        .iter()
        .filter(|t| t.is_timed())
        .map(|t| (t.id.as_str(), t.from.as_slice(), t.after_ms))
        .collect()
}

/// The timed steps changed: each live record's clock starts again in its state.
fn replan(
    conn: &Connection,
    env: &Env,
    ws: &str,
    coll_id: &str,
    p: &Process,
    now: i64,
) -> Result<(), ApiError> {
    crate::commands::timers::detached(conn, coll_id, &p.id)?;
    let t = values::load(conn, &env.reg, ws, coll_id)?;
    for (record, state) in own_tables::live_texts(conn, &t.schema.table, coll_id, &p.field)? {
        crate::commands::timers::entered(conn, &t, &record, p, &state, now)?;
    }
    Ok(())
}

/// Before an own process goes: no own action or rule may step it.
pub(in crate::commands) fn detach_check(
    conn: &Connection,
    env: &Env,
    ws: &str,
    a: &Attached,
) -> Result<(), ApiError> {
    if a.def.is_none() {
        return Ok(());
    }
    let all = collections::list(conn, ws)?;
    let rules = db_rules::list(conn, ws)?;
    let world = Workspace::new(&env.reg, &all).with_process(&a.process, None);
    let list = broken(&world, &all, &rules, &a.process);
    if list.is_empty() {
        Ok(())
    } else {
        Err(in_use("process_in_use", list))
    }
}
