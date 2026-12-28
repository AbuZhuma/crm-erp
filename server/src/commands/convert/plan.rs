//! What a workspace leaving the packages becomes, worked out before anything is written:
//! the own schema of each table that moves, the own ID of each package process and action
//! attached to it, and where a reference to a package schema points from now on.

use serde_json::Value as Json;
use std::collections::BTreeMap;

use crate::db::collections::Collection;
use crate::error::ApiError;
use crate::packages::own_logic::{new_id, ACTION_PREFIX, PROCESS_PREFIX};
use crate::packages::{own, Registry};
use crate::wiki::core_interface;

pub(super) struct Plan<'a> {
    pub reg: &'a Registry,
    /// Every collection of the workspace as it was, archived ones too.
    pub all: &'a [Collection],
    /// Collections leaving a package schema: ID → own schema ID.
    pub moving: BTreeMap<String, String>,
    /// (collection ID, package process) → own process ID.
    pub processes: BTreeMap<(String, String), String>,
    /// (collection ID, package action) → own action ID.
    pub actions: BTreeMap<(String, String), String>,
}

pub(super) fn cannot(message: String) -> ApiError {
    ApiError::conflict("cannot_convert", message)
}

impl<'a> Plan<'a> {
    pub fn new(reg: &'a Registry, all: &'a [Collection]) -> Result<Self, ApiError> {
        let mut plan = Plan {
            reg,
            all,
            moving: BTreeMap::new(),
            processes: BTreeMap::new(),
            actions: BTreeMap::new(),
        };
        for c in all.iter().filter(|c| c.own.is_none()) {
            if reg.schema(&c.schema_id).is_none() {
                return Err(cannot(format!(
                    "table «{}»: no schema `{}` in this server",
                    c.name, c.schema_id
                )));
            }
            plan.moving.insert(c.id.clone(), own::schema_id(&c.id));
            for p in c.processes.iter().filter(|p| p.def.is_none()) {
                let key = (c.id.clone(), p.process.clone());
                plan.processes.insert(key, new_id(PROCESS_PREFIX));
            }
            for a in c.actions.iter().filter(|a| a.def.is_none()) {
                let key = (c.id.clone(), a.action.clone());
                plan.actions.insert(key, new_id(ACTION_PREFIX));
            }
        }
        Ok(plan)
    }

    /// The schema a collection has once the workspace moved.
    pub fn schema_of(&self, coll_id: &str) -> Option<String> {
        self.moving.get(coll_id).cloned().or_else(|| {
            self.all
                .iter()
                .find(|c| c.id == coll_id)
                .map(|c| c.schema_id.clone())
        })
    }

    /// Where a reference from `from` to `target` points: a package schema becomes the own
    /// table made of it in the same section, else the only one in the workspace, else an
    /// interface of the core the schema implements. Anything else stays.
    pub fn target(&self, from: &Collection, target: &str) -> Result<String, ApiError> {
        let Some(schema) = self.reg.schema(target) else {
            return Ok(target.to_string());
        };
        let made: Vec<&Collection> = self.all.iter().filter(|c| c.schema_id == target).collect();
        let here: Vec<&&Collection> = made
            .iter()
            .filter(|c| c.section_id == from.section_id)
            .collect();
        let one = match (here.as_slice(), made.as_slice()) {
            ([c], _) => Some(**c),
            ([], [c]) => Some(*c),
            _ => None,
        };
        if let Some(id) = one.and_then(|c| self.moving.get(&c.id)) {
            return Ok(id.clone());
        }
        schema
            .implements
            .iter()
            .find(|i| core_interface(i))
            .cloned()
            .ok_or_else(|| {
                cannot(format!(
                    "table «{}»: a reference to `{target}` has no table to point to",
                    from.name
                ))
            })
    }

    /// The own process a package process becomes on one of `colls`: the first of them it
    /// leads.
    pub fn process_on(&self, colls: &[&str], process: &str) -> Option<String> {
        colls
            .iter()
            .find_map(|c| self.processes.get(&(c.to_string(), process.to_string())))
            .cloned()
    }

    /// A file of a package detail with the names it gives replaced: package processes by
    /// the own ones on `colls`, package schemas by where a reference from `from` points.
    pub fn rename(
        &self,
        file: &mut Json,
        from: &Collection,
        colls: &[&str],
    ) -> Result<(), ApiError> {
        match file {
            Json::String(s) => {
                if self.reg.processes.contains_key(s.as_str()) {
                    if let Some(id) = self.process_on(colls, s) {
                        *s = id;
                    }
                } else if self.reg.schema(s).is_some() {
                    *s = self.target(from, s)?;
                }
            }
            Json::Array(list) => {
                for v in list {
                    self.rename(v, from, colls)?;
                }
            }
            Json::Object(map) => {
                for v in map.values_mut() {
                    self.rename(v, from, colls)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// `targets` of a rule or action file: each key with the schema of its table.
    pub fn targets_file(&self, bound: &BTreeMap<String, String>) -> Json {
        let list: Vec<Json> = bound
            .iter()
            .map(|(key, id)| {
                let schema = self.schema_of(id).unwrap_or_default();
                serde_json::json!({ "key": key, "requires": [schema] })
            })
            .collect();
        Json::Array(list)
    }
}
