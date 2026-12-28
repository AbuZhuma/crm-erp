//! A checked workspace file written as a new workspace (docs/046), in one transaction:
//! the copy appears whole or not at all. Its journal starts with one entry; rules start
//! reading after it, so loaded records do not set them off; timed steps of processes
//! start counting from now.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader};

use rusqlite::Connection;
use serde::Serialize;
use serde_json::{json, Value as Json};
use zip::ZipArchive;

use super::export::about_member;
use super::format::{Line, Problems};
use super::open::Opened;
use super::remap::{Ids, LINKS, MEMBER_COLUMNS, VERBATIM};
use super::values::Known;
use crate::commands::{states, timers, values, workspaces as ws_cmd, Caller, Entry, Env, Journal};
use crate::db::transfer::{self, Columns, Imported as NewRecord, Row, TABLES};
use crate::db::workspaces::{self, Workspace};
use crate::db::{collections, members, rules as db_rules, schema_sync};
use crate::error::ApiError;
use crate::packages::own;

/// References cleared in one field of one collection.
#[derive(Serialize)]
pub struct Cleared {
    pub collection: String,
    pub name: String,
    pub field: String,
    pub count: u64,
}

#[derive(Serialize)]
pub struct Imported {
    pub workspace: Workspace,
    pub records: u64,
    pub files: usize,
    /// References to records the file does not have, cleared.
    pub cleared: Vec<Cleared>,
}

/// A structure row with its IDs replaced; `None` if a link leads out of the file.
fn row(ids: &Ids, table: &str, old: &Row, now: i64) -> Result<Row, String> {
    let mut out = Row::new();
    for (k, v) in old {
        let link = LINKS.contains(&(table, k.as_str()));
        let member = MEMBER_COLUMNS.contains(&(table, k.as_str()));
        let new = match v {
            Json::String(s) if k == "id" || link => match ids.get(s) {
                Some(new) => Json::String(new.to_string()),
                None => return Err(format!("`{k}` leads to something not in the file")),
            },
            Json::String(_) if member => Json::String(ids.member().to_string()),
            Json::String(s) if !VERBATIM.contains(&k.as_str()) => Json::String(ids.text(s)),
            other => other.clone(),
        };
        out.insert(k.clone(), new);
    }
    if table == "rules" {
        out.insert("enabled_at".into(), json!(now));
    }
    Ok(out)
}

pub(super) fn structure(
    conn: &Connection,
    o: &Opened,
    ws: &str,
    now: i64,
    p: &mut Problems,
) -> Result<(), ApiError> {
    conn.execute_batch("PRAGMA defer_foreign_keys = ON")?;
    let columns = Columns::read(conn)?;
    for table in TABLES {
        let rows = o
            .structure
            .tables
            .get(*table)
            .map(Vec::as_slice)
            .unwrap_or_default();
        for (n, old) in rows.iter().enumerate() {
            if about_member(old) {
                continue;
            }
            let at = format!("{table}.{n}");
            let unknown = columns.unknown(table, old);
            if !unknown.is_empty() {
                p.add(&at, format!("unknown columns: {}", unknown.join(", ")));
                continue;
            }
            match row(&o.ids, table, old, now) {
                Ok(new) => {
                    if let Err(e) = transfer::insert_row(conn, &columns, table, ws, &new) {
                        p.add(&at, e);
                    }
                }
                Err(e) => p.add(&at, e),
            }
        }
    }
    Ok(())
}

fn files_size(o: &Opened) -> i64 {
    o.structure
        .tables
        .get("files")
        .into_iter()
        .flatten()
        .filter_map(|r| r.get("size").and_then(Json::as_i64))
        .sum()
}

/// The data tables of the own tables loaded, made before their records are written.
/// Only the collections in `only`, when given: a section installed into a workspace
/// leaves the tables there alone.
pub(super) fn own_tables(
    conn: &Connection,
    env: &Env,
    ws: &str,
    only: Option<&HashSet<String>>,
    p: &mut Problems,
) -> Result<(), ApiError> {
    for c in collections::list(conn, ws)? {
        if only.is_some_and(|o| !o.contains(&c.id)) {
            continue;
        }
        let Some(own) = &c.own else {
            continue;
        };
        match own::table_schema(&c, own) {
            Some(schema) => schema_sync::sync_own(conn, &env.reg, &schema)?,
            None => p.add(format!("collection {}", c.id), "fields do not read"),
        }
    }
    Ok(())
}

struct Counts {
    records: u64,
    cleared: Vec<Cleared>,
}

/// Pass two over the records: each written, and its timed steps put in the queue.
fn records(
    conn: &Connection,
    env: &Env,
    o: &Opened,
    ws: &str,
    now: i64,
    p: &mut Problems,
) -> Result<Counts, ApiError> {
    let collections = o
        .structure
        .tables
        .get("collections")
        .cloned()
        .unwrap_or_default();
    // Old collection ID → schema ID as written: an own table's has its new ID in it.
    let schemas: HashMap<String, String> = collections
        .iter()
        .filter_map(|c| {
            Some((
                c["id"].as_str()?.to_string(),
                o.ids.text(c["schema_id"].as_str()?),
            ))
        })
        .collect();
    let implements: HashMap<String, Vec<String>> = collections
        .iter()
        .filter_map(|c| {
            let own: serde_json::Value = serde_json::from_str(c["own"].as_str()?).ok()?;
            let list = own["implements"].as_array()?;
            let list = list.iter().filter_map(|i| Some(i.as_str()?.to_string()));
            Some((c["id"].as_str()?.to_string(), list.collect()))
        })
        .collect();
    let files: HashSet<String> = o
        .structure
        .tables
        .get("files")
        .into_iter()
        .flatten()
        .filter_map(|r| Some(r.get("id")?.as_str()?.to_string()))
        .collect();
    let known = Known {
        reg: &env.reg,
        ids: &o.ids,
        records: &o.records,
        schemas: &schemas,
        implements: &implements,
        files: &files,
    };
    let mut counts = Counts {
        records: 0,
        cleared: Vec::new(),
    };
    if o.parts.is_empty() {
        return Ok(counts);
    }
    let file = File::open(&o.path).map_err(|e| anyhow::anyhow!("import file: {e}"))?;
    let mut zip = ZipArchive::new(file).map_err(|e| anyhow::anyhow!("import file: {e}"))?;
    for old in schemas.keys() {
        let (Some(new), Some(part)) = (o.ids.get(old), o.parts.get(old)) else {
            continue;
        };
        let t = values::load(conn, &env.reg, ws, new)?;
        let leading = states::leading(&env.reg, &t);
        let mut cleared = HashMap::new();
        let e = zip
            .by_name(part)
            .map_err(|e| anyhow::anyhow!("{part}: {e}"))?;
        for (n, line) in BufReader::new(e).lines().enumerate() {
            let line = line.map_err(|e| anyhow::anyhow!("{part}: {e}"))?;
            let at = format!("{part} line {}", n + 1);
            let line: Line =
                serde_json::from_str(&line).map_err(|e| anyhow::anyhow!("{at}: {e}"))?;
            let id = o.ids.get(&line.id).unwrap_or_default().to_string();
            let (created_at, updated_at, deleted_at) =
                (line.created_at, line.updated_at, line.deleted_at);
            let Some(ready) = known.record(&t, line, &at, p, &mut cleared) else {
                continue;
            };
            transfer::insert_record(
                conn,
                &t.schema,
                &NewRecord {
                    id: &id,
                    workspace_id: ws,
                    collection_id: new,
                    member_id: o.ids.member(),
                    created_at,
                    updated_at,
                    deleted_at,
                    values: ready.values,
                    extra: ready.extra,
                },
            )?;
            counts.records += 1;
            if deleted_at.is_some() {
                continue;
            }
            for proc in &leading {
                if let Some(state) = ready.fields.get(&proc.field).and_then(Json::as_str) {
                    timers::entered(conn, &t, &id, proc, state, now)?;
                }
            }
        }
        for (field, count) in cleared.into_iter().filter(|(_, n)| *n > 0) {
            counts.cleared.push(Cleared {
                collection: new.to_string(),
                name: t.coll.name.clone(),
                field,
                count,
            });
        }
    }
    Ok(counts)
}

/// Write the opened file as a new workspace named `name`, owned by the caller.
pub fn write(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    o: &Opened,
    name: String,
    from: Json,
) -> Result<Imported, ApiError> {
    let fresh = &o.fresh;
    ws_cmd::check_limit(conn, &caller.user.public_id, env.max_own_workspaces)?;
    let ws = Workspace {
        id: fresh.workspace.clone(),
        name,
        owner_user_id: caller.user.public_id.clone(),
        revision: 1,
        last_seq: 0,
        created_at: j.now,
        archived_at: None,
        access_version: 0,
    };
    workspaces::insert(conn, &ws)?;
    members::insert(conn, &fresh.member, &ws.id, &caller.user.public_id, j.now)?;
    let entry = Entry {
        entity: "workspace",
        entity_id: &ws.id,
        collection_id: None,
        op: "create",
        before: None,
        after: Some(json!({ "name": ws.name })),
    };
    j.record_with(conn, &ws.id, &fresh.member, entry, Some(from))?;
    let mut p = Problems::default();
    structure(conn, o, &ws.id, j.now, &mut p)?;
    if files_size(o) as u64 > env.files.max_workspace {
        p.add(
            "files",
            format!(
                "more than the {} MB of files a workspace keeps",
                env.files.max_workspace / 1024 / 1024
            ),
        );
    }
    if p.is_empty() {
        own_tables(conn, env, &ws.id, None, &mut p)?;
        for m in crate::commands::own_logic::problems(conn, &env.reg, &ws.id)? {
            p.add("own processes, actions and rules", m);
        }
    }
    let counts = if p.is_empty() {
        records(conn, env, o, &ws.id, j.now, &mut p)?
    } else {
        Counts {
            records: 0,
            cleared: Vec::new(),
        }
    };
    if !p.is_empty() {
        return Err(p.into_error());
    }
    let seq = workspaces::get(conn, &ws.id)?.map_or(0, |w| w.last_seq);
    transfer::start_rules_after(conn, &ws.id, seq)?;
    for r in db_rules::list(conn, &ws.id)? {
        timers::plan_schedule(conn, &env.reg, &r, j.now)?;
    }
    Ok(Imported {
        workspace: workspaces::get(conn, &ws.id)?
            .ok_or_else(|| ApiError::not_found("workspace"))?,
        records: counts.records,
        files: o.structure.tables.get("files").map_or(0, Vec::len),
        cleared: counts.cleared,
    })
}
