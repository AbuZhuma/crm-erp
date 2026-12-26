//! Collection commands: create (optionally with datasets), update, archive, restore.

use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Map, Value as Json};

use super::access::{self, Access, Need};
use super::records::{self as record_cmds, CreateInput as RecordInput};
use super::{
    check_revision, clean_name, place, values, Caller, Entry, Env, Journal, MAX_COLLECTIONS,
    MAX_OWN_TABLES,
};
use crate::access::atoms::SECTION_CONFIGURE;
use crate::access::Scope;
use crate::db::collections::{self, Collection, Own};
use crate::db::{self, new_id, sections};
use crate::error::ApiError;
use crate::packages::{own, Registry};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateInput {
    pub section_id: String,
    /// A package schema; none makes an empty own table (docs/056), which needs a name.
    pub schema: Option<String>,
    /// Defaults to the schema's title in the caller's language.
    pub name: Option<String>,
    pub position: Option<i64>,
    /// Datasets of this schema to add as the first records.
    #[serde(default)]
    pub datasets: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateInput {
    pub revision: i64,
    pub name: Option<String>,
    pub section_id: Option<String>,
    pub position: Option<i64>,
}

/// A collection the member sees.
pub fn find(conn: &Connection, a: &Access, id: &str) -> Result<Collection, ApiError> {
    a.find_collection(id)?;
    load(conn, &a.ws.id, id)
}

/// A collection as it is now, also one made in this transaction.
fn load(conn: &Connection, ws_id: &str, id: &str) -> Result<Collection, ApiError> {
    collections::get(conn, ws_id, id)?.ok_or_else(|| ApiError::not_found("collection"))
}

/// A live section the member may put collections into.
fn live_section(conn: &Connection, a: &Access, id: &str) -> Result<(), ApiError> {
    match sections::get(conn, &a.ws.id, id)?.filter(|_| a.sees_section(id)) {
        None => Err(ApiError::invalid("invalid_section", "no such section").field("section_id")),
        Some(s) if s.archived_at.is_some() => {
            Err(ApiError::invalid("invalid_section", "the section is archived").field("section_id"))
        }
        Some(s) if s.is_category() => Err(ApiError::invalid(
            "invalid_section",
            "a category holds only sections",
        )
        .field("section_id")),
        Some(_) => a
            .require(SECTION_CONFIGURE, &Scope::Section(id.to_string()))
            .map_err(|e| e.field("section_id")),
    }
}

pub fn create(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
    input: CreateInput,
) -> Result<Collection, ApiError> {
    let reg = &env.reg;
    let a = access::workspace(conn, env, caller, ws_id, Need::Write)?;
    let Some(schema_id) = input.schema.as_deref() else {
        return create_own(conn, j, reg, &a, input);
    };
    let schema = reg
        .schema(schema_id)
        .ok_or_else(|| ApiError::invalid("unknown_schema", "no such schema").field("schema"))?;
    for d in &input.datasets {
        match reg.datasets.get(d) {
            Some(ds) if ds.schema == schema.id => {}
            Some(_) => {
                return Err(ApiError::invalid(
                    "invalid_dataset",
                    format!("`{d}` is not a dataset of `{}`", schema.id),
                )
                .field("datasets"))
            }
            None => {
                return Err(
                    ApiError::invalid("invalid_dataset", format!("no dataset `{d}`"))
                        .field("datasets"),
                )
            }
        }
    }
    live_section(conn, &a, &input.section_id)?;
    let lang = caller.user.lang.as_deref().unwrap_or("ru");
    let name = clean_name(
        input.name.as_deref().unwrap_or(schema.title.get(lang)),
        "name",
    )?;
    let new = New {
        section_id: &input.section_id,
        schema: &schema.id,
        name,
        position: input.position,
        datasets: &input.datasets,
        own: false,
    };
    insert(conn, j, reg, &a, new)
}

/// An empty own table: its structure is made afterwards, field by field.
fn create_own(
    conn: &Connection,
    j: &mut Journal,
    reg: &Registry,
    a: &Access,
    input: CreateInput,
) -> Result<Collection, ApiError> {
    if !input.datasets.is_empty() {
        return Err(
            ApiError::invalid("invalid_dataset", "an own table has no datasets").field("datasets"),
        );
    }
    let name = clean_name(input.name.as_deref().unwrap_or_default(), "name")?;
    if collections::own_count(conn, &a.ws.id)? >= MAX_OWN_TABLES {
        return Err(ApiError::conflict(
            "limit_reached",
            format!("At most {MAX_OWN_TABLES} own tables in a workspace."),
        ));
    }
    live_section(conn, a, &input.section_id)?;
    let new = New {
        section_id: &input.section_id,
        schema: "",
        name,
        position: input.position,
        datasets: &[],
        own: true,
    };
    insert(conn, j, reg, a, new)
}

/// A collection to make; schema and datasets are known to exist and fit.
pub(super) struct New<'a> {
    pub section_id: &'a str,
    pub schema: &'a str,
    pub name: String,
    pub position: Option<i64>,
    pub datasets: &'a [String],
    /// An own table: `schema` is ignored, the table gets a structure of its own.
    pub own: bool,
}

/// Make a collection with its first records, without permission checks: the caller
/// checked. Also used by templates, inside their one transaction.
pub(super) fn insert(
    conn: &Connection,
    j: &mut Journal,
    reg: &Registry,
    a: &Access,
    new: New,
) -> Result<Collection, ApiError> {
    let ws_id = a.ws.id.as_str();
    if collections::count(conn, ws_id)? >= MAX_COLLECTIONS {
        return Err(ApiError::conflict(
            "limit_reached",
            format!("At most {MAX_COLLECTIONS} collections in a workspace."),
        ));
    }
    let mut siblings = collections::ids_in_section(conn, new.section_id)?;
    let at = place(new.position, siblings.len());
    let id = new_id();
    let schema_id = if new.own {
        own::schema_id(&id)
    } else {
        new.schema.to_string()
    };
    let c = Collection {
        id,
        workspace_id: ws_id.to_string(),
        section_id: new.section_id.to_string(),
        schema_id,
        name: new.name,
        position: at as i64,
        fields: Vec::new(),
        processes: Vec::new(),
        actions: Vec::new(),
        revision: 1,
        created_at: j.now,
        archived_at: None,
        own: new.own.then(|| Own {
            next: 1,
            ..Own::default()
        }),
    };
    collections::insert(conn, &c)?;
    if let Some(o) = &c.own {
        let schema = own::table_schema(&c, o)
            .ok_or_else(|| anyhow::anyhow!("own table {} has a broken structure", c.id))?;
        db::schema_sync::sync_own(conn, reg, &schema)?;
    }
    siblings.insert(at, c.id.clone());
    collections::set_positions(conn, &siblings)?;
    db::access::bump(conn, ws_id)?;
    let mut after = json!({ "name": c.name, "schema": c.schema_id, "section_id": c.section_id, "position": at });
    if c.own.is_some() {
        after["own"] = json!(true);
    }
    j.record(
        conn,
        ws_id,
        &a.member_id,
        Entry {
            entity: "collection",
            entity_id: &c.id,
            collection_id: Some(&c.id),
            op: "create",
            before: None,
            after: Some(after),
        },
    )?;
    let target = values::load(conn, reg, ws_id, &c.id)?;
    for d in new.datasets {
        for rec in &reg.datasets[d].records {
            let input = RecordInput {
                id: None,
                fields: rec.clone(),
                extra: Map::new(),
            };
            record_cmds::insert(conn, j, reg, a, &target, &input)?;
        }
    }
    load(conn, ws_id, &c.id)
}

pub fn update(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
    id: &str,
    input: UpdateInput,
) -> Result<Collection, ApiError> {
    let a = access::workspace(conn, env, caller, ws_id, Need::Write)?;
    let old = find(conn, &a, id)?;
    a.require(SECTION_CONFIGURE, &Scope::Collection(id.to_string()))?;
    check_revision(old.revision, input.revision)?;
    let name = match &input.name {
        Some(n) => clean_name(n, "name")?,
        None => old.name.clone(),
    };
    let section = input
        .section_id
        .clone()
        .unwrap_or_else(|| old.section_id.clone());
    if section != old.section_id {
        live_section(conn, &a, &section)?;
        db::access::bump(conn, ws_id)?;
    }
    let mut old_siblings = collections::ids_in_section(conn, &old.section_id)?;
    old_siblings.retain(|c| c != id);
    let mut new_siblings = if section == old.section_id {
        old_siblings.clone()
    } else {
        collections::ids_in_section(conn, &section)?
    };
    let at = match input.position {
        Some(_) => place(input.position, new_siblings.len()),
        None if section == old.section_id => (old.position as usize).min(new_siblings.len()),
        None => new_siblings.len(),
    };
    let (mut before, mut after) = (Map::new(), Map::new());
    for (key, b, n) in [
        ("name", json!(old.name), json!(name)),
        ("section_id", json!(old.section_id), json!(section)),
        ("position", json!(old.position), json!(at)),
    ] {
        if b != n {
            before.insert(key.into(), b);
            after.insert(key.into(), n);
        }
    }
    if after.is_empty() {
        return Ok(old);
    }
    collections::update(conn, id, &name, &section)?;
    new_siblings.insert(at, id.to_string());
    if section != old.section_id {
        collections::set_positions(conn, &old_siblings)?;
    }
    collections::set_positions(conn, &new_siblings)?;
    j.record(
        conn,
        ws_id,
        &a.member_id,
        Entry {
            entity: "collection",
            entity_id: id,
            collection_id: Some(id),
            op: "update",
            before: Some(Json::Object(before)),
            after: Some(Json::Object(after)),
        },
    )?;
    load(conn, ws_id, id)
}

pub fn set_archived(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
    id: &str,
    archive: bool,
) -> Result<Collection, ApiError> {
    let a = access::workspace(conn, env, caller, ws_id, Need::Write)?;
    let old = find(conn, &a, id)?;
    a.require(SECTION_CONFIGURE, &Scope::Collection(id.to_string()))?;
    match (archive, old.archived_at) {
        (true, Some(_)) => {
            return Err(ApiError::conflict(
                "already_archived",
                "The collection is already archived.",
            ))
        }
        (false, None) => {
            return Err(ApiError::conflict(
                "not_archived",
                "The collection is not archived.",
            ))
        }
        _ => {}
    }
    if !archive {
        live_section(conn, &a, &old.section_id)?;
    }
    collections::set_archived(conn, id, archive.then_some(j.now))?;
    j.record(
        conn,
        ws_id,
        &a.member_id,
        Entry {
            entity: "collection",
            entity_id: id,
            collection_id: Some(id),
            op: if archive { "archive" } else { "restore" },
            before: None,
            after: None,
        },
    )?;
    load(conn, ws_id, id)
}
