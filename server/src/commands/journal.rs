//! The journal as a member may see it: entries about things hidden from them are left
//! out, and fields they may not read are cut from `before` and `after`.

use rusqlite::Connection;
use serde_json::Value as Json;
use std::collections::HashMap;

use super::access::{cut_values, Access, Hidden};
use super::values::{self, Target};
use crate::access::atoms::{ACCESS_MANAGE, RECORDS_READ};
use crate::access::Scope;
use crate::db::changes::Change;
use crate::db::records::{self, Record};
use crate::error::ApiError;
use crate::packages::Registry;

/// The user field a field_add / field_update / field_remove entry is about.
fn field_of(c: &Change) -> Option<&str> {
    fn pick(v: &Option<Json>) -> Option<&str> {
        let v = v.as_ref()?;
        v["field"]["id"].as_str().or_else(|| v["id"].as_str())
    }
    pick(&c.after).or_else(|| pick(&c.before))
}

pub fn visible(
    conn: &Connection,
    reg: &Registry,
    a: &Access,
    items: Vec<Change>,
) -> Result<Vec<Change>, ApiError> {
    let ctx = Context::load(conn, reg, &a.ws.id, &items, false)?;
    Ok(ctx.visible(a, items))
}

/// What filtering a run of journal entries needs, read once: the collections they touch
/// and the records' owners, with the records themselves when asked for. The same context
/// then serves every member who gets these entries (real time, `live`).
pub struct Context {
    targets: HashMap<String, Target>,
    owners: HashMap<String, String>,
    records: HashMap<String, Record>,
}

impl Context {
    pub fn load(
        conn: &Connection,
        reg: &Registry,
        ws_id: &str,
        items: &[Change],
        with_records: bool,
    ) -> Result<Self, ApiError> {
        let mut wanted: HashMap<&str, Vec<&str>> = HashMap::new();
        for c in items {
            if let Some(coll) = c.collection_id.as_deref() {
                let ids = wanted.entry(coll).or_default();
                if c.entity == "record" && !ids.contains(&c.entity_id.as_str()) {
                    ids.push(&c.entity_id);
                }
            }
        }
        let mut ctx = Context {
            targets: HashMap::new(),
            owners: HashMap::new(),
            records: HashMap::new(),
        };
        for (coll, ids) in wanted {
            let Ok(t) = values::load(conn, reg, ws_id, coll) else {
                continue;
            };
            if with_records && !ids.is_empty() {
                for r in records::by_ids(conn, &t.schema, &ids)? {
                    ctx.owners.insert(r.id.clone(), r.owner.clone());
                    ctx.records.insert(r.id.clone(), r);
                }
            } else if !ids.is_empty() {
                ctx.owners
                    .extend(records::owners(conn, &t.schema.table, &ids)?);
            }
            ctx.targets.insert(coll.to_string(), t);
        }
        Ok(ctx)
    }

    fn hidden(&self, a: &Access, coll: &str) -> Option<Hidden> {
        let t = self.targets.get(coll)?;
        Some(a.hidden(coll, &t.schema, &t.coll.fields))
    }

    /// The entries the member may see, hidden fields cut from their values.
    pub fn visible(&self, a: &Access, items: Vec<Change>) -> Vec<Change> {
        let mut hidden: HashMap<String, Option<Hidden>> = HashMap::new();
        let manage = a.can(ACCESS_MANAGE, &Scope::Workspace);
        let mut out = Vec::with_capacity(items.len());
        for mut c in items {
            let coll = c.collection_id.clone().unwrap_or_default();
            let h = hidden
                .entry(coll.clone())
                .or_insert_with(|| self.hidden(a, &coll));
            let keep = match c.entity {
                "record" => self.sees_record(a, &coll, &c.entity_id),
                "collection" => {
                    a.sees_collection(&c.entity_id)
                        && !field_of(&c).is_some_and(|f| {
                            c.op.starts_with("field_") && h.as_ref().is_some_and(|h| h.hides(f))
                        })
                }
                "section" => a.sees_section(&c.entity_id),
                "rule" => c
                    .meta
                    .as_ref()
                    .and_then(|m| m["section"].as_str())
                    .is_some_and(|s| a.sees_section(s)),
                "assignment" | "grant" | "visibility_rule" => manage,
                _ => true,
            };
            if !keep {
                continue;
            }
            if c.entity == "record" {
                if let Some(h) = h {
                    for v in [&mut c.before, &mut c.after].into_iter().flatten() {
                        cut_values(v, h);
                    }
                }
            }
            out.push(c);
        }
        out
    }

    fn sees_record(&self, a: &Access, coll: &str, id: &str) -> bool {
        a.can(RECORDS_READ, &Scope::Collection(coll.to_string()))
            && self.owners.get(id).is_some_and(|o| a.sees_member(o))
    }

    /// A record as the member sees it now, if they see it (loaded `with_records`).
    pub fn record(&self, a: &Access, id: &str) -> Option<Record> {
        let mut r = self.records.get(id)?.clone();
        if !self.sees_record(a, &r.collection_id, id) {
            return None;
        }
        if let Some(h) = self.hidden(a, &r.collection_id) {
            a.cut_record(&mut r, &h);
        }
        Some(r)
    }

    /// Records handed away from an owner the member saw to one they do not see: they had
    /// the record on screen and should drop it. Nothing about records they never saw.
    pub fn lost(&self, a: &Access, items: &[Change]) -> Vec<String> {
        let mut out = Vec::new();
        for c in items {
            if c.entity != "record" || c.op != "reassign" {
                continue;
            }
            let coll = c.collection_id.as_deref().unwrap_or_default();
            let before = c.before.as_ref().and_then(|b| b["owner"].as_str());
            let saw = before.is_some_and(|o| a.sees_member(o))
                && a.can(RECORDS_READ, &Scope::Collection(coll.to_string()));
            if saw && !self.sees_record(a, coll, &c.entity_id) && !out.contains(&c.entity_id) {
                out.push(c.entity_id.clone());
            }
        }
        out
    }
}
