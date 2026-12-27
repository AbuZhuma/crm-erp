//! The caller's own rights in a workspace, all at once: which buttons the interface shows
//! and which fields it lets edit. The server still checks every command; this only spares
//! the client from offering what would be refused.

use rusqlite::Connection;
use serde::Serialize;
use std::collections::BTreeMap;

use super::access::{self, Access, Need};
use super::{Caller, Env};
use crate::access::atoms::{
    ATOMS, FIELD_READ, FIELD_WRITE, LOCKS_BREAK, RECORDS_CREATE, RECORDS_DELETE, RECORDS_READ,
    RECORDS_REASSIGN, RECORDS_RESTORE, RECORDS_UPDATE, SECTION_CONFIGURE, SECTION_VIEW,
};
use crate::access::Scope;
use crate::db::{collections, sections};
use crate::error::ApiError;

/// Atoms that only read; a read-only token keeps just these.
const READING: &[&str] = &[SECTION_VIEW, RECORDS_READ];

#[derive(Serialize)]
pub struct Mine {
    pub member_id: String,
    pub owner: bool,
    /// Workspace-wide atoms the caller has.
    pub workspace: Vec<&'static str>,
    pub sections: BTreeMap<String, Vec<&'static str>>,
    pub collections: BTreeMap<String, CollectionRights>,
}

#[derive(Serialize)]
pub struct CollectionRights {
    pub can: Vec<&'static str>,
    /// Readable fields (schema and user fields): `"read"` or `"write"`.
    pub fields: BTreeMap<String, &'static str>,
    /// Steps of the collection's processes the caller may take (their atoms).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<String>,
    /// Actions on the collection the caller may run (their IDs, docs/023).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<String>,
}

/// What the interface asks about a section and about a collection.
const ON_SECTION: &[&str] = &[SECTION_VIEW, SECTION_CONFIGURE, LOCKS_BREAK];
const ON_COLLECTION: &[&str] = &[
    RECORDS_READ,
    RECORDS_CREATE,
    RECORDS_UPDATE,
    RECORDS_DELETE,
    RECORDS_RESTORE,
    RECORDS_REASSIGN,
    SECTION_CONFIGURE,
    LOCKS_BREAK,
];

/// The atoms of `list` the caller holds on `scope`.
fn held(a: &Access, read_only: bool, list: &[&'static str], scope: &Scope) -> Vec<&'static str> {
    list.iter()
        .copied()
        .filter(|atom| !read_only || READING.contains(atom))
        .filter(|atom| a.can(atom, scope))
        .collect()
}

/// Atoms given only on the whole workspace, and `section.configure` there: making
/// sections at the top level.
fn workspace_atoms() -> Vec<&'static str> {
    ATOMS
        .iter()
        .filter(|(_, level)| *level == 0)
        .map(|(atom, _)| *atom)
        .chain([SECTION_CONFIGURE])
        .collect()
}

pub fn mine(conn: &Connection, env: &Env, caller: &Caller, ws: &str) -> Result<Mine, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    let ro = caller.read_only;
    let mut out = Mine {
        member_id: a.member_id.clone(),
        owner: a.owner(),
        workspace: held(&a, ro, &workspace_atoms(), &Scope::Workspace),
        sections: BTreeMap::new(),
        collections: BTreeMap::new(),
    };
    for s in sections::list(conn, ws)? {
        if a.sees_section(&s.id) {
            let can = held(&a, ro, ON_SECTION, &Scope::Section(s.id.clone()));
            out.sections.insert(s.id, can);
        }
    }
    for c in collections::list(conn, ws)? {
        if !a.sees_collection(&c.id) {
            continue;
        }
        let Some(schema) = crate::packages::own::schema_of(&env.reg, &c) else {
            continue;
        };
        let scope = Scope::Collection(c.id.clone());
        let can = held(&a, ro, ON_COLLECTION, &scope);
        let ids = schema
            .fields
            .iter()
            .map(|f| f.id().to_string())
            .chain(c.fields.iter().map(|f| f.id.clone()));
        let mut fields = BTreeMap::new();
        for id in ids {
            let on = Scope::Field(c.id.clone(), id.clone());
            if a.can(FIELD_READ, &on) {
                let write = !ro && a.can(FIELD_WRITE, &on);
                fields.insert(id, if write { "write" } else { "read" });
            }
        }
        let steps = if ro {
            Vec::new()
        } else {
            c.processes
                .iter()
                .filter_map(|x| crate::packages::own_logic::process_of(&env.reg, x))
                .flat_map(|p| {
                    p.transitions
                        .iter()
                        .filter(|t| !t.is_timed())
                        .map(|t| p.atom(&t.id))
                })
                .filter(|atom| a.can(atom, &scope))
                .collect()
        };
        let actions = if ro {
            Vec::new()
        } else {
            c.actions
                .iter()
                .filter_map(|x| crate::packages::own_logic::action_of(&env.reg, x))
                .filter(|d| a.can(&d.atom(), &scope))
                .map(|d| d.id.clone())
                .collect()
        };
        out.collections.insert(
            c.id,
            CollectionRights {
                can,
                fields,
                steps,
                actions,
            },
        );
    }
    Ok(out)
}
