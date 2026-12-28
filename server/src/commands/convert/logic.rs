//! Package processes, actions and rules a workspace uses become its own (docs/076): the
//! same file, with an own ID and the names of the workspace's own tables, read by the
//! same code. Records keep their states; timed steps, grants and roles follow the new IDs.

use rusqlite::Connection;
use serde_json::{json, Value as Json};

use super::plan::{cannot, Plan};
use crate::db::collections::{Attached, AttachedAction, Collection};
use crate::db::rules::RuleRow;
use crate::db::{convert as sql, roles as db_roles};
use crate::error::ApiError;
use crate::packages::own_logic::{new_id, FromFile, OwnDef, RULE_PREFIX};

/// The file of a package detail with what the server gives an own one.
fn file_of(plan: &Plan, id: &str, from: &Collection, colls: &[&str]) -> Result<Json, ApiError> {
    let mut file = plan
        .reg
        .files
        .get(id)
        .cloned()
        .ok_or_else(|| cannot(format!("no file of `{id}` in this server")))?;
    plan.rename(&mut file, from, colls)?;
    Ok(file)
}

fn read<T: FromFile>(file: Json, what: &str) -> Result<OwnDef<T>, ApiError> {
    OwnDef::read(file).map_err(|m| cannot(format!("{what}: {m}")))
}

fn set(file: &mut Json, key: &str, value: Json) {
    if let Json::Object(m) = file {
        m.insert(key.to_string(), value);
    }
}

/// The processes leading the table, each package one as its own.
pub(super) fn processes(
    plan: &Plan,
    c: &Collection,
    schema: &str,
) -> Result<Vec<Attached>, ApiError> {
    c.processes
        .iter()
        .map(|p| {
            if p.def.is_some() {
                return Ok(p.clone());
            }
            let id = plan.processes[&(c.id.clone(), p.process.clone())].clone();
            let mut file = file_of(plan, &p.process, c, &[&c.id])?;
            set(&mut file, "id", json!(id));
            set(&mut file, "requires", json!([schema]));
            let def = read(file, &format!("process `{}`", p.process))?;
            Ok(Attached {
                process: id,
                by: p.by.clone(),
                def: Some(def),
            })
        })
        .collect()
}

/// The actions whose buttons the table has, each package one as its own.
pub(super) fn actions(
    plan: &Plan,
    c: &Collection,
    schema: &str,
) -> Result<Vec<AttachedAction>, ApiError> {
    c.actions
        .iter()
        .map(|a| {
            if a.def.is_some() {
                return Ok(a.clone());
            }
            let id = plan.actions[&(c.id.clone(), a.action.clone())].clone();
            let colls: Vec<&str> = std::iter::once(c.id.as_str())
                .chain(a.targets.values().map(String::as_str))
                .collect();
            let mut file = file_of(plan, &a.action, c, &colls)?;
            set(&mut file, "id", json!(id));
            set(&mut file, "requires", json!([schema]));
            set(&mut file, "targets", plan.targets_file(&a.targets));
            let def = read(file, &format!("action `{}`", a.action))?;
            Ok(AttachedAction {
                action: id,
                by: a.by.clone(),
                targets: a.targets.clone(),
                def: Some(def),
            })
        })
        .collect()
}

/// A package rule turned on in a section becomes an own rule of that section: its own
/// ID, or `None` when the rule was own already.
pub(super) fn rule(
    conn: &Connection,
    plan: &Plan,
    row: &RuleRow,
) -> Result<Option<String>, ApiError> {
    if row.def.is_some() || !plan.reg.rules.contains_key(&row.rule) {
        return Ok(None);
    }
    let colls: Vec<&str> = row.targets.values().map(String::as_str).collect();
    let Some(from) = colls
        .first()
        .and_then(|id| plan.all.iter().find(|c| c.id == *id))
    else {
        return Err(cannot(format!("rule `{}`: bound to no table", row.rule)));
    };
    let id = new_id(RULE_PREFIX);
    let mut file = file_of(plan, &row.rule, from, &colls)?;
    set(&mut file, "id", json!(id));
    set(&mut file, "targets", plan.targets_file(&row.targets));
    let def: OwnDef<crate::process::rule::Rule> = read(file, &format!("rule `{}`", row.rule))?;
    sql::set_rule(conn, &row.id, &id, &serde_json::to_string(&def)?)?;
    Ok(Some(id))
}

/// Package process and action IDs → own ones, for permission atoms. A detail on several
/// tables has several own IDs.
fn renames(plan: &Plan) -> Vec<(String, String)> {
    let p = plan
        .processes
        .iter()
        .map(|((_, from), to)| (format!("process.{from}"), format!("process.{to}")));
    let a = plan
        .actions
        .iter()
        .map(|((_, from), to)| (format!("action.{from}"), format!("action.{to}")));
    p.chain(a).collect()
}

/// An atom with a renamed detail, or `None` if it names none.
fn renamed(atom: &str, from: &str, to: &str) -> Option<String> {
    let rest = atom.strip_prefix(from)?;
    (rest.is_empty() || rest.starts_with('.')).then(|| format!("{to}{rest}"))
}

/// Every atom a list has, plus the own version of each that names a package detail.
fn with_renames(list: &[String], renames: &[(String, String)]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for atom in list {
        let own: Vec<String> = renames
            .iter()
            .filter_map(|(from, to)| renamed(atom, from, to))
            .collect();
        if own.is_empty() {
            out.push(atom.clone());
        }
        for a in own {
            if !out.contains(&a) {
                out.push(a);
            }
        }
    }
    out
}

/// Grants, roles of the workspace and package roles it gives follow the own IDs. A
/// package role becomes a role of the workspace with the same permissions. The number of
/// package roles made so.
pub(super) fn access(
    conn: &Connection,
    plan: &Plan,
    ws: &str,
    now: i64,
) -> Result<usize, ApiError> {
    let renames = renames(plan);
    for ((coll, from), to) in &plan.processes {
        sql::rename_steps(conn, coll, from, to)?;
    }
    for (from, to) in &renames {
        sql::rename_grants(conn, ws, from, to)?;
    }
    for r in db_roles::list(conn, ws)? {
        let list = with_renames(&r.permissions, &renames);
        if list != r.permissions {
            db_roles::update(conn, &r.id, &r.name, &list)?;
        }
    }
    let mut made = 0;
    for id in sql::package_roles(conn, ws)? {
        let Some(role) = plan.reg.roles.get(&id) else {
            continue;
        };
        let own_id = crate::db::new_id();
        let list = with_renames(&role.permissions, &renames);
        db_roles::insert(conn, &own_id, ws, &role.title.ru, &list, now)?;
        sql::reassign_role(conn, ws, &id, &own_id)?;
        made += 1;
    }
    Ok(made)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_atom_naming_a_package_detail_gets_its_own_version() {
        let renames = vec![
            ("process.r.flow".to_string(), "process.own.p1".to_string()),
            ("process.r.flow".to_string(), "process.own.p2".to_string()),
        ];
        let list = vec![
            "process.r.flow.start".to_string(),
            "process.r.flowing.start".to_string(),
            "record.read".to_string(),
        ];
        assert_eq!(
            with_renames(&list, &renames),
            vec![
                "process.own.p1.start",
                "process.own.p2.start",
                "process.r.flowing.start",
                "record.read"
            ]
        );
    }
}
