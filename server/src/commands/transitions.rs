//! Steps of processes (docs/021): `POST /records/{id}/transitions` takes one; which can
//! be taken now is in `step_checks`. A step is a command like any other: rights,
//! the edit lock, the revision, then its own checks, one journal entry.

use chrono::Utc;
use rusqlite::types::Value as Sql;
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Map, Value as Json};

use super::access::{self, Access, Need};
use super::records::{find, on, reread, shown, writable};
use super::states::leading;
use super::step_checks::blockers;
use super::values::Target;
use super::{check_revision, Caller, Entry, Env, Journal};
use crate::db::records::{self, Record, Update};
use crate::error::ApiError;
use crate::fields::format_datetime;
use crate::locks::Kind;
use crate::process::{Comment, Process, Transition};

const COMMENT_MAX: usize = 2000;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransitionInput {
    pub process: String,
    pub transition: String,
    pub revision: i64,
    #[serde(default)]
    pub comment: Option<String>,
}

fn clean_comment(step: &Transition, raw: Option<String>) -> Result<Option<String>, ApiError> {
    let text = raw.map(|c| c.trim().to_string()).filter(|c| !c.is_empty());
    let bad = |code, m: &str| Err(ApiError::invalid(code, m.to_string()).field("comment"));
    match (step.comment, &text) {
        (Comment::Required, None) => bad("comment_required", "this step needs a comment"),
        (Comment::None, Some(_)) => bad("comment_not_taken", "this step takes no comment"),
        (_, Some(c)) if c.chars().count() > COMMENT_MAX => {
            bad("comment_too_long", "at most 2000 characters")
        }
        _ => Ok(text),
    }
}

/// The process attached to the collection and its step that people take.
fn step_of<'a>(
    env: &'a Env,
    t: &'a Target,
    process: &str,
    step: &str,
) -> Result<(&'a Process, &'a Transition), ApiError> {
    let p = leading(&env.reg, t)
        .into_iter()
        .find(|p| p.id == process)
        .ok_or_else(|| {
            ApiError::invalid(
                "unknown_process",
                "this process does not lead the collection",
            )
            .field("process")
        })?;
    let s = p
        .transition(step)
        .filter(|s| !s.is_timed())
        .ok_or_else(|| {
            ApiError::invalid("unknown_transition", "no such step").field("transition")
        })?;
    Ok((p, s))
}

pub fn take(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    (ws, id): (&str, &str),
    input: TransitionInput,
) -> Result<Record, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    let (t, old) = find(conn, &env.reg, &a, id)?;
    let (p, step) = step_of(env, &t, &input.process, &input.transition)?;
    a.require(&p.atom(&step.id), &on(&t))?;
    super::locks::check(env, &a, Kind::Record, id)?;
    writable(&t)?;
    if old.deleted_at.is_some() {
        return Err(ApiError::conflict(
            "deleted",
            "The record is deleted; restore it first.",
        ));
    }
    check_revision(old.revision, input.revision)?;
    let comment = clean_comment(step, input.comment)?;
    let reasons = blockers(conn, &t, &old, p, step)?;
    if let Some(r) = reasons.first().filter(|r| r["reason"] == "wrong_state") {
        return Err(ApiError::conflict(
            "wrong_state",
            format!(
                "The record is not in a state this step leaves; it is `{}`.",
                r["state"]
            ),
        )
        .details(json!({ "state": r["state"] })));
    }
    if !reasons.is_empty() {
        return Err(ApiError::invalid(
            "transition_blocked",
            "The record does not meet what this step needs.",
        )
        .details(json!({ "reasons": reasons })));
    }
    let tz = caller.user.timezone.parse().unwrap_or(chrono_tz::UTC);
    apply(conn, j, &a, &t, &old, (p, step), comment, tz)?;
    Ok(shown(&a, &t, reread(conn, &t, id)?))
}

/// A timed step when its time comes (docs/021): as the member who attached the process,
/// without the step's permission, which the process file gives. `Ok(false)`: nothing to
/// do any more (the record left the state, is deleted, does not meet the step).
pub fn take_timed(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    (ws, id): (&str, &str),
    (process, transition, state): (&str, &str, &str),
) -> Result<bool, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    let (t, old) = super::records::find_any(conn, &env.reg, ws, id)?;
    let Some(p) = leading(&env.reg, &t).into_iter().find(|p| p.id == process) else {
        return Ok(false);
    };
    let Some(step) = p.transition(transition).filter(|s| s.is_timed()) else {
        return Ok(false);
    };
    let here = old.fields.get(&p.field).and_then(Json::as_str);
    if old.deleted_at.is_some() || here != Some(state) {
        return Ok(false);
    }
    super::locks::check(env, &a, Kind::Record, id)?;
    writable(&t)?;
    if !blockers(conn, &t, &old, p, step)?.is_empty() {
        return Ok(false);
    }
    let tz = caller.user.timezone.parse().unwrap_or(chrono_tz::UTC);
    apply(conn, j, &a, &t, &old, (p, step), None, tz)?;
    Ok(true)
}

/// The value a step writes: `@today` and `@now` in the actor's time zone.
fn resolve(value: &Json, now: i64, tz: chrono_tz::Tz) -> Json {
    match value.as_str() {
        Some("@today") => {
            let at = chrono::DateTime::<Utc>::from_timestamp_millis(now).unwrap_or_default();
            json!(at.with_timezone(&tz).date_naive().to_string())
        }
        Some("@now") => json!(format_datetime(now)),
        _ => value.clone(),
    }
}

/// Write the step: the new state, the values it sets, one journal entry with the
/// process, the step and the comment. Checks are done.
#[allow(clippy::too_many_arguments)]
pub(super) fn apply(
    conn: &Connection,
    j: &mut Journal,
    a: &Access,
    t: &Target,
    old: &Record,
    (p, step): (&Process, &Transition),
    comment: Option<String>,
    tz: chrono_tz::Tz,
) -> Result<(), ApiError> {
    let mut writes: Map<String, Json> = step
        .set
        .iter()
        .map(|(k, v)| (k.clone(), resolve(v, j.now, tz)))
        .collect();
    writes.insert(p.field.clone(), json!(step.to));
    let (mut before, mut after, mut sets) = (Map::new(), Map::new(), Vec::<(String, Sql)>::new());
    for (id, value) in writes {
        let field = t
            .schema
            .field(&id)
            .ok_or_else(|| anyhow::anyhow!("{}: no field {id}", p.id))?;
        let value = field
            .canonical(&value)
            .map_err(|e| anyhow::anyhow!("{} sets {id}: {}", p.id, e.message))?;
        let prev = old.fields.get(&id).cloned().unwrap_or_default();
        if prev == value {
            continue;
        }
        let cols = field
            .to_columns(&value)
            .map_err(|e| anyhow::anyhow!("{} sets {id}: {}", p.id, e.message))?
            .unwrap_or_else(|| vec![Sql::Null; field.ty.columns().len()]);
        sets.extend(field.column_names().into_iter().zip(cols));
        before.insert(id.clone(), prev);
        after.insert(id, value);
    }
    let applied = records::update(
        conn,
        &t.schema,
        &Update {
            id: &old.id,
            revision: old.revision,
            member_id: &a.member_id,
            now: j.now,
            sets,
            extra: None,
        },
    )?;
    if !applied {
        return Err(anyhow::anyhow!("record {} changed inside the write lock", old.id).into());
    }
    let entry = Entry {
        entity: "record",
        entity_id: &old.id,
        collection_id: Some(&t.coll.id),
        op: "transition",
        before: Some(json!({ "fields": before })),
        after: Some(json!({ "fields": after })),
    };
    let mut meta = json!({ "process": p.id, "transition": step.id });
    if let Some(c) = comment {
        meta["comment"] = json!(c);
    }
    j.record_with(conn, &a.ws.id, &a.member_id, entry, Some(meta))?;
    super::timers::entered(conn, t, &old.id, p, &step.to, j.now)?;
    Ok(())
}
