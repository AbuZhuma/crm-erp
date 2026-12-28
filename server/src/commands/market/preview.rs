//! A build's summary for its card, its page and search (docs/072), counted from its
//! content when it is taken: the tree of sections with their pages and blocks, the
//! tables with their fields, and counts. The client draws the thumbnail from it, so a
//! thumbnail always matches what is inside.

use std::collections::HashMap;

use rusqlite::Connection;
use serde_json::{json, Value as Json};

use super::content::Content;
use crate::commands::block_defs::Shown;
use crate::commands::blocks::collection_fields;
use crate::commands::Env;
use crate::db::collections::{self, Collection};
use crate::db::transfer::Row;
use crate::error::ApiError;
use crate::fields::Field;
use crate::views::PageBlock;

/// Fields a table shows on its card at most, and columns a block.
const MAX_FIELDS: usize = 12;
const MAX_COLUMNS: usize = 6;

fn text<'r>(row: &'r Row, key: &str) -> &'r str {
    row.get(key).and_then(Json::as_str).unwrap_or_default()
}

fn titles<'f>(list: impl Iterator<Item = &'f Field>, max: usize) -> Vec<Json> {
    list.take(max).map(|f| json!(f.def.title)).collect()
}

struct Tables {
    fields: HashMap<String, Vec<Field>>,
}

impl Tables {
    fn read(conn: &Connection, env: &Env, ws: &str) -> Result<Self, ApiError> {
        let mut fields = HashMap::new();
        for c in collections::list(conn, ws)? {
            fields.insert(c.id.clone(), field_list(env, &c)?);
        }
        Ok(Tables { fields })
    }

    fn of(&self, id: &str) -> &[Field] {
        self.fields.get(id).map(Vec::as_slice).unwrap_or_default()
    }
}

fn field_list(env: &Env, c: &Collection) -> Result<Vec<Field>, ApiError> {
    Ok(collection_fields(&env.reg, c)?.list)
}

fn block(env: &Env, t: &Tables, b: &PageBlock) -> Json {
    match b {
        PageBlock::View(v) => {
            let kind = env
                .reg
                .views
                .get(&v.view)
                .map_or(v.view.as_str(), |x| x.view_kind.as_str());
            let all = t.of(&v.collection);
            let columns = match &v.columns {
                Some(ids) => titles(
                    ids.iter()
                        .filter_map(|id| all.iter().find(|f| f.id() == id)),
                    MAX_COLUMNS,
                ),
                None => titles(all.iter(), MAX_COLUMNS),
            };
            json!({ "kind": kind, "widget": false, "width": 4, "columns": columns })
        }
        PageBlock::Widget(w) => {
            let shown = Shown::of(&env.reg, w);
            let kind = shown.as_ref().map(|s| s.def.kind.clone());
            let title = match (&w.title, &shown) {
                (Some(t), _) => json!(t),
                (None, Some(s)) => json!(s.def.title),
                _ => Json::Null,
            };
            json!({ "kind": kind, "widget": true, "width": w.width, "title": title })
        }
    }
}

fn blocks_of(env: &Env, t: &Tables, raw: &str) -> Vec<Json> {
    serde_json::from_str::<Vec<PageBlock>>(raw)
        .unwrap_or_default()
        .iter()
        .map(|b| block(env, t, b))
        .collect()
}

/// Sections as a tree in their order: each after its parent, with its depth.
fn tree(rows: &[Row]) -> Vec<(&Row, usize)> {
    fn walk<'r>(
        rows: &'r [Row],
        parent: Option<&str>,
        depth: usize,
        out: &mut Vec<(&'r Row, usize)>,
    ) {
        let mut kids: Vec<&Row> = rows
            .iter()
            .filter(|r| r.get("parent_id").and_then(Json::as_str) == parent)
            .collect();
        kids.sort_by_key(|r| r.get("position").and_then(Json::as_i64).unwrap_or_default());
        for k in kids {
            out.push((k, depth));
            if depth < 8 {
                walk(rows, Some(text(k, "id")), depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(rows, None, 0, &mut out);
    out
}

fn rows<'c>(c: &'c Content, table: &str) -> &'c [Row] {
    c.tables.get(table).map(Vec::as_slice).unwrap_or_default()
}

fn structure(env: &Env, t: &Tables, c: &Content) -> Json {
    let pages = rows(c, "pages");
    let colls = rows(c, "collections");
    let mut block_count = 0;
    let sections: Vec<Json> = tree(rows(c, "sections"))
        .into_iter()
        .map(|(s, depth)| {
            let id = text(s, "id");
            let mut list: Vec<&Row> = pages
                .iter()
                .filter(|p| text(p, "section_id") == id)
                .collect();
            list.sort_by_key(|p| p.get("position").and_then(Json::as_i64).unwrap_or_default());
            let pages: Vec<Json> = list
                .iter()
                .map(|p| {
                    let blocks = blocks_of(env, t, text(p, "blocks"));
                    block_count += blocks.len();
                    json!({ "name": text(p, "name"), "blocks": blocks })
                })
                .collect();
            json!({
                "name": text(s, "name"),
                "category": text(s, "kind") == "category",
                "depth": depth,
                "pages": pages,
            })
        })
        .collect();
    let tables: Vec<Json> = colls
        .iter()
        .map(|r| {
            let all = t.of(text(r, "id"));
            json!({ "name": text(r, "name"), "fields": titles(all.iter(), MAX_FIELDS), "count": all.len() })
        })
        .collect();
    json!({
        "sections": sections,
        "tables": tables,
        "counts": {
            "sections": rows(c, "sections").len(),
            "tables": colls.len(),
            "pages": pages.len(),
            "blocks": block_count,
            "forms": rows(c, "forms").len(),
            "rules": rows(c, "rules").len(),
        },
    })
}

fn blocks(env: &Env, t: &Tables, c: &Content) -> Json {
    let list: Vec<Json> = c.blocks.iter().map(|b| block(env, t, b)).collect();
    let tables: Vec<Json> = c
        .slots
        .iter()
        .map(|s| {
            let all = t.of(&s.collection);
            let used = s
                .fields
                .iter()
                .filter_map(|f| all.iter().find(|x| x.id() == f.id));
            json!({ "name": s.name, "fields": titles(used, MAX_FIELDS), "count": s.fields.len() })
        })
        .collect();
    json!({
        "blocks": list,
        "tables": tables,
        "counts": { "blocks": c.blocks.len(), "tables": c.slots.len() },
    })
}

/// The summary of content just taken from the workspace `ws`.
pub fn of(conn: &Connection, env: &Env, ws: &str, c: &Content) -> Result<Json, ApiError> {
    if let Some(p) = &c.data {
        let tables: Vec<Json> = p
            .tables
            .iter()
            .map(|t| json!({ "name": t.name, "records": t.records.len() }))
            .collect();
        let records: usize = p.tables.iter().map(|t| t.records.len()).sum();
        return Ok(
            json!({ "tables": tables, "counts": { "tables": p.tables.len(), "records": records } }),
        );
    }
    let t = Tables::read(conn, env, ws)?;
    Ok(if c.kind == super::content::BLOCKS {
        blocks(env, &t, c)
    } else {
        structure(env, &t, c)
    })
}
