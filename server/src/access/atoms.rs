//! Permission atoms of the platform (docs/006, docs/013), those of process steps:
//! `process.<process>.<step>`, with `process.<process>.*` and `process.*` for many at
//! once (docs/021), and those of actions: `action.<action>` and `action.*` (docs/023).
//! Step and action atoms come from the loaded packages.

use super::model::Scope;
use crate::packages::own_logic::{self, is_own_id};
use crate::packages::Registry;
use crate::process::action::{ALL_ACTIONS, ATOM_PREFIX as ACTION_PREFIX};
use crate::process::{split_atom, ALL_STEPS};

/// The narrowest object of a process step's atom.
const STEP_LEVEL: u8 = 2;

/// An atom and the narrowest object it can be given on.
pub const ATOMS: &[(&str, u8)] = &[
    ("workspace.configure", 0),
    // The whole workspace into a file, or a copy of it (docs/046).
    ("workspace.export", 0),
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
pub const WORKSPACE_EXPORT: &str = "workspace.export";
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

/// The narrowest object `atom` can be given on, if the atom exists. Steps taken by the
/// server when their time comes (`after`) have no atom: nobody takes them.
pub fn narrowest(reg: &Registry, atom: &str) -> Option<u8> {
    if let Some((_, level)) = ATOMS.iter().find(|(a, _)| *a == atom) {
        return Some(*level);
    }
    if atom == ALL_STEPS || atom == ALL_ACTIONS {
        return Some(STEP_LEVEL);
    }
    if let Some(action) = atom.strip_prefix(ACTION_PREFIX) {
        let known = reg.actions.contains_key(action) || is_own_id(action, own_logic::ACTION_PREFIX);
        return known.then_some(STEP_LEVEL);
    }
    let (process, step) = split_atom(atom)?;
    // Own processes and actions live in workspaces (docs/058): their atoms are known by
    // their form; one naming a detail that is gone gives nothing.
    if is_own_id(process, own_logic::PROCESS_PREFIX) {
        return Some(STEP_LEVEL);
    }
    let p = reg.processes.get(process)?;
    (step == "*" || p.transition(step).is_some_and(|t| !t.is_timed())).then_some(STEP_LEVEL)
}

pub fn known(reg: &Registry, atom: &str) -> bool {
    narrowest(reg, atom).is_some()
}

/// May `atom` be given on `scope`? Workspace-wide atoms only on the workspace, record
/// atoms and steps down to a collection, field atoms down to a field.
pub fn fits(reg: &Registry, atom: &str, scope: &Scope) -> bool {
    narrowest(reg, atom).is_some_and(|n| scope.level() <= n)
}

/// Every atom that can be given: the platform's, then `process.*`, and per process its
/// `*` and its steps, then `action.*` and each action.
pub fn all(reg: &Registry) -> Vec<(String, u8)> {
    let mut out: Vec<(String, u8)> = ATOMS.iter().map(|(a, l)| (a.to_string(), *l)).collect();
    if !reg.processes.is_empty() {
        out.push((ALL_STEPS.to_string(), STEP_LEVEL));
    }
    for p in reg.processes.values() {
        out.push((p.all_atom(), STEP_LEVEL));
        for t in p.transitions.iter().filter(|t| !t.is_timed()) {
            out.push((p.atom(&t.id), STEP_LEVEL));
        }
    }
    if !reg.actions.is_empty() {
        out.push((ALL_ACTIONS.to_string(), STEP_LEVEL));
    }
    for a in reg.actions.values() {
        out.push((a.atom(), STEP_LEVEL));
    }
    out
}
