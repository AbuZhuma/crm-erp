//! Permission atoms of the platform (docs/006, docs/013). Actions and process steps add
//! their own in stage 5.

use super::model::Scope;

/// An atom and the narrowest object it can be given on.
pub const ATOMS: &[(&str, u8)] = &[
    ("workspace.configure", 0),
    ("members.invite", 0),
    ("members.manage", 0),
    ("positions.manage", 0),
    ("roles.manage", 0),
    ("access.manage", 0),
    ("section.view", 1),
    ("section.configure", 2),
    ("records.read", 2),
    ("records.create", 2),
    ("records.update", 2),
    ("records.delete", 2),
    ("records.restore", 2),
    ("records.reassign", 2),
    // Breaking someone else's edit lock (docs/019).
    ("locks.break", 2),
    ("field.read", 3),
    ("field.write", 3),
];

pub const WORKSPACE_CONFIGURE: &str = "workspace.configure";
pub const MEMBERS_INVITE: &str = "members.invite";
pub const MEMBERS_MANAGE: &str = "members.manage";
pub const POSITIONS_MANAGE: &str = "positions.manage";
pub const ROLES_MANAGE: &str = "roles.manage";
pub const ACCESS_MANAGE: &str = "access.manage";
pub const SECTION_VIEW: &str = "section.view";
pub const SECTION_CONFIGURE: &str = "section.configure";
pub const RECORDS_READ: &str = "records.read";
pub const RECORDS_CREATE: &str = "records.create";
pub const RECORDS_UPDATE: &str = "records.update";
pub const RECORDS_DELETE: &str = "records.delete";
pub const RECORDS_RESTORE: &str = "records.restore";
pub const RECORDS_REASSIGN: &str = "records.reassign";
pub const LOCKS_BREAK: &str = "locks.break";
pub const FIELD_READ: &str = "field.read";
pub const FIELD_WRITE: &str = "field.write";

pub fn known(atom: &str) -> bool {
    ATOMS.iter().any(|(a, _)| *a == atom)
}

/// May `atom` be given on `scope`? Workspace-wide atoms only on the workspace, record
/// atoms down to a collection, field atoms down to a field.
pub fn fits(atom: &str, scope: &Scope) -> bool {
    ATOMS
        .iter()
        .find(|(a, _)| *a == atom)
        .is_some_and(|(_, narrowest)| scope.level() <= *narrowest)
}
