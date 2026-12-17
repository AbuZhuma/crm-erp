//! May the caller do this in this workspace? Every command and query starts here.
//!
//! [`workspace`] finds the caller's membership (none: 404, the workspace is not theirs to
//! know about) and their rights from the access snapshot (`crate::access`). Commands then
//! ask the [`Access`] for each permission they need. Hidden things are missing (404),
//! visible but forbidden actions answer 403 `no_permission`.

use rusqlite::{Connection, MAIN_DB};
use serde_json::{json, Map, Value as Json};
use std::collections::HashSet;
use std::sync::Arc;

use super::{Caller, Env};
use crate::access::atoms::{
    FIELD_READ, FIELD_WRITE, RECORDS_READ, SECTION_CONFIGURE, SECTION_VIEW,
};
use crate::access::{Rights, Scope, Snapshot};
use crate::db::collections::Collection;
use crate::db::records::Record;
use crate::db::workspaces::{self, Workspace};
use crate::error::ApiError;
use crate::fields::FieldDef;
use crate::packages::Schema;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Need {
    Read,
    Write,
    /// Writing to an archived workspace: only to restore it.
    Restore,
}

/// A member of a workspace and what they may do there.
pub struct Access {
    pub ws: Workspace,
    pub member_id: String,
    pub snap: Arc<Snapshot>,
    pub rights: Arc<Rights>,
}

pub fn read_only() -> ApiError {
    ApiError::forbidden("read_only_token", "This API token can only read.")
}

pub fn denied(atom: &str, scope: &Scope) -> ApiError {
    ApiError::forbidden(
        "no_permission",
        format!("You may not do this: `{atom}` on `{scope}`."),
    )
    .details(json!({ "permission": atom, "scope": scope.to_string() }))
}

pub fn workspace(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
    need: Need,
) -> Result<Access, ApiError> {
    if let Some(allowed) = &caller.workspaces {
        if !allowed.iter().any(|w| w == ws_id) {
            return Err(ApiError::not_found("workspace"));
        }
    }
    let Some((ws, member_id)) = workspaces::with_member(conn, ws_id, &caller.user.public_id)?
    else {
        return Err(ApiError::not_found("workspace"));
    };
    if need != Need::Read && caller.read_only {
        return Err(read_only());
    }
    if need == Need::Write && ws.archived_at.is_some() {
        return Err(ApiError::conflict(
            "archived",
            "The workspace is archived; restore it first.",
        ));
    }
    let snap = snapshot(conn, env, &ws)?;
    let rights = snap.rights(&member_id);
    Ok(Access {
        ws,
        member_id,
        snap,
        rights,
    })
}

/// The access snapshot of the workspace's current `access_version`. Only snapshots read
/// on a reader connection are cached: those see committed data only, while a writer may
/// be inside a transaction that raised the version and will roll back.
fn snapshot(conn: &Connection, env: &Env, ws: &Workspace) -> Result<Arc<Snapshot>, ApiError> {
    if let Some(s) = env.access.get(&ws.id, ws.access_version) {
        return Ok(s);
    }
    let data = crate::db::access::load(conn, &ws.id, &env.reg.role_permissions())?;
    let snap = Arc::new(Snapshot::new(ws.access_version, data));
    if conn.is_readonly(MAIN_DB).unwrap_or(false) {
        env.access.put(&ws.id, snap.clone());
    }
    Ok(snap)
}

/// Fields of a collection the member may not read: schema fields and user fields.
#[derive(Default)]
pub struct Hidden {
    pub fields: HashSet<String>,
    pub extra: HashSet<String>,
}

impl Hidden {
    pub fn hides(&self, id: &str) -> bool {
        self.fields.contains(id) || self.extra.contains(id)
    }
}

/// `{"fields": {...}, "extra": {...}}` without hidden keys, as records and journal
/// entries carry values.
pub fn cut_values(v: &mut Json, hidden: &Hidden) {
    for (key, set) in [("fields", &hidden.fields), ("extra", &hidden.extra)] {
        if let Some(Json::Object(m)) = v.get_mut(key) {
            m.retain(|k, _| !set.contains(k));
        }
    }
}

impl Access {
    pub fn owner(&self) -> bool {
        self.rights.owner
    }

    pub fn can(&self, atom: &str, scope: &Scope) -> bool {
        self.rights.can(&self.snap, atom, scope)
    }

    pub fn require(&self, atom: &str, scope: &Scope) -> Result<(), ApiError> {
        if self.can(atom, scope) {
            Ok(())
        } else {
            Err(denied(atom, scope))
        }
    }

    pub fn sees_section(&self, id: &str) -> bool {
        let s = Scope::Section(id.to_string());
        self.can(SECTION_VIEW, &s) || self.can(SECTION_CONFIGURE, &s)
    }

    /// A collection is shown to those who read its records or configure it.
    pub fn sees_collection(&self, id: &str) -> bool {
        let c = Scope::Collection(id.to_string());
        self.can(RECORDS_READ, &c) || self.can(SECTION_CONFIGURE, &c)
    }

    /// 404 unless the collection is shown to the member.
    pub fn find_collection(&self, id: &str) -> Result<(), ApiError> {
        if self.sees_collection(id) {
            Ok(())
        } else {
            Err(ApiError::not_found("collection"))
        }
    }

    /// A record exists for the member if they read its collection and see its owner.
    pub fn sees_record(&self, collection: &str, owner: &str) -> bool {
        self.rights.visible.sees(owner)
            && self.can(RECORDS_READ, &Scope::Collection(collection.to_string()))
    }

    pub fn sees_member(&self, member: &str) -> bool {
        self.rights.visible.sees(member)
    }

    /// Visible owners as a JSON list for list queries; `None`: everyone.
    pub fn owners_filter(&self) -> Option<String> {
        self.rights.visible_json.clone()
    }

    pub fn hidden(&self, coll: &str, schema: &Schema, user_fields: &[FieldDef]) -> Hidden {
        if self.owner() {
            return Hidden::default();
        }
        let hidden =
            |id: &str| !self.can(FIELD_READ, &Scope::Field(coll.to_string(), id.to_string()));
        Hidden {
            fields: schema
                .fields
                .iter()
                .map(|f| f.id())
                .filter(|id| hidden(id))
                .map(str::to_string)
                .collect(),
            extra: user_fields
                .iter()
                .map(|f| f.id.as_str())
                .filter(|id| hidden(id))
                .map(str::to_string)
                .collect(),
        }
    }

    /// `field.write` on every field in `keys` (`fields.` or `extra.` per `prefix`).
    pub fn require_write<'a>(
        &self,
        coll: &str,
        keys: impl IntoIterator<Item = &'a String>,
        prefix: &str,
    ) -> Result<(), ApiError> {
        for k in keys {
            let scope = Scope::Field(coll.to_string(), k.clone());
            if !self.can(FIELD_WRITE, &scope) {
                return Err(denied(FIELD_WRITE, &scope).field(format!("{prefix}{k}")));
            }
        }
        Ok(())
    }

    pub fn cut_record(&self, r: &mut Record, hidden: &Hidden) {
        r.fields.retain(|k, _| !hidden.fields.contains(k));
        r.extra.retain(|k, _| !hidden.extra.contains(k));
    }

    /// A collection as the member sees it: without user fields they may not read.
    pub fn cut_collection(&self, c: &mut Collection) {
        if self.owner() {
            return;
        }
        let id = c.id.clone();
        c.fields
            .retain(|f| self.can(FIELD_READ, &Scope::Field(id.clone(), f.id.clone())));
    }
}

/// Keys of input values that are set (not `null`): what a create writes.
pub fn set_keys(m: &Map<String, Json>) -> impl Iterator<Item = &String> {
    m.iter().filter(|(_, v)| !v.is_null()).map(|(k, _)| k)
}
