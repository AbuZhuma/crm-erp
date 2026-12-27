//! Rules turned on in sections (docs/021): on, off, other targets or time zone. Each is a
//! change of the section's setup: `section.configure`, the builder's lock, the journal.
//! A rule acts as the member who turned it on last, with that member's rights.

use rusqlite::Connection;
use serde::Deserialize;
use serde_json::json;
use std::collections::BTreeMap;

use super::access::{self, Access, Need};
use super::{check_revision, Caller, Entry, Env, Journal};
use crate::access::atoms::SECTION_CONFIGURE;
use crate::access::Scope;
use crate::db::jobs;
use crate::db::rules::{self as db_rules, RuleRow, Run};
use crate::db::{collections, new_id, sections};
use crate::error::ApiError;
use crate::locks::Kind;
use crate::packages::Registry;
use crate::process::rule::{Rule, RuleTarget};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnableInput {
    pub rule: String,
    /// Target key → collection ID, any section of the workspace.
    pub targets: BTreeMap<String, String>,
    /// IANA name; the caller's own by default.
    pub timezone: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateInput {
    pub revision: i64,
    pub enabled: Option<bool>,
    pub targets: Option<BTreeMap<String, String>>,
    pub timezone: Option<String>,
    /// A new definition of an own rule (docs/058), as its file without `id` and `targets`.
    pub rule: Option<serde_json::Value>,
}

pub(super) fn timezone(raw: &str) -> Result<String, ApiError> {
    raw.parse::<chrono_tz::Tz>()
        .map(|tz| tz.name().to_string())
        .map_err(|_| {
            ApiError::invalid("invalid_timezone", "an IANA time zone, like Asia/Bishkek")
                .field("timezone")
        })
}

fn package_rule<'a>(reg: &'a Registry, id: &str) -> Result<&'a Rule, ApiError> {
    reg.rules
        .get(id)
        .ok_or_else(|| ApiError::invalid("unknown_rule", "no such rule").field("rule"))
}

/// Every target bound, each to a live collection the member sees and that fits it. Also
/// for the targets of actions (docs/023).
pub(super) fn check_targets(
    conn: &Connection,
    reg: &Registry,
    a: &Access,
    wanted: &[RuleTarget],
    targets: &BTreeMap<String, String>,
    made_here: bool,
) -> Result<(), ApiError> {
    let keys: Vec<&String> = wanted.iter().map(|t| &t.key).collect();
    if targets.len() != keys.len() || !keys.iter().all(|k| targets.contains_key(*k)) {
        return Err(ApiError::invalid(
            "targets_mismatch",
            format!(
                "bind each target: {}",
                wanted
                    .iter()
                    .map(|t| t.key.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        )
        .field("targets"));
    }
    for t in wanted {
        let id = &targets[&t.key];
        let field = format!("targets.{}", t.key);
        // Collections a template has just made are the caller's own setup.
        if !made_here {
            a.find_collection(id).map_err(|e| e.field(field.clone()))?;
        }
        let c = collections::get(conn, &a.ws.id, id)?
            .filter(|c| c.archived_at.is_none())
            .ok_or_else(|| ApiError::not_found("collection").field(field.clone()))?;
        if !reg.fits_collection(&c, &t.requires) {
            return Err(ApiError::invalid(
                "target_does_not_fit",
                format!(
                    "`{}` needs `{}`; this collection is `{}`",
                    t.key, t.requires, c.schema_id
                ),
            )
            .field(field));
        }
    }
    Ok(())
}

fn shown(row: &RuleRow) -> serde_json::Value {
    let mut v = json!({ "enabled": row.enabled, "targets": row.targets, "timezone": row.timezone, "enabled_by": row.enabled_by });
    if let Some(d) = &row.def {
        v["file"] = d.file.clone();
    }
    v
}

pub(super) fn journal(
    conn: &Connection,
    j: &mut Journal,
    a: &Access,
    op: &'static str,
    before: Option<&RuleRow>,
    after: &RuleRow,
) -> Result<(), ApiError> {
    let entry = Entry {
        entity: "rule",
        entity_id: &after.id,
        collection_id: None,
        op,
        before: before.map(shown),
        after: Some(shown(after)),
    };
    j.record_with(
        conn,
        &a.ws.id,
        &a.member_id,
        entry,
        Some(json!({ "rule": after.rule, "section": after.section_id })),
    )?;
    Ok(())
}

/// Turn a rule on in a section, without checking rights: the caller did (templates do so
/// inside their own command, `made_here`). Targets are checked here.
pub(super) fn enable_checked(
    conn: &Connection,
    j: &mut Journal,
    reg: &Registry,
    a: &Access,
    section: &str,
    input: EnableInput,
    (default_tz, made_here): (&str, bool),
) -> Result<RuleRow, ApiError> {
    let rule = package_rule(reg, &input.rule)?;
    if db_rules::find(conn, section, &rule.id)?.is_some() {
        return Err(ApiError::conflict(
            "rule_exists",
            "This rule is already in the section; change it instead.",
        ));
    }
    check_targets(conn, reg, a, &rule.targets, &input.targets, made_here)?;
    let tz = timezone(input.timezone.as_deref().unwrap_or(default_tz))?;
    let (_, last) = db_rules::marks(conn, &a.ws.id)?;
    let row = RuleRow {
        def: None,
        id: new_id(),
        workspace_id: a.ws.id.clone(),
        section_id: section.to_string(),
        rule: rule.id.clone(),
        targets: input.targets,
        timezone: tz,
        enabled: true,
        enabled_by: a.member_id.clone(),
        enabled_at: j.now,
        start_seq: last,
        stopped: None,
        revision: 1,
        created_at: j.now,
    };
    db_rules::insert(conn, &row)?;
    super::timers::plan_schedule(conn, reg, &row, j.now)?;
    journal(conn, j, a, "rule_enable", None, &row)?;
    Ok(row)
}

/// The section, for a member who sets it up.
pub(super) fn open_section(
    conn: &Connection,
    env: &Env,
    a: &Access,
    id: &str,
) -> Result<(), ApiError> {
    let s = sections::get(conn, &a.ws.id, id)?
        .filter(|_| a.sees_section(id))
        .ok_or_else(|| ApiError::not_found("section"))?;
    a.require(SECTION_CONFIGURE, &Scope::Section(s.id.clone()))?;
    super::locks::check(env, a, Kind::Section, &s.id)?;
    if s.archived_at.is_some() {
        return Err(ApiError::conflict(
            "archived",
            "The section is archived; restore it first.",
        ));
    }
    Ok(())
}

pub fn enable(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    (ws, section): (&str, &str),
    input: EnableInput,
) -> Result<RuleRow, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    open_section(conn, env, &a, section)?;
    enable_checked(
        conn,
        j,
        &env.reg,
        &a,
        section,
        input,
        (&caller.user.timezone, false),
    )
}

pub(super) fn find(conn: &Connection, a: &Access, id: &str) -> Result<RuleRow, ApiError> {
    db_rules::get(conn, id)?
        .filter(|r| r.workspace_id == a.ws.id && a.sees_section(&r.section_id))
        .ok_or_else(|| ApiError::not_found("rule"))
}

/// On, off, other targets, another time zone. Whoever changes a rule that is on takes it
/// over: from now on it acts as them, so no one steers it with another member's rights.
pub fn update(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    (ws, id): (&str, &str),
    input: UpdateInput,
) -> Result<RuleRow, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    let old = find(conn, &a, id)?;
    open_section(conn, env, &a, &old.section_id)?;
    check_revision(old.revision, input.revision)?;
    let mut row = old.clone();
    if old.def.is_some() {
        if input.rule.is_some() || input.targets.is_some() {
            let targets = input.targets.unwrap_or_else(|| old.targets.clone());
            let def = super::own_logic::redefine_rule(conn, env, &old, input.rule, &targets)?;
            let wanted = def.get().map(|r| r.targets.clone()).unwrap_or_default();
            check_targets(conn, &env.reg, &a, &wanted, &targets, false)?;
            row.targets = targets;
            row.def = Some(def);
        }
    } else {
        if input.rule.is_some() {
            return Err(ApiError::invalid(
                "package_rule",
                "A rule of a package is defined in its package; only its tables change.",
            )
            .field("rule"));
        }
        let rule = package_rule(&env.reg, &old.rule)?;
        if let Some(targets) = input.targets {
            check_targets(conn, &env.reg, &a, &rule.targets, &targets, false)?;
            row.targets = targets;
        }
    }
    if let Some(tz) = &input.timezone {
        row.timezone = timezone(tz)?;
    }
    row.enabled = input.enabled.unwrap_or(old.enabled);
    if row.enabled {
        if !old.enabled {
            // Changes made while it was off are not its business.
            row.start_seq = db_rules::marks(conn, &a.ws.id)?.1;
            row.enabled_at = j.now;
        }
        row.enabled_by = a.member_id.clone();
        row.stopped = None;
    }
    if row.targets == old.targets
        && row.timezone == old.timezone
        && row.enabled == old.enabled
        && row.enabled_by == old.enabled_by
        && row.def == old.def
    {
        return Ok(old);
    }
    db_rules::save(conn, &row)?;
    if !row.enabled {
        jobs::remove_prefix(conn, &format!("retry:{}:", row.id))?;
    }
    super::timers::plan_schedule(conn, &env.reg, &row, j.now)?;
    let op = match (old.enabled, row.enabled) {
        (false, true) => "rule_enable",
        (true, false) => "rule_disable",
        _ => "rule_update",
    };
    journal(conn, j, &a, op, Some(&old), &row)?;
    db_rules::get(conn, id)?.ok_or_else(|| ApiError::not_found("rule"))
}

/// Rules of the sections the member sees.
pub fn list(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
) -> Result<Vec<RuleRow>, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    Ok(db_rules::list(conn, ws)?
        .into_iter()
        .filter(|r| a.sees_section(&r.section_id))
        .collect())
}

/// The last runs of a rule, newest first.
pub fn runs(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    (ws, id): (&str, &str),
) -> Result<Vec<Run>, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    let row = find(conn, &a, id)?;
    Ok(db_rules::runs(conn, &row.id)?)
}
