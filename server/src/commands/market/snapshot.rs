//! A build's content taken from a workspace (docs/072): the structure as a workspace file
//! keeps it, without records, people, files, the journal or what is archived. A section
//! is taken with its subsections; what it names outside itself refuses the snapshot,
//! since it would point at nothing where it is installed.

use std::collections::{BTreeMap, HashMap, HashSet};

use rusqlite::Connection;
use serde::Serialize;
use serde_json::{json, Value as Json};

use super::content::{Content, FORMAT, SECTION, SPACE};
use crate::access::atoms::{SECTION_CONFIGURE, WORKSPACE_EXPORT};
use crate::access::Scope;
use crate::commands::access::Access;
use crate::commands::transfer::export::{about_member, used};
use crate::commands::Env;
use crate::db::collections;
use crate::db::transfer::{self, Row, TABLES};
use crate::error::ApiError;

type Tables = BTreeMap<String, Vec<Row>>;

fn text<'r>(row: &'r Row, key: &str) -> &'r str {
    row.get(key).and_then(Json::as_str).unwrap_or_default()
}

fn archived(row: &Row) -> bool {
    row.get("archived_at").is_some_and(|v| !v.is_null())
}

/// Does any text of the row name one of `ids`, as an ID or as an own table's schema?
fn names_any<'i>(row: &Row, ids: &'i HashSet<String>) -> Option<&'i str> {
    let texts: Vec<&str> = row.values().filter_map(Json::as_str).collect();
    ids.iter()
        .find(|id| {
            let plain = id.replace('-', "");
            texts
                .iter()
                .any(|t| t.contains(id.as_str()) || t.contains(&plain))
        })
        .map(String::as_str)
}

/// Every structure row of the workspace but files and what is about one person.
fn all_rows(conn: &Connection, ws: &str) -> Result<Tables, ApiError> {
    let mut tables = Tables::new();
    for t in TABLES.iter().filter(|t| **t != "files") {
        let mut rows = transfer::rows(conn, t, ws)?;
        rows.retain(|r| !about_member(r));
        tables.insert(t.to_string(), rows);
    }
    Ok(tables)
}

/// Archived rows out, with whatever lives in them or names them.
fn drop_archived(tables: &mut Tables) {
    let mut gone: HashSet<String> = HashSet::new();
    for (table, link) in [
        ("sections", "parent_id"),
        ("collections", "section_id"),
        ("pages", "section_id"),
        ("forms", "collection_id"),
        ("positions", "parent_id"),
        ("roles", ""),
        ("rules", "section_id"),
    ] {
        let Some(rows) = tables.get_mut(table) else {
            continue;
        };
        loop {
            let before = gone.len();
            rows.retain(|r| {
                let out = archived(r) || (!link.is_empty() && gone.contains(text(r, link)));
                if out {
                    gone.insert(text(r, "id").to_string());
                }
                !out
            });
            if gone.len() == before {
                break;
            }
        }
    }
    for table in ["role_assignments", "grants", "visibility_rules"] {
        if let Some(rows) = tables.get_mut(table) {
            rows.retain(|r| names_any(r, &gone).is_none());
        }
    }
    for page in tables.get_mut("pages").into_iter().flatten() {
        let Ok(blocks) = serde_json::from_str::<Vec<Row>>(text(page, "blocks")) else {
            continue;
        };
        let kept: Vec<Row> = blocks
            .into_iter()
            .filter(|b| {
                let t = Json::Object(b.clone()).to_string();
                !gone.iter().any(|id| t.contains(id.as_str()))
            })
            .collect();
        page.insert("blocks".into(), json!(Json::from(kept).to_string()));
    }
    for rule in tables.get_mut("rules").into_iter().flatten() {
        rule.insert("stopped".into(), Json::Null);
    }
}

fn content(
    conn: &Connection,
    env: &Env,
    a: &Access,
    kind: &str,
    name: String,
    tables: Tables,
) -> Result<Content, ApiError> {
    let kept: HashSet<&str> = tables
        .get("collections")
        .into_iter()
        .flatten()
        .map(|r| text(r, "id"))
        .collect();
    let list: Vec<_> = collections::list(conn, &a.ws.id)?
        .into_iter()
        .filter(|c| kept.contains(c.id.as_str()))
        .collect();
    let (_, schemas) = used(env, &list);
    Ok(Content {
        format: FORMAT.into(),
        kind: kind.into(),
        name,
        workspace: a.ws.id.clone(),
        members: transfer::member_ids(conn, &a.ws.id)?,
        schemas,
        tables,
        blocks: Vec::new(),
        slots: Vec::new(),
        data: None,
    })
}

/// The whole workspace's structure.
pub fn space(conn: &Connection, env: &Env, a: &Access) -> Result<Content, ApiError> {
    a.require(WORKSPACE_EXPORT, &Scope::Workspace)?;
    let mut tables = all_rows(conn, &a.ws.id)?;
    drop_archived(&mut tables);
    content(conn, env, a, SPACE, a.ws.name.clone(), tables)
}

/// Something in the section that names something outside it.
#[derive(Serialize)]
struct Outside {
    table: String,
    name: String,
    names_table: String,
    names: String,
}

/// A section and its subsections, their tables, pages, forms and rules.
pub fn section(conn: &Connection, env: &Env, a: &Access, id: &str) -> Result<Content, ApiError> {
    let s = crate::commands::sections::find(conn, a, id)?;
    a.require(SECTION_CONFIGURE, &Scope::Section(id.to_string()))?;
    if s.archived_at.is_some() {
        return Err(ApiError::conflict(
            "section_archived",
            "The section is archived; restore it first.",
        ));
    }
    let mut all = all_rows(conn, &a.ws.id)?;
    drop_archived(&mut all);
    let mut inside: HashSet<String> = HashSet::from([id.to_string()]);
    loop {
        let before = inside.len();
        for r in all.get("sections").into_iter().flatten() {
            if inside.contains(text(r, "parent_id")) {
                inside.insert(text(r, "id").to_string());
            }
        }
        if inside.len() == before {
            break;
        }
    }
    let mut tables = Tables::new();
    let pick = |t: &str, keep: &dyn Fn(&Row) -> bool| -> Vec<Row> {
        all.get(t)
            .into_iter()
            .flatten()
            .filter(|r| keep(r))
            .cloned()
            .collect()
    };
    let mut sections = pick("sections", &|r| inside.contains(text(r, "id")));
    for r in sections.iter_mut().filter(|r| text(r, "id") == id) {
        r.insert("parent_id".into(), Json::Null);
    }
    tables.insert("sections".into(), sections);
    for t in ["collections", "pages", "rules"] {
        tables.insert(
            t.into(),
            pick(t, &|r| inside.contains(text(r, "section_id"))),
        );
    }
    let colls: HashSet<String> = tables["collections"]
        .iter()
        .map(|r| text(r, "id").to_string())
        .collect();
    tables.insert(
        "forms".into(),
        pick("forms", &|r| colls.contains(text(r, "collection_id"))),
    );
    outside(&all, &tables)?;
    content(conn, env, a, SECTION, s.name.clone(), tables)
}

/// Refuse when a row taken names a row of the workspace that was not taken.
fn outside(all: &Tables, taken: &Tables) -> Result<(), ApiError> {
    let mut whose: HashMap<String, (String, String)> = HashMap::new();
    for (table, rows) in all {
        for r in rows {
            let label = match text(r, "name") {
                "" => text(r, "id").to_string(),
                n => n.to_string(),
            };
            whose.insert(text(r, "id").to_string(), (table.clone(), label));
        }
    }
    let mut out: HashSet<String> = whose.keys().cloned().collect();
    for r in taken.values().flatten() {
        out.remove(text(r, "id"));
    }
    let mut found = Vec::new();
    for (table, rows) in taken {
        for r in rows {
            if let Some(other) = names_any(r, &out) {
                let (names_table, names) = whose[other].clone();
                found.push(Outside {
                    table: table.clone(),
                    name: text(r, "name").to_string(),
                    names_table,
                    names,
                });
            }
        }
    }
    if found.is_empty() {
        return Ok(());
    }
    Err(ApiError::invalid(
        "names_outside",
        "Something in the section names something outside it; a build of it would point at nothing.",
    )
    .details(json!({ "problems": found })))
}
