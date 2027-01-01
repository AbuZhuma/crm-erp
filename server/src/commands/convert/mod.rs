//! A workspace leaves the packages (docs/076). Every table made from a package schema
//! becomes an own table with the same fields, records, processes, actions and rules; page
//! blocks keep what they named from packages; sections forget their templates. Field,
//! record and collection IDs stay, so links, filters, metrics and API keys keep working.
//! All of it is one transaction; a check does it all and rolls back, telling what would
//! change. Nothing left to move: nothing changes.

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::json;

mod blocks;
mod left;
mod logic;
mod plan;
mod tables;

use super::access::{self, Need};
use super::{Caller, Entry, Env, Journal};
use crate::access::atoms::WORKSPACE_CONFIGURE;
use crate::access::Scope;
use crate::db::{self, collections, convert as sql, pages, rules as db_rules};
use crate::error::ApiError;
use crate::packages::Registry;
pub use left::convert_left;
use plan::Plan;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConvertInput {
    /// The workspace's name, typed to confirm.
    pub name: String,
    /// Only tell what would change.
    #[serde(default)]
    pub dry: bool,
}

/// What moved, or would move.
#[derive(Serialize, Default, Debug, PartialEq)]
pub struct Report {
    pub dry: bool,
    pub tables: usize,
    pub records: usize,
    pub pages: usize,
    pub processes: usize,
    pub actions: usize,
    pub rules: usize,
    pub roles: usize,
    pub sections: usize,
}

const CHECK: &str = "convert_check";

pub fn convert(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws: &str,
    input: ConvertInput,
) -> Result<Report, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    a.require(WORKSPACE_CONFIGURE, &Scope::Workspace)?;
    if input.name.trim() != a.ws.name.trim() {
        return Err(
            ApiError::invalid("name_mismatch", "Type the workspace's name to confirm.")
                .field("name"),
        );
    }
    if !input.dry {
        return run(conn, j, &env.reg, &a.ws.id, &a.member_id);
    }
    conn.execute_batch(&format!("SAVEPOINT {CHECK}"))?;
    let mut scratch = Journal::automatic(super::Via::Api, CHECK.into(), j.now, None);
    let out = run(conn, &mut scratch, &env.reg, &a.ws.id, &a.member_id);
    conn.execute_batch(&format!("ROLLBACK TO {CHECK}; RELEASE {CHECK}"))?;
    out.map(|r| Report { dry: true, ..r })
}

/// Move the workspace, acting as `member`; the caller checked who may.
pub fn run(
    conn: &Connection,
    j: &mut Journal,
    reg: &Registry,
    ws: &str,
    member: &str,
) -> Result<Report, ApiError> {
    let all = collections::list(conn, ws)?;
    let plan = Plan::new(reg, &all)?;
    let mut report = Report::default();
    for c in all.iter().filter(|c| plan.moving.contains_key(&c.id)) {
        let schema = &plan.moving[&c.id];
        let own = tables::structure(conn, &plan, c)?;
        let processes = logic::processes(&plan, c, schema)?;
        let actions = logic::actions(&plan, c, schema)?;
        report.records += tables::move_rows(conn, reg, c, schema, &own)?;
        sql::set_structure(
            conn,
            &c.id,
            schema,
            &serde_json::to_string(&own)?,
            &serde_json::to_string(&processes)?,
            &serde_json::to_string(&actions)?,
        )?;
        report.tables += 1;
        report.processes += c.processes.iter().filter(|p| p.def.is_none()).count();
        report.actions += c.actions.iter().filter(|a| a.def.is_none()).count();
        let entry = Entry {
            entity: "collection",
            entity_id: &c.id,
            collection_id: Some(&c.id),
            op: "convert",
            before: Some(tables::before(c)),
            after: Some(json!({ "schema": schema, "own": true })),
        };
        j.record(conn, ws, member, entry)?;
    }
    for row in db_rules::list(conn, ws)? {
        if let Some(id) = logic::rule(conn, &plan, &row)? {
            report.rules += 1;
            let entry = Entry {
                entity: "rule",
                entity_id: &row.id,
                collection_id: None,
                op: "convert",
                before: Some(json!({ "rule": row.rule })),
                after: Some(json!({ "rule": id })),
            };
            j.record(conn, ws, member, entry)?;
        }
    }
    for p in pages::list(conn, ws)? {
        let Some(blocks) = blocks::page(&plan, &p) else {
            continue;
        };
        pages::update(conn, &p.id, &p.name, &blocks)?;
        report.pages += 1;
        let entry = Entry {
            entity: "page",
            entity_id: &p.id,
            collection_id: None,
            op: "convert",
            before: Some(json!({ "blocks": p.blocks })),
            after: Some(json!({ "blocks": blocks })),
        };
        j.record(conn, ws, member, entry)?;
    }
    report.roles = logic::access(conn, &plan, ws, j.now)?;
    report.sections = sql::forget_templates(conn, ws)?;
    if report != Report::default() {
        db::access::bump(conn, ws)?;
        let entry = Entry {
            entity: "workspace",
            entity_id: ws,
            collection_id: None,
            op: "convert",
            before: None,
            after: Some(serde_json::to_value(&report)?),
        };
        j.record(conn, ws, member, entry)?;
    }
    Ok(report)
}
