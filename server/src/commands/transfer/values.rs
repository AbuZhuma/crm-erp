//! Record values of a loaded file (docs/046): IDs in them replaced by field type, then
//! each value checked by its type as a saved one is. A reference to a record the file
//! does not have, or of a table it may not point to, is cleared and counted.

use std::collections::{HashMap, HashSet};

use rusqlite::types::Value as Sql;
use serde_json::{Map, Value as Json};

use super::format::{Line, Problems};
use super::remap::Ids;
use crate::commands::values::Target;
use crate::fields::{is_empty, Field};
use crate::packages::Registry;

/// What the records of a file are checked against.
pub struct Known<'a> {
    pub reg: &'a Registry,
    pub ids: &'a Ids,
    /// Old record ID → old collection ID.
    pub records: &'a HashMap<String, String>,
    /// Old collection ID → schema.
    pub schemas: &'a HashMap<String, String>,
    /// Old collection ID → interfaces of the core an own table declares (docs/068).
    pub implements: &'a HashMap<String, Vec<String>>,
    /// Old IDs of the files the file brought.
    pub files: &'a HashSet<String>,
}

/// A record ready to be written.
pub struct Ready {
    pub values: Vec<Sql>,
    pub extra: String,
    /// Schema field values after replacement, for the states of processes.
    pub fields: Map<String, Json>,
}

impl Known<'_> {
    fn reference(&self, target: &str, old: &str) -> Option<String> {
        let coll = self.records.get(old)?;
        let schema = self.schemas.get(coll)?;
        let declared = self
            .implements
            .get(coll)
            .is_some_and(|l| l.iter().any(|i| i == target));
        if !self.reg.fits(schema, target) && !declared {
            return None;
        }
        self.ids.get(old).map(str::to_string)
    }

    fn files(&self, v: &Json) -> Json {
        let kept: Vec<Json> = v
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|f| {
                let old = f["id"].as_str()?;
                let new = self.ids.get(old).filter(|_| self.files.contains(old))?;
                let mut f = f.clone();
                f["id"] = Json::String(new.to_string());
                Some(f)
            })
            .collect();
        if kept.is_empty() {
            Json::Null
        } else {
            Json::Array(kept)
        }
    }

    /// The value with its IDs replaced; `cleared` counts a reference that was dropped.
    fn replace(&self, f: &Field, v: Json, cleared: &mut u64) -> Json {
        if is_empty(&v) {
            return Json::Null;
        }
        if let Some(target) = f.ty.target() {
            let new = v.as_str().and_then(|old| self.reference(target, old));
            if new.is_none() {
                *cleared += 1;
            }
            return new.map_or(Json::Null, Json::String);
        }
        if f.ty.is_member() {
            return Json::String(self.ids.member().to_string());
        }
        if f.ty.is_file() {
            return self.files(&v);
        }
        v
    }

    /// One record of `t`; problems go to `p` under `at`, cleared references by field.
    pub fn record(
        &self,
        t: &Target,
        line: Line,
        at: &str,
        p: &mut Problems,
        cleared: &mut HashMap<String, u64>,
    ) -> Option<Ready> {
        let Line {
            mut fields, extra, ..
        } = line;
        let mut ready = Ready {
            values: Vec::new(),
            extra: String::new(),
            fields: Map::new(),
        };
        let mut ok = true;
        for f in &t.schema.fields {
            let n = cleared.entry(f.id().to_string()).or_default();
            let v = self.replace(f, fields.remove(f.id()).unwrap_or(Json::Null), n);
            match f.to_columns(&v) {
                Ok(Some(cols)) => ready.values.extend(cols),
                Ok(None) => ready
                    .values
                    .extend(f.ty.columns().iter().map(|_| Sql::Null)),
                Err(e) => {
                    p.add(format!("{at}, field `{}`", f.id()), e.message);
                    ok = false;
                }
            }
            ready.fields.insert(f.id().to_string(), v);
        }
        for key in fields.keys() {
            p.add(at, format!("field `{key}` is not in the schema"));
            ok = false;
        }
        let mut out = Map::new();
        for f in &t.user_fields {
            let Some(v) = extra.get(f.id()) else { continue };
            let n = cleared.entry(f.id().to_string()).or_default();
            match f.canonical(&self.replace(f, v.clone(), n)) {
                Ok(Json::Null) => {}
                Ok(v) => {
                    out.insert(f.id().to_string(), v);
                }
                Err(e) => {
                    p.add(format!("{at}, field `{}`", f.id()), e.message);
                    ok = false;
                }
            }
        }
        ready.extra = Json::Object(out).to_string();
        ok.then_some(ready)
    }
}
