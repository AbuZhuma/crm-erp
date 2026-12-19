//! What a member gets in real time (docs/019): journal entries after the last number they
//! have, filtered for them exactly as `/changes` filters (the same [`journal::Context`]),
//! the changed records as they see them now, and their rights when those changed.
//!
//! The journal is read once per run of entries; only the filtering is per member.

use rusqlite::Connection;
use serde::Serialize;
use serde_json::{json, Value as Json};
use std::collections::BTreeMap;

use super::access::{self, Need};
use super::journal::Context;
use super::locks::Sight;
use super::{mine, Caller, Env};
use crate::db::changes::{self, Change};
use crate::db::records::Record;
use crate::db::workspaces;
use crate::error::ApiError;
use crate::locks::Lock;

/// Past this many missed entries a client reloads instead of catching up.
pub const MAX_CATCH_UP: i64 = 5000;

/// One member following a workspace: who they are and the rights they were last sent.
#[derive(Clone)]
pub struct Reader {
    pub caller: Caller,
    access_version: i64,
    mine: Json,
    /// Whose records they see (`None`: everyone's). Not part of `mine`, but a change
    /// means their lists must be read again, so it is told as a change of rights too.
    sees: Option<String>,
}

impl Reader {
    /// The rights the reader was given when they joined or last changed.
    pub fn mine(&self) -> &Json {
        &self.mine
    }

    /// A short mark of what the reader may see: their rights and whose records they see.
    /// Offline clients keep it with their copies; a different mark on the next visit
    /// means the copies may hold what is no longer theirs, so they are fetched again.
    pub fn sight(&self) -> String {
        sight_of(&self.mine, &self.sees)
    }
}

fn sight_of(mine: &Json, sees: &Option<String>) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(mine.to_string().as_bytes());
    h.update(b"\0");
    h.update(sees.as_deref().unwrap_or("*").as_bytes());
    hex::encode(&h.finalize()[..8])
}

/// Entries after a number, read once for every reader.
pub struct Run {
    pub from: i64,
    pub to: i64,
    items: Vec<Change>,
    ctx: Context,
}

pub enum Loaded {
    /// Nothing after that number (up to the limit asked).
    Nothing,
    Run(Run),
    /// Too much was missed: the reader starts over from `last_seq`.
    TooMany {
        last_seq: i64,
    },
}

/// The workspace's latest journal number.
pub fn last_seq(conn: &Connection, ws: &str) -> Result<i64, ApiError> {
    Ok(workspaces::get(conn, ws)?
        .ok_or_else(|| ApiError::not_found("workspace"))?
        .last_seq)
}

/// Entries after `since`, up to `upto` when given.
pub fn load(
    conn: &Connection,
    env: &Env,
    ws: &str,
    since: i64,
    upto: Option<i64>,
) -> Result<Loaded, ApiError> {
    if upto.is_some_and(|u| u - since > MAX_CATCH_UP) {
        return Ok(Loaded::TooMany {
            last_seq: last_seq(conn, ws)?,
        });
    }
    let mut items = changes::since(conn, ws, since, MAX_CATCH_UP + 1)?;
    if items.len() as i64 > MAX_CATCH_UP {
        return Ok(Loaded::TooMany {
            last_seq: last_seq(conn, ws)?,
        });
    }
    if let Some(u) = upto {
        items.retain(|c| c.seq <= u);
    }
    let Some(to) = items.last().map(|c| c.seq) else {
        return Ok(Loaded::Nothing);
    };
    let ctx = Context::load(conn, &env.reg, ws, &items, true)?;
    Ok(Loaded::Run(Run {
        from: since + 1,
        to,
        items,
        ctx,
    }))
}

fn rights(conn: &Connection, env: &Env, caller: &Caller, ws: &str) -> Result<Json, ApiError> {
    Ok(serde_json::to_value(mine::mine(conn, env, caller, ws)?)?)
}

/// A member starts following a workspace: 404 unless they are in it.
pub fn subscribe(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
) -> Result<Reader, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    Ok(Reader {
        caller: caller.clone(),
        access_version: a.ws.access_version,
        mine: rights(conn, env, caller, ws)?,
        sees: a.owners_filter(),
    })
}

#[derive(Serialize)]
struct Changes<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    workspace: &'a str,
    from: i64,
    to: i64,
    items: Vec<Change>,
    /// Changed records as the member sees them now, by ID (deleted ones too).
    records: BTreeMap<String, Record>,
    /// Records the member had and no longer sees.
    lost: Vec<String>,
}

/// What one reader is sent.
pub enum Delivery {
    /// Messages in order, JSON text.
    Send(Vec<String>),
    /// No longer a member: the subscription ends.
    Gone,
}

/// The messages for one reader: their new rights if they changed, then the run as they
/// may see it. A run with nothing for them still says which numbers it covered, so the
/// client can tell a gap from silence.
pub fn deliver(
    conn: &Connection,
    env: &Env,
    ws: &str,
    run: Option<&Run>,
    r: &mut Reader,
) -> Result<Delivery, ApiError> {
    let a = match access::workspace(conn, env, &r.caller, ws, Need::Read) {
        Ok(a) => a,
        Err(e) if e.status == axum::http::StatusCode::NOT_FOUND => return Ok(Delivery::Gone),
        Err(e) => return Err(e),
    };
    let mut out = Vec::new();
    if a.ws.access_version != r.access_version {
        let now = rights(conn, env, &r.caller, ws)?;
        let sees = a.owners_filter();
        r.access_version = a.ws.access_version;
        if now != r.mine || sees != r.sees {
            let sight = sight_of(&now, &sees);
            out.push(
                json!({ "type": "rights", "workspace": ws, "mine": now, "sight": sight })
                    .to_string(),
            );
            r.mine = now;
            r.sees = sees;
        }
    }
    if let Some(run) = run {
        let items = run.ctx.visible(&a, run.items.clone());
        let mut records = BTreeMap::new();
        for c in items.iter().filter(|c| c.entity == "record") {
            if let Some(rec) = run.ctx.record(&a, &c.entity_id) {
                records.insert(rec.id.clone(), rec);
            }
        }
        let msg = Changes {
            kind: "changes",
            workspace: ws,
            from: run.from,
            to: run.to,
            items,
            records,
            lost: run.ctx.lost(&a, &run.items),
        };
        out.push(serde_json::to_string(&msg)?);
    }
    Ok(Delivery::Send(out))
}

/// The live locks a reader sees, for `subscribed`.
pub fn locks_now(
    conn: &Connection,
    env: &Env,
    ws: &str,
    r: &Reader,
) -> Result<Vec<Lock>, ApiError> {
    let a = access::workspace(conn, env, &r.caller, ws, Need::Read)?;
    super::locks::visible(conn, env, &a)
}

/// Locks taken (`held`) or ended, as messages for one reader: only those on objects
/// they see. `sight` is read once for all readers.
pub fn lock_notes(
    conn: &Connection,
    env: &Env,
    ws: &str,
    notes: &[(Lock, bool)],
    sight: &Sight,
    r: &Reader,
) -> Result<Vec<String>, ApiError> {
    let a = match access::workspace(conn, env, &r.caller, ws, Need::Read) {
        Ok(a) => a,
        Err(e) if e.status == axum::http::StatusCode::NOT_FOUND => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    Ok(notes
        .iter()
        .filter(|(l, _)| sight.sees(&a, l))
        .map(|(l, held)| {
            json!({ "type": "lock", "workspace": ws, "lock": l, "held": held }).to_string()
        })
        .collect())
}
