//! Which steps a record can take now (docs/021), and why not: its state, the fields a
//! step needs, the step's conditions; the `GET /records/{id}/transitions` adds rights,
//! the trash and the edit lock.

use rusqlite::Connection;
use serde::Serialize;
use serde_json::{json, Value as Json};

use super::access::{self, Need};
use super::records::{find, on};
use super::states::{leading, state_of};
use super::values::Target;
use super::{Caller, Env};
use crate::db::record_list::{self, Filter, Target as Column};
use crate::db::records::Record;
use crate::error::ApiError;
use crate::fields::Op;
use crate::locks::Kind;
use crate::process::{Process, Transition};

/// A step as the `GET` shows it: whether it can be taken now, and if not, why.
#[derive(Serialize)]
pub struct Available {
    pub process: String,
    pub transition: String,
    pub to: String,
    pub allowed: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reasons: Vec<Json>,
}

/// View filters (a step's `when`, a rule's `where`) as list filters over the schema table.
pub fn conditions(t: &Target, filters: &[crate::views::Filter]) -> Result<Vec<Filter>, ApiError> {
    filters
        .iter()
        .map(|w| {
            let field = t
                .schema
                .field(&w.field)
                .ok_or_else(|| anyhow::anyhow!("when: no field {}", w.field))?;
            let op = Op::parse(&w.op).ok_or_else(|| anyhow::anyhow!("when: op {}", w.op))?;
            let value = match &w.value {
                Some(raw) if op.takes_value() => Some(
                    field
                        .ty
                        .filter(raw)
                        .map_err(|e| anyhow::anyhow!("when: {}", e.message))?,
                ),
                _ => None,
            };
            Ok(Filter {
                target: Column::Column(field.column_names().remove(0)),
                op,
                value,
            })
        })
        .collect()
}

/// Why the record cannot take the step, besides rights: its state, empty fields it
/// needs, conditions it does not meet. Empty: it can.
pub(super) fn blockers(
    conn: &Connection,
    t: &Target,
    r: &Record,
    p: &Process,
    step: &Transition,
) -> Result<Vec<Json>, ApiError> {
    let state = state_of(p, r);
    if !state.is_some_and(|s| step.from.iter().any(|f| f == s)) {
        return Ok(vec![json!({ "reason": "wrong_state", "state": state })]);
    }
    let mut out: Vec<Json> = step
        .needs
        .iter()
        .filter(|f| r.fields.get(*f).is_none_or(Json::is_null))
        .map(|f| json!({ "reason": "needs", "field": f }))
        .collect();
    if !step.when.is_empty()
        && !record_list::matches(conn, &t.schema, &r.id, &conditions(t, &step.when)?)?
    {
        out.push(json!({ "reason": "when" }));
    }
    Ok(out)
}

/// The steps people may take on the record now, each with why not.
pub fn available(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    (ws, id): (&str, &str),
) -> Result<Vec<Available>, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    let (t, r) = find(conn, &env.reg, &a, id)?;
    let held_by_other = env
        .locks
        .find(&a.ws.id, Kind::Record, id, crate::db::now_ms())
        .is_some_and(|l| l.holder != a.member_id);
    let mut out = Vec::new();
    for p in leading(&env.reg, &t) {
        for step in p.transitions.iter().filter(|s| !s.is_timed()) {
            let mut reasons = blockers(conn, &t, &r, p, step)?;
            if caller.read_only || !a.can(&p.atom(&step.id), &on(&t)) {
                reasons.insert(
                    0,
                    json!({ "reason": "no_permission", "permission": p.atom(&step.id) }),
                );
            }
            if r.deleted_at.is_some() {
                reasons.push(json!({ "reason": "deleted" }));
            }
            if held_by_other {
                reasons.push(json!({ "reason": "locked" }));
            }
            out.push(Available {
                process: p.id.clone(),
                transition: step.id.clone(),
                to: step.to.clone(),
                allowed: reasons.is_empty(),
                reasons,
            });
        }
    }
    Ok(out)
}
