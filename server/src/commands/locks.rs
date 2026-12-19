//! Edit lock rules (docs/019). The table itself is `crate::locks`.
//!
//! - Taking a lock needs the right to change the object: `records.update` for a
//!   record, `section.configure` for a section in the builder.
//! - Changing an object someone else holds is refused with `423 locked`; without a lock
//!   anyone may change it as before, so API scripts work unchanged.
//! - The holder releases their own lock; someone else's is broken with `locks.break`
//!   (the owner may always), and that is written to the journal.
//! - Locks are shown only to those who see the object.

use axum::http::StatusCode;
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;

use super::access::{self, Access, Need};
use super::{values, Caller, Entry, Env, Journal};
use crate::access::atoms::{LOCKS_BREAK, RECORDS_UPDATE, SECTION_CONFIGURE};
use crate::access::Scope;
use crate::db::{now_ms, records};
use crate::error::ApiError;
use crate::locks::{Kind, Lock, Refused};
use crate::packages::Registry;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TakeInput {
    pub entity: String,
    pub id: String,
}

pub fn locked(l: &Lock) -> ApiError {
    ApiError::new(
        StatusCode::LOCKED,
        "locked",
        "Someone else is editing this; try again when they are done.",
    )
    .details(json!({ "lock": l }))
}

/// Refuse a change of an object someone else holds.
pub fn check(env: &Env, a: &Access, kind: Kind, id: &str) -> Result<(), ApiError> {
    match env.locks.find(&a.ws.id, kind, id, now_ms()) {
        Some(l) if l.holder != a.member_id => Err(locked(&l)),
        _ => Ok(()),
    }
}

/// What a lock may be on, with the scope its rights are asked on.
fn scope_of(
    conn: &Connection,
    env: &Env,
    a: &Access,
    kind: Kind,
    id: &str,
) -> Result<Scope, ApiError> {
    Ok(match kind {
        Kind::Record => {
            let (t, _) = super::records::find(conn, &env.reg, a, id)?;
            Scope::Collection(t.coll.id)
        }
        Kind::Section => {
            super::sections::find(conn, a, id)?;
            Scope::Section(id.to_string())
        }
    })
}

/// A lock, and whether it is new (not a renewal): only new ones are announced.
pub fn take(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    input: TakeInput,
) -> Result<(Lock, bool), ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    let kind = Kind::parse(&input.entity).ok_or_else(|| {
        ApiError::invalid("invalid_entity", "`record` or `section`").field("entity")
    })?;
    let scope = scope_of(conn, env, &a, kind, &input.id)?;
    a.require(
        match kind {
            Kind::Record => RECORDS_UPDATE,
            Kind::Section => SECTION_CONFIGURE,
        },
        &scope,
    )?;
    let now = now_ms();
    let had = env.locks.find(ws, kind, &input.id, now).is_some();
    match env.locks.take(ws, kind, &input.id, &a.member_id, now) {
        Ok(l) => Ok((l, !had)),
        Err(Refused::Held(l)) => Err(locked(&l)),
        Err(Refused::Full) => Err(ApiError::conflict(
            "limit_reached",
            "Too many locks in this workspace.",
        )),
    }
}

/// A lock of the member's own, renewed.
pub fn renew(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    lock_id: &str,
) -> Result<Lock, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    let now = now_ms();
    match env.locks.get(ws, lock_id, now) {
        Some(l) if l.holder == a.member_id => env
            .locks
            .renew(ws, lock_id, now)
            .ok_or_else(|| ApiError::not_found("lock")),
        _ => Err(ApiError::not_found("lock")),
    }
}

/// Release one's own lock, or break someone else's.
pub fn release(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws: &str,
    lock_id: &str,
) -> Result<Lock, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    let missing = || ApiError::not_found("lock");
    let l = env.locks.get(ws, lock_id, j.now).ok_or_else(missing)?;
    if l.holder != a.member_id {
        let Ok(scope) = scope_of(conn, env, &a, l.entity, &l.entity_id) else {
            return Err(missing());
        };
        a.require(LOCKS_BREAK, &scope)?;
        let collection = match &scope {
            Scope::Collection(c) => Some(c.as_str()),
            _ => None,
        };
        j.record(
            conn,
            ws,
            &a.member_id,
            Entry {
                entity: match l.entity {
                    Kind::Record => "record",
                    Kind::Section => "section",
                },
                entity_id: &l.entity_id,
                collection_id: collection,
                op: "unlock",
                before: Some(json!({ "holder": l.holder })),
                after: None,
            },
        )?;
    }
    env.locks.remove(ws, lock_id).ok_or_else(missing)
}

/// What is needed to tell who may see which locks, read once for many members.
pub struct Sight {
    /// Record → (collection, owner).
    records: HashMap<String, (String, String)>,
}

impl Sight {
    pub fn load(
        conn: &Connection,
        reg: &Registry,
        ws: &str,
        locks: &[Lock],
    ) -> Result<Self, ApiError> {
        let ids: Vec<&str> = locks
            .iter()
            .filter(|l| l.entity == Kind::Record)
            .map(|l| l.entity_id.as_str())
            .collect();
        let mut by_coll: HashMap<String, Vec<String>> = HashMap::new();
        if !ids.is_empty() {
            for (id, coll) in records::locate_many(conn, ws, &ids)? {
                by_coll.entry(coll).or_default().push(id);
            }
        }
        let mut records = HashMap::new();
        for (coll, ids) in by_coll {
            let Ok(t) = values::load(conn, reg, ws, &coll) else {
                continue;
            };
            let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
            for (id, owner) in records::owners(conn, &t.schema.table, &ids)? {
                records.insert(id, (coll.clone(), owner));
            }
        }
        Ok(Sight { records })
    }

    pub fn sees(&self, a: &Access, l: &Lock) -> bool {
        match l.entity {
            Kind::Section => a.sees_section(&l.entity_id),
            Kind::Record => self
                .records
                .get(&l.entity_id)
                .is_some_and(|(coll, owner)| a.sees_record(coll, owner)),
        }
    }
}

/// The live locks the member sees.
pub fn list(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
) -> Result<Vec<Lock>, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    visible(conn, env, &a)
}

pub fn visible(conn: &Connection, env: &Env, a: &Access) -> Result<Vec<Lock>, ApiError> {
    let all = env.locks.list(&a.ws.id, now_ms());
    let sight = Sight::load(conn, &env.reg, &a.ws.id, &all)?;
    Ok(all.into_iter().filter(|l| sight.sees(a, l)).collect())
}
