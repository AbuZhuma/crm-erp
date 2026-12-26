//! Reads. They change nothing, so they skip the pipeline, but pass the same access check
//! and show only what the member may see.

use rusqlite::Connection;
use serde::Serialize;

use super::access::{self, Access, Need};
use super::{journal, records as record_cmds, Caller, Env};
use crate::access::atoms::{self, ACCESS_MANAGE, RECORDS_CREATE, RECORDS_READ};
use crate::access::rights::{self, Explained};
use crate::access::visibility::{self, Seen};
use crate::access::Scope;
use crate::db::changes::{self, Change};
use crate::db::collections::{self, Collection};
use crate::db::members::{self, Invitation, Member};
use crate::db::now_ms;
use crate::db::records::Record;
use crate::db::sections::{self, Section};
use crate::db::workspaces::{self, Workspace};
use crate::discovery::Reach;
use crate::error::ApiError;

pub const CHANGES_MAX: i64 = 1000;

/// Workspaces the caller is an active member of (and the token may reach).
pub fn workspaces(conn: &Connection, caller: &Caller) -> Result<Vec<Workspace>, ApiError> {
    let all = workspaces::list_for_user(conn, &caller.user.public_id)?;
    Ok(all
        .into_iter()
        .filter(|w| {
            caller
                .workspaces
                .as_ref()
                .is_none_or(|list| list.contains(&w.id))
        })
        .collect())
}

pub fn workspace(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    id: &str,
) -> Result<Workspace, ApiError> {
    Ok(access::workspace(conn, env, caller, id, Need::Read)?.ws)
}

/// Every member of the workspace sees who else is in it.
pub fn members(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
) -> Result<Vec<Member>, ApiError> {
    access::workspace(conn, env, caller, ws, Need::Read)?;
    Ok(members::list(conn, ws, now_ms())?)
}

pub fn member(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    id: &str,
) -> Result<Member, ApiError> {
    access::workspace(conn, env, caller, ws, Need::Read)?;
    members::get(conn, ws, id, now_ms())?.ok_or_else(|| ApiError::not_found("member"))
}

/// Open invitations of the caller.
pub fn invitations(conn: &Connection, caller: &Caller) -> Result<Vec<Invitation>, ApiError> {
    Ok(members::invitations(
        conn,
        &caller.user.public_id,
        now_ms(),
    )?)
}

pub fn sections(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
) -> Result<Vec<Section>, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    let mut all = sections::list(conn, ws)?;
    all.retain(|s| a.sees_section(&s.id));
    Ok(all)
}

pub fn section(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    id: &str,
) -> Result<Section, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    super::sections::find(conn, &a, id)
}

pub fn collections(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
) -> Result<Vec<Collection>, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    let mut all = collections::list(conn, ws)?;
    all.retain(|c| a.sees_collection(&c.id));
    all.iter_mut().for_each(|c| a.cut_collection(c));
    Ok(all)
}

/// Collections whose records the caller reads, for the personal API reference.
pub fn readable_collections(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
) -> Result<Vec<Reach>, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    let mut out = Vec::new();
    for mut c in collections::list(conn, ws)? {
        let on = Scope::Collection(c.id.clone());
        let Some(schema) = crate::packages::own::schema_of(&env.reg, &c) else {
            continue;
        };
        if !a.can(RECORDS_READ, &on) {
            continue;
        }
        let hidden = a.hidden(&c.id, &schema, &c.fields).fields;
        a.cut_collection(&mut c);
        out.push(Reach {
            create: !caller.read_only && a.can(RECORDS_CREATE, &on),
            coll: c,
            hidden,
        });
    }
    Ok(out)
}

pub fn collection(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    id: &str,
) -> Result<Collection, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    let mut c = super::collections::find(conn, &a, id)?;
    a.cut_collection(&mut c);
    Ok(c)
}

pub fn record(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    id: &str,
) -> Result<Record, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    let (t, mut rec) = record_cmds::find(conn, &env.reg, &a, id)?;
    a.cut_record(&mut rec, &a.hidden(&t.coll.id, &t.schema, &t.coll.fields));
    Ok(rec)
}

pub fn history(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    id: &str,
) -> Result<Vec<Change>, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    record_cmds::find(conn, &env.reg, &a, id)?;
    journal::visible(conn, &env.reg, &a, changes::history(conn, ws, id)?)
}

#[derive(Serialize)]
pub struct ChangesPage {
    pub items: Vec<Change>,
    /// The workspace's latest number: when the last item read is below it, ask again
    /// from `next_since`.
    pub last_seq: i64,
    /// Where to continue: the last number read, even if its entry is hidden from you.
    pub next_since: i64,
}

pub fn changes_since(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    since: i64,
    limit: Option<i64>,
) -> Result<ChangesPage, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    let limit = limit.unwrap_or(CHANGES_MAX).clamp(1, CHANGES_MAX);
    let page = changes::since(conn, ws, since, limit)?;
    let next_since = page.last().map_or(since, |c| c.seq);
    Ok(ChangesPage {
        items: journal::visible(conn, &env.reg, &a, page)?,
        last_seq: a.ws.last_seq,
        next_since,
    })
}

/// What `explain` is asked about: a permission on an object, or a record's visibility.
pub enum Question {
    Permission { atom: String, scope: Scope },
    Record(String),
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum Answer {
    Permission(Explained),
    Record {
        record: String,
        owner: String,
        /// May the member read the record's collection at all.
        collection: Explained,
        owner_visible: Seen,
        visible: bool,
    },
}

/// Why a member may or may not do something. About someone else only with
/// `access.manage`.
pub fn explain(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    member: Option<&str>,
    q: Question,
) -> Result<Answer, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    let who = member.unwrap_or(&a.member_id).to_string();
    if who != a.member_id {
        a.require(ACCESS_MANAGE, &Scope::Workspace)?;
        if !a.snap.data.members.contains_key(&who) {
            return Err(ApiError::not_found("member").field("member"));
        }
    }
    Ok(match q {
        Question::Permission { atom, scope } => {
            if !atoms::known(&env.reg, &atom) {
                return Err(ApiError::invalid(
                    "unknown_permission",
                    format!("no permission {atom}"),
                )
                .field("permission"));
            }
            Answer::Permission(rights::explain(&a.snap, &who, &atom, &scope))
        }
        Question::Record(id) => {
            let (t, rec) = record_cmds::find_any(conn, &env.reg, &a.ws.id, &id)?;
            if !a.sees_record(&t.coll.id, &rec.owner) {
                return Err(ApiError::not_found("record").field("record"));
            }
            let scope = Scope::Collection(t.coll.id.clone());
            let collection = rights::explain(&a.snap, &who, RECORDS_READ, &scope);
            let owner_visible = visibility::explain(&a.snap, &who, &rec.owner);
            Answer::Record {
                visible: collection.allowed && owner_visible.visible,
                record: rec.id,
                owner: rec.owner,
                collection,
                owner_visible,
            }
        }
    })
}

/// The caller's own access in a workspace, for checks that run before a command (an
/// invitation looks the user up in the account service only for those who may invite).
pub fn access(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    need: Need,
) -> Result<Access, ApiError> {
    access::workspace(conn, env, caller, ws, need)
}
