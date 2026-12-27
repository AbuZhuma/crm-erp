//! Own rules (docs/058): made in a section, the definition kept in the rule's row. On,
//! off, time zone and the member it acts as work as for package rules (`rules.rs`); an
//! own rule can also take a new definition and be deleted.

use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Value as Json};
use std::collections::BTreeMap;

use super::{file_with, invalid, targets_file};
use crate::commands::access::{self, Need};
use crate::commands::rules::{check_targets, find, journal, open_section, timezone};
use crate::commands::{Caller, Entry, Env, Journal};
use crate::db::collections::{self, Collection};
use crate::db::rules::{self as db_rules, RuleRow};
use crate::db::{jobs, new_id as row_id};
use crate::error::ApiError;
use crate::packages::checks::rule_problems;
use crate::packages::own_logic::{new_id, OwnDef, Workspace, RULE_PREFIX};
use crate::process::rule::Rule;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleInput {
    /// A rule file as JSON, without `id` and `targets`.
    pub rule: Json,
    /// Target key → collection ID, any section of the workspace.
    pub targets: BTreeMap<String, String>,
    /// IANA name; the caller's own by default.
    pub timezone: Option<String>,
}

/// Read the file bound to `targets` and check it against the workspace.
fn read(
    env: &Env,
    all: &[Collection],
    id: &str,
    file: Json,
    targets: &BTreeMap<String, String>,
) -> Result<OwnDef<Rule>, ApiError> {
    let file = file_with(
        file,
        &[("id", json!(id)), ("targets", targets_file(all, targets))],
    )?;
    let def = OwnDef::<Rule>::read(file).map_err(|m| invalid(vec![m]))?;
    let r = def
        .get()
        .ok_or_else(|| invalid(vec!["does not read".into()]))?;
    let problems = rule_problems(&Workspace::new(&env.reg, all), r);
    if !problems.is_empty() {
        return Err(invalid(problems));
    }
    Ok(def)
}

pub fn create(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    (ws, section): (&str, &str),
    input: RuleInput,
) -> Result<RuleRow, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    open_section(conn, env, &a, section)?;
    let all = collections::list(conn, &a.ws.id)?;
    let id = new_id(RULE_PREFIX);
    let def = read(env, &all, &id, input.rule, &input.targets)?;
    let r = def
        .get()
        .ok_or_else(|| invalid(vec!["does not read".into()]))?;
    check_targets(conn, &env.reg, &a, &r.targets, &input.targets, false)?;
    let tz = timezone(input.timezone.as_deref().unwrap_or(&caller.user.timezone))?;
    let (_, last) = db_rules::marks(conn, &a.ws.id)?;
    let row = RuleRow {
        id: row_id(),
        workspace_id: a.ws.id.clone(),
        section_id: section.to_string(),
        rule: id,
        targets: input.targets,
        timezone: tz,
        enabled: true,
        enabled_by: a.member_id.clone(),
        enabled_at: j.now,
        start_seq: last,
        stopped: None,
        revision: 1,
        created_at: j.now,
        def: Some(def),
    };
    db_rules::insert(conn, &row)?;
    crate::commands::timers::plan_schedule(conn, &env.reg, &row, j.now)?;
    journal(conn, j, &a, "rule_create", None, &row)?;
    Ok(row)
}

/// The definition of an own rule after a change: a new file, other tables, or both.
pub(in crate::commands) fn redefine(
    conn: &Connection,
    env: &Env,
    row: &RuleRow,
    file: Option<Json>,
    targets: &BTreeMap<String, String>,
) -> Result<OwnDef<Rule>, ApiError> {
    let old = row.def.as_ref().ok_or_else(|| {
        ApiError::invalid(
            "package_rule",
            "A rule of a package is defined in its package; only its tables change.",
        )
        .field("rule")
    })?;
    let all = collections::list(conn, &row.workspace_id)?;
    read(
        env,
        &all,
        &row.rule,
        file.unwrap_or_else(|| old.file.clone()),
        targets,
    )
}

/// An own rule goes with its runs and its place in the queue. A rule of a package is
/// turned off instead: the section keeps it.
pub fn delete(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    (ws, id): (&str, &str),
    revision: i64,
) -> Result<Json, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    let row = find(conn, &a, id)?;
    crate::commands::check_revision(row.revision, revision)?;
    open_section(conn, env, &a, &row.section_id)?;
    if row.def.is_none() {
        return Err(ApiError::conflict(
            "package_rule",
            "A rule of a package is turned off, not deleted.",
        ));
    }
    db_rules::delete(conn, &row.id)?;
    jobs::remove(conn, &format!("schedule:{}", row.id))?;
    jobs::remove_prefix(conn, &format!("retry:{}:", row.id))?;
    let entry = Entry {
        entity: "rule",
        entity_id: &row.id,
        collection_id: None,
        op: "rule_delete",
        before: row.def.as_ref().map(|d| super::shown(&d.file)),
        after: None,
    };
    let meta = json!({ "rule": row.rule, "section": row.section_id });
    j.record_with(conn, &a.ws.id, &a.member_id, entry, Some(meta))?;
    Ok(json!({ "id": row.id, "deleted": true }))
}
