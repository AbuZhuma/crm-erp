//! Attaching a process to a collection and taking it away (docs/021). Both are changes
//! of the section's setup: `section.configure`, the builder's lock, the journal.

use rusqlite::Connection;
use serde::Deserialize;
use serde_json::json;

use super::access::{self, Access, Need};
use super::values::{self, Target};
use super::{check_revision, Caller, Entry, Env, Journal};
use crate::access::atoms::SECTION_CONFIGURE;
use crate::access::Scope;
use crate::db::collections::{self, Attached, Collection};
use crate::db::records::{self, Update};
use crate::error::ApiError;
use crate::locks::Kind;
use crate::packages::own_logic::{process_of, OwnDef};
use crate::packages::Registry;
use crate::process::Process;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttachInput {
    pub process: String,
    pub revision: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DetachInput {
    pub revision: i64,
}

/// The collection, for a member who sets up its section.
pub(super) fn open(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    coll_id: &str,
) -> Result<(Access, Collection), ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    let c = super::collections::find(conn, &a, coll_id)?;
    a.require(SECTION_CONFIGURE, &Scope::Collection(c.id.clone()))?;
    super::locks::check(env, &a, Kind::Section, &c.section_id)?;
    if c.archived_at.is_some() {
        return Err(ApiError::conflict(
            "archived",
            "The collection is archived; restore it first.",
        ));
    }
    Ok((a, c))
}

fn ids(list: &[Attached]) -> Vec<&str> {
    list.iter().map(|x| x.process.as_str()).collect()
}

pub fn attach(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    (ws, coll_id): (&str, &str),
    input: AttachInput,
) -> Result<Collection, ApiError> {
    let (a, c) = open(conn, env, caller, ws, coll_id)?;
    check_revision(c.revision, input.revision)?;
    let p =
        env.reg.processes.get(&input.process).ok_or_else(|| {
            ApiError::invalid("unknown_process", "no such process").field("process")
        })?;
    if !env.reg.fits_collection(&c, &p.requires) {
        return Err(ApiError::invalid(
            "process_does_not_fit",
            format!(
                "`{}` leads `{}`; this collection is `{}`",
                p.id, p.requires, c.schema_id
            ),
        )
        .field("process"));
    }
    attach_checked(conn, j, &env.reg, &a, &c, p)
}

/// Attach without checking rights: the caller did (templates do so inside their own
/// command). Records without a state get the initial one, each journaled.
pub(super) fn attach_checked(
    conn: &Connection,
    j: &mut Journal,
    reg: &Registry,
    a: &Access,
    c: &Collection,
    p: &Process,
) -> Result<Collection, ApiError> {
    attach_with(conn, j, reg, a, c, p, None)
}

/// Attach a package process (`def`: none) or an own one, kept with the attachment.
pub(super) fn attach_with(
    conn: &Connection,
    j: &mut Journal,
    reg: &Registry,
    a: &Access,
    c: &Collection,
    p: &Process,
    def: Option<OwnDef<Process>>,
) -> Result<Collection, ApiError> {
    if c.processes.iter().any(|x| x.process == p.id) {
        return Err(ApiError::conflict(
            "already_attached",
            "This process already leads the collection.",
        ));
    }
    let same_field = c
        .processes
        .iter()
        .filter_map(|x| process_of(reg, x))
        .find(|other| other.field == p.field);
    if let Some(other) = same_field {
        return Err(ApiError::conflict(
            "field_taken",
            format!("`{}` already keeps its state in `{}`.", other.id, p.field),
        ));
    }
    let op = if def.is_some() {
        "process_create"
    } else {
        "process_attach"
    };
    let mut list = c.processes.clone();
    list.push(Attached {
        def,
        process: p.id.clone(),
        by: a.member_id.clone(),
    });
    collections::set_processes(conn, &c.id, &list)?;
    journal_setup(conn, j, a, c, &list, op, &p.id)?;
    let t = values::load(conn, reg, &a.ws.id, &c.id)?;
    start_empty(conn, j, a, &t, p)?;
    super::collections::find(conn, a, &c.id)
}

pub fn detach(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    (ws, coll_id, process): (&str, &str, &str),
    input: DetachInput,
) -> Result<Collection, ApiError> {
    let (a, c) = open(conn, env, caller, ws, coll_id)?;
    check_revision(c.revision, input.revision)?;
    let Some(gone) = c.processes.iter().find(|x| x.process == process) else {
        return Err(ApiError::not_found("process"));
    };
    super::own_logic::detach_check(conn, env, &a.ws.id, gone)?;
    let list: Vec<Attached> = c
        .processes
        .iter()
        .filter(|x| x.process != process)
        .cloned()
        .collect();
    collections::set_processes(conn, &c.id, &list)?;
    journal_setup(conn, j, &a, &c, &list, "process_detach", process)?;
    super::timers::detached(conn, &c.id, process)?;
    super::collections::find(conn, &a, &c.id)
}

fn journal_setup(
    conn: &Connection,
    j: &mut Journal,
    a: &Access,
    c: &Collection,
    list: &[Attached],
    op: &'static str,
    process: &str,
) -> Result<(), ApiError> {
    let entry = Entry {
        entity: "collection",
        entity_id: &c.id,
        collection_id: Some(&c.id),
        op,
        before: Some(json!({ "processes": ids(&c.processes) })),
        after: Some(json!({ "processes": ids(list) })),
    };
    let meta = json!({ "process": process });
    j.record_with(conn, &a.ws.id, &a.member_id, entry, Some(meta))?;
    // The steps members may take here changed: open tabs get their rights again.
    crate::db::access::bump(conn, &a.ws.id)?;
    Ok(())
}

/// Records with an empty state start in the initial one.
fn start_empty(
    conn: &Connection,
    j: &mut Journal,
    a: &Access,
    t: &Target,
    p: &Process,
) -> Result<(), ApiError> {
    let Some(field) = t.schema.field(&p.field) else {
        return Err(anyhow::anyhow!("{} has no field {}", t.schema.id, p.field).into());
    };
    let column = field.column_names().remove(0);
    let initial = json!(p.initial);
    let value = field
        .to_columns(&initial)
        .map_err(|e| anyhow::anyhow!("initial state: {}", e.message))?
        .unwrap_or_default();
    for (id, revision) in records::without_value(conn, &t.schema, &t.coll.id, &column)? {
        let sets = column_sets(field.column_names(), &value);
        records::update(
            conn,
            &t.schema,
            &Update {
                id: &id,
                revision,
                member_id: &a.member_id,
                now: j.now,
                sets,
                extra: None,
            },
        )?;
        let entry = Entry {
            entity: "record",
            entity_id: &id,
            collection_id: Some(&t.coll.id),
            op: "update",
            before: Some(json!({ "fields": { &p.field: null } })),
            after: Some(json!({ "fields": { &p.field: initial } })),
        };
        let meta = json!({ "process": p.id, "started": true });
        j.record_with(conn, &a.ws.id, &a.member_id, entry, Some(meta))?;
        super::timers::entered(conn, t, &id, p, &p.initial, j.now)?;
    }
    Ok(())
}

fn column_sets(
    names: Vec<String>,
    values: &[rusqlite::types::Value],
) -> Vec<(String, rusqlite::types::Value)> {
    names.into_iter().zip(values.iter().cloned()).collect()
}
