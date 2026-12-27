//! Own processes, actions and rules (docs/058), made in a workspace from the details of
//! the core. Each is sent as the JSON of a package file without `id` and `requires`
//! (the server gives them, and the targets' `requires` from the tables they are bound
//! to), read and checked like a file, and kept with what it is attached to. A change
//! that would break another own detail is refused: the same checks run again on what the
//! workspace is about to be.

use rusqlite::Connection;
use serde_json::{json, Map, Value as Json};
use std::collections::BTreeMap;
use std::sync::Arc;

mod actions;
mod processes;
mod rules;

pub use actions::{create as create_action, update as update_action, ActionInput};
pub(super) use processes::detach_check;
pub use processes::{create as create_process, update as update_process, ProcessInput};
pub(super) use rules::redefine as redefine_rule;
pub use rules::{create as create_rule, delete as delete_rule, RuleInput};

use crate::db::collections::{self, Collection};
use crate::db::rules as db_rules;
use crate::error::ApiError;
use crate::packages::own_logic::Workspace;
use crate::packages::{Registry, Schema};

/// The definition does not read or does not fit: every problem, one per line.
pub(super) fn invalid(problems: Vec<String>) -> ApiError {
    ApiError::invalid("invalid_definition", problems.join("\n"))
        .details(json!({ "problems": problems }))
}

/// The file as sent, with what the server gives it.
pub(super) fn file_with(file: Json, given: &[(&str, Json)]) -> Result<Json, ApiError> {
    let Json::Object(mut map) = file else {
        return Err(invalid(vec!["the definition is a JSON object".into()]));
    };
    for (k, v) in given {
        map.insert((*k).to_string(), v.clone());
    }
    Ok(Json::Object(map))
}

/// `targets` of a rule or action file: each key with the schema of the table it is
/// bound to. A table that is not there is reported by the target check later.
pub(super) fn targets_file(all: &[Collection], bound: &BTreeMap<String, String>) -> Json {
    let list: Vec<Json> = bound
        .iter()
        .map(|(key, id)| {
            let schema = all
                .iter()
                .find(|c| &c.id == id)
                .map(|c| c.schema_id.clone());
            json!({ "key": key, "requires": [schema.unwrap_or_default()] })
        })
        .collect();
    Json::Array(list)
}

/// Own details of the workspace that `world` breaks, each as "title: problem". `skip`:
/// the detail being changed, checked by its caller.
pub(super) fn broken(
    world: &Workspace,
    all: &[Collection],
    rules: &[db_rules::RuleRow],
    skip: &str,
) -> Vec<String> {
    use crate::packages::checks::{action_def_problems, process_problems, rule_problems};
    use crate::packages::World;
    let mut out = Vec::new();
    let mut note = |title: &crate::fields::I18n, problems: Vec<String>| {
        if let Some(first) = problems.into_iter().next() {
            out.push(format!("{}: {first}", title.ru));
        }
    };
    for c in all.iter().filter(|c| c.archived_at.is_none()) {
        for a in c
            .processes
            .iter()
            .filter(|a| a.def.is_some() && a.process != skip)
        {
            if let Some(p) = world.process(&a.process) {
                note(&p.title, process_problems(world, p));
            }
        }
        for x in c.actions.iter().filter(|x| x.action != skip) {
            if let Some(d) = x.def.as_ref().and_then(|d| d.get()) {
                note(&d.title, action_def_problems(world, d));
            }
        }
    }
    for r in rules.iter().filter(|r| r.id != skip) {
        if let Some(rule) = r.def.as_ref().and_then(|d| d.get()) {
            note(&rule.title, rule_problems(world, rule));
        }
    }
    out
}

fn in_use(code: &'static str, list: Vec<String>) -> ApiError {
    ApiError::conflict(
        code,
        format!(
            "Own processes, actions or rules use it: {}",
            list.join("; ")
        ),
    )
    .details(json!({ "used_by": list }))
}

/// An own table is about to take the shape `schema`: no own process, action or rule may
/// break by it (a field they name, an option that is a state).
pub(super) fn check_structure(
    conn: &Connection,
    reg: &Registry,
    ws: &str,
    schema: Arc<Schema>,
) -> Result<(), ApiError> {
    let all = collections::list(conn, ws)?;
    let rules = db_rules::list(conn, ws)?;
    let world = Workspace::new(reg, &all).with_schema(schema);
    let list = broken(&world, &all, &rules, "");
    if list.is_empty() {
        Ok(())
    } else {
        Err(in_use("field_in_use", list))
    }
}

/// What is wrong with the own details of a workspace as it stands: a loaded copy
/// (docs/046) is checked so before it is kept.
pub(super) fn problems(
    conn: &Connection,
    reg: &Registry,
    ws: &str,
) -> Result<Vec<String>, ApiError> {
    let all = collections::list(conn, ws)?;
    let rules = db_rules::list(conn, ws)?;
    Ok(broken(&Workspace::new(reg, &all), &all, &rules, ""))
}

/// The journal shows an own detail by its file.
pub(super) fn shown(file: &Json) -> Json {
    let mut m = Map::new();
    m.insert("file".into(), file.clone());
    Json::Object(m)
}
