//! Running an action (docs/023), as one command of the member who pressed: the action's
//! permission, the edit lock and the revision of its record, its dialog's fields, then its
//! steps, each checked with the member's own rights, all in one transaction. And which
//! actions a record or a table has now, with the reasons one cannot run.

use std::collections::HashMap;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value as Json};

use super::access::{self, Need};
use super::records::{find, on, writable};
use super::step_checks::conditions;
use super::values::{self, check_links, Target};
use super::{check_revision, Caller, Env, Journal};
use crate::db::records::Record;
use crate::db::{members, record_list};
use crate::error::ApiError;
use crate::locks::Kind;
use crate::process::action::{ActionDef, On, SELF_TARGET};
use crate::process::rule::Value;
use crate::process::rule::{Action, Context};
use crate::process::values::login_key;
use crate::rules::run::Trigger;
use crate::rules::steps::{perform, Scope};

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct RunInput {
    /// The fields of the dialog.
    #[serde(default)]
    pub input: Map<String, Json>,
    /// For an action over a record: the revision the member saw.
    pub revision: Option<i64>,
}

/// An action of a collection as `GET /collections/{id}/actions` shows it.
#[derive(Serialize)]
pub struct Available {
    pub action: String,
    pub on: On,
    pub allowed: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reasons: Vec<Json>,
}

/// Why the record does not meet the action: empty fields it needs, conditions it fails.
fn blockers(
    conn: &Connection,
    t: &Target,
    r: &Record,
    d: &ActionDef,
) -> Result<Vec<Json>, ApiError> {
    let mut out: Vec<Json> = d
        .needs
        .iter()
        .filter(|f| r.fields.get(*f).is_none_or(Json::is_null))
        .map(|f| json!({ "reason": "needs", "field": f }))
        .collect();
    if !d.filters.is_empty()
        && !record_list::matches(conn, &t.schema, &r.id, &conditions(t, &d.filters)?)?
    {
        out.push(json!({ "reason": "conditions" }));
    }
    Ok(out)
}

/// The actions of a collection, and for `record` whether each can run on it now.
pub fn available(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    coll_id: &str,
    record: Option<&str>,
) -> Result<Vec<Available>, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    let c = super::collections::find(conn, &a, coll_id)?;
    let rec = match record {
        Some(id) => {
            let (t, r) = find(conn, &env.reg, &a, id)?;
            if t.coll.id != c.id {
                return Err(ApiError::not_found("record"));
            }
            Some((t, r))
        }
        None => None,
    };
    let mut out = Vec::new();
    for x in &c.actions {
        let Some(d) = crate::packages::own_logic::action_of(&env.reg, x) else {
            continue;
        };
        let mut reasons = Vec::new();
        if !a.can(&d.atom(), &crate::access::Scope::Collection(c.id.clone())) {
            reasons.push(json!({ "reason": "no_permission", "permission": d.atom() }));
        }
        if let (On::Record, Some((t, r))) = (d.on, &rec) {
            reasons.extend(blockers(conn, t, r, d)?);
        }
        out.push(Available {
            action: d.id.clone(),
            on: d.on,
            allowed: reasons.is_empty(),
            reasons,
        });
    }
    Ok(out)
}

/// The dialog's values, checked like a record's: canonical, required, links that exist.
fn dialog(
    conn: &Connection,
    env: &Env,
    ws: &str,
    d: &ActionDef,
    sent: &Map<String, Json>,
) -> Result<Map<String, Json>, ApiError> {
    let fields = d.input_fields();
    if let Some(k) = sent.keys().find(|k| fields.get(k).is_none()) {
        return Err(ApiError::invalid("unknown_field", "no such field").field(format!("input.{k}")));
    }
    let mut out = Map::new();
    for f in &fields.list {
        let name = format!("input.{}", f.id());
        let v = f
            .canonical(sent.get(f.id()).unwrap_or(&Json::Null))
            .map_err(|e| ApiError::invalid(e.code, e.message).field(name.clone()))?;
        if v.is_null() && f.def.required {
            return Err(ApiError::invalid("required", "a value is required").field(name));
        }
        check_links(conn, &env.reg, ws, f, &v, &name)?;
        out.insert(f.id().to_string(), v);
    }
    Ok(out)
}

/// What an action runs on: one record, or a collection.
pub enum Over<'a> {
    Record(&'a str),
    Collection(&'a str),
}

#[derive(Serialize)]
pub struct Ran {
    pub action: String,
    /// How many journal entries its steps wrote.
    pub changes: usize,
}

pub fn run(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws: &str,
    (over, action): (Over, &str),
    input: RunInput,
) -> Result<Ran, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    let (t, rec) = match over {
        Over::Record(id) => {
            let (t, r) = find(conn, &env.reg, &a, id)?;
            (t, Some(r))
        }
        Over::Collection(id) => {
            a.find_collection(id)?;
            (values::load(conn, &env.reg, ws, id)?, None)
        }
    };
    let attached = t
        .coll
        .actions
        .iter()
        .find(|x| x.action == action)
        .ok_or_else(|| ApiError::not_found("action"))?;
    let d = crate::packages::own_logic::action_of(&env.reg, attached)
        .ok_or_else(|| ApiError::invalid("unknown_action", "no such action").field("action"))?;
    let wants_record = d.on == On::Record;
    if wants_record != rec.is_some() {
        return Err(ApiError::invalid(
            "wrong_target",
            if wants_record {
                "This action runs on a record: POST /records/{id}/actions/{action}."
            } else {
                "This action runs on a table: POST /collections/{id}/actions/{action}."
            },
        ));
    }
    a.require(&d.atom(), &on(&t))?;
    writable(&t)?;
    if let Some(r) = &rec {
        super::locks::check(env, &a, Kind::Record, &r.id)?;
        if r.deleted_at.is_some() {
            return Err(ApiError::conflict(
                "deleted",
                "The record is deleted; restore it first.",
            ));
        }
        if let Some(rev) = input.revision {
            check_revision(r.revision, rev)?;
        }
        let reasons = blockers(conn, &t, r, d)?;
        if !reasons.is_empty() {
            return Err(ApiError::invalid(
                "action_blocked",
                "The record does not meet what this action needs.",
            )
            .details(json!({ "reasons": reasons })));
        }
    }
    let input = dialog(conn, env, ws, d, &input.input)?;
    let mut targets = attached.targets.clone();
    targets.insert(SELF_TARGET.to_string(), t.coll.id.clone());
    let trigger = rec.as_ref().map(|r| Trigger {
        id: r.id.clone(),
        fields: r.fields.clone(),
    });
    let members = members_by_login(conn, ws, d, j.now, trigger.as_ref())?;
    let cx = Context {
        members: members.as_ref(),
        now: j.now,
        tz: caller.user.timezone.parse().unwrap_or(chrono_tz::UTC),
        record_id: trigger.as_ref().map(|r| r.id.as_str()),
        record: trigger.as_ref().map(|r| &r.fields),
        input: Some(&input),
        me: Some(&a.member_id),
    };
    let scope = Scope {
        ws,
        targets: &targets,
        record: trigger.as_ref(),
        input: Some(&input),
    };
    j.set_tag(json!({ "action": d.id }));
    let before = j.seqs().len();
    perform(conn, j, env, caller, &scope, &d.steps, &cx)?;
    Ok(Ran {
        action: d.id.clone(),
        changes: j.seqs().len() - before,
    })
}

/// Record fields the steps read a member's login from (`@member.<field>`).
fn login_fields(d: &ActionDef) -> Vec<&str> {
    let values = d.steps.iter().flat_map(|s| match s {
        Action::Create { fields, .. } | Action::Update { fields, .. } => fields.values().collect(),
        Action::Transition { .. } => Vec::new(),
    });
    values
        .filter_map(|v| match v {
            Value::Member(f) => Some(f.as_str()),
            _ => None,
        })
        .collect()
}

/// Active members by login and by ID, when the steps look one up; each login the record
/// names must be one of them, or nothing is done.
fn members_by_login(
    conn: &Connection,
    ws: &str,
    d: &ActionDef,
    now: i64,
    rec: Option<&Trigger>,
) -> Result<Option<HashMap<String, String>>, ApiError> {
    let fields = login_fields(d);
    if fields.is_empty() {
        return Ok(None);
    }
    let mut map = HashMap::new();
    for m in members::list(conn, ws, now)?
        .into_iter()
        .filter(|m| m.is("active"))
    {
        map.insert(m.user.username.to_lowercase(), m.id.clone());
        map.insert(m.user.public_id.to_lowercase(), m.id);
    }
    for f in fields {
        let login = rec.and_then(|r| r.fields.get(f)).unwrap_or(&Json::Null);
        if !map.contains_key(&login_key(login)) {
            return Err(ApiError::invalid(
                "member_not_found",
                "No active member of the workspace has this abuzhuma login or ID.",
            )
            .field(f));
        }
    }
    Ok(Some(map))
}
