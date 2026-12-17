//! Access rules (docs/006): what a member may do and whose records they see. Pure logic
//! over [`Data`]; the database layer loads it, the command layer asks it.
//!
//! - [`atoms`]: the permissions of the platform and where each may be given.
//! - [`rights`]: grants and roles → may this member do this here; `explain` says why.
//! - [`visibility`]: the hierarchy and point rules → whose records are visible.
//! - [`Cache`]: snapshots by workspace, valid while its `access_version` stays the same.

pub mod atoms;
pub mod explain;
pub mod model;
pub mod rights;
pub mod visibility;

pub use model::{Data, Scope, Subject, Target};
pub use rights::{Rights, Snapshot};

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Snapshots are small; past this many workspaces the cache simply starts over.
const CACHE_MAX: usize = 10_000;

/// Access snapshots of workspaces. A snapshot is valid for exactly one `access_version`;
/// every change of members, positions, roles, grants, rules or structure raises it.
#[derive(Default)]
pub struct Cache {
    map: Mutex<HashMap<String, Arc<Snapshot>>>,
}

impl Cache {
    pub fn get(&self, workspace: &str, version: i64) -> Option<Arc<Snapshot>> {
        let map = self.map.lock().unwrap_or_else(|e| e.into_inner());
        map.get(workspace).filter(|s| s.version == version).cloned()
    }

    /// Only snapshots of committed data belong here, see `commands::access`.
    pub fn put(&self, workspace: &str, snap: Arc<Snapshot>) {
        let mut map = self.map.lock().unwrap_or_else(|e| e.into_inner());
        if map.len() >= CACHE_MAX && !map.contains_key(workspace) {
            map.clear();
        }
        let newer = map.get(workspace).is_none_or(|s| s.version < snap.version);
        if newer {
            map.insert(workspace.to_string(), snap);
        }
    }
}

#[cfg(test)]
mod tests;
