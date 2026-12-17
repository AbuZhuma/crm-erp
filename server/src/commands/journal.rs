//! The journal as a member may see it: entries about things hidden from them are left
//! out, and fields they may not read are cut from `before` and `after`.

use rusqlite::Connection;
use serde_json::Value as Json;
use std::collections::HashMap;

use super::access::{cut_values, Access, Hidden};
use super::values;
use crate::access::atoms::{ACCESS_MANAGE, RECORDS_READ};
use crate::access::Scope;
use crate::db::changes::Change;
use crate::db::records;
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
    let mut hidden: HashMap<String, Hidden> = HashMap::new();
    let mut owners: HashMap<String, String> = HashMap::new();
    let mut wanted: HashMap<&str, Vec<&str>> = HashMap::new();
    for c in &items {
        if let Some(coll) = c.collection_id.as_deref() {
            wanted.entry(coll).or_default();
            if c.entity == "record" {
                wanted.entry(coll).or_default().push(&c.entity_id);
            }
        }
    }
    for (coll, ids) in wanted {
        let Ok(t) = values::load(conn, reg, &a.ws.id, coll) else {
            continue;
        };
        hidden.insert(coll.to_string(), a.hidden(coll, &t.schema, &t.coll.fields));
        if !ids.is_empty() {
            owners.extend(records::owners(conn, &t.schema.table, &ids)?);
        }
    }
    let manage = a.can(ACCESS_MANAGE, &Scope::Workspace);
    let mut out = Vec::with_capacity(items.len());
    for mut c in items {
        let coll = c.collection_id.clone().unwrap_or_default();
        let keep = match c.entity {
            "record" => {
                a.can(RECORDS_READ, &Scope::Collection(coll.clone()))
                    && owners.get(&c.entity_id).is_some_and(|o| a.sees_member(o))
            }
            "collection" => {
                a.sees_collection(&c.entity_id)
                    && !field_of(&c).is_some_and(|f| {
                        c.op.starts_with("field_") && hidden.get(&coll).is_some_and(|h| h.hides(f))
                    })
            }
            "section" => a.sees_section(&c.entity_id),
            "assignment" | "grant" | "visibility_rule" => manage,
            _ => true,
        };
        if !keep {
            continue;
        }
        if c.entity == "record" {
            if let Some(h) = hidden.get(&coll) {
                for v in [&mut c.before, &mut c.after].into_iter().flatten() {
                    cut_values(v, h);
                }
            }
        }
        out.push(c);
    }
    Ok(out)
}
