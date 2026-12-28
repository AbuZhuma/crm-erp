//! A data package taken from a workspace (docs/079, part 1): the records of the section's
//! tables, and the workspace's records named by ID, each table with the interfaces it
//! implements and the fields playing their parts.

use std::collections::BTreeMap;

use rusqlite::Connection;
use serde_json::{Map, Value as Json};

use super::{Pack, Rec, Table, MAX_RECORDS};
use crate::commands::access::Access;
use crate::commands::transfer::format::FieldSig;
use crate::commands::Env;
use crate::db::collections::{self, Collection};
use crate::db::record_list::{self, Deleted, ListQuery};
use crate::db::records;
use crate::error::ApiError;
use crate::packages::{own, Schema};

fn table(
    env: &Env,
    c: &Collection,
    schema: &Schema,
    records: Vec<Rec>,
    interface: Option<String>,
) -> Table {
    let mut roles = BTreeMap::new();
    for i in &schema.implements {
        let Some(iface) = env.reg.interfaces.get(i) else {
            continue;
        };
        for need in &iface.fields {
            if let Some(f) = schema.field_for(need) {
                roles.insert(format!("{i}.{}", need.id), f.id().to_string());
            }
        }
    }
    Table {
        key: c.id.clone(),
        name: c.name.clone(),
        interface,
        implements: schema.implements.clone(),
        roles,
        fields: schema
            .fields
            .iter()
            .map(|f| FieldSig {
                id: f.id().to_string(),
                type_id: f.def.type_id.clone(),
            })
            .collect(),
        titles: schema
            .fields
            .iter()
            .map(|f| (f.id().to_string(), f.def.title.clone()))
            .collect(),
        records,
    }
}

fn values(fields: Map<String, Json>) -> Map<String, Json> {
    fields.into_iter().filter(|(_, v)| !v.is_null()).collect()
}

fn all(conn: &Connection, schema: &Schema, c: &Collection) -> Result<Vec<Rec>, ApiError> {
    let q = ListQuery {
        collection_id: c.id.clone(),
        filters: Vec::new(),
        sort: None,
        desc: false,
        after: None,
        limit: MAX_RECORDS + 1,
        deleted: Deleted::Exclude,
        owners: None,
    };
    Ok(record_list::list(conn, schema, &q)?
        .into_iter()
        .map(|r| Rec {
            id: r.id,
            fields: values(r.fields),
        })
        .collect())
}

fn too_many() -> ApiError {
    ApiError::invalid(
        "too_large",
        format!("A data package holds at most {MAX_RECORDS} records."),
    )
    .field("from")
}

/// The section's tables with records, and the workspace's records listed in `extra`.
pub fn take(
    conn: &Connection,
    env: &Env,
    a: &Access,
    section: &str,
    extra: &[String],
) -> Result<Pack, ApiError> {
    let colls: Vec<Collection> = collections::list(conn, &a.ws.id)?
        .into_iter()
        .filter(|c| c.archived_at.is_none() && a.sees_collection(&c.id))
        .collect();
    if !colls.iter().any(|c| c.section_id == section) {
        crate::db::sections::get(conn, &a.ws.id, section)?
            .ok_or_else(|| ApiError::not_found("section").field("from.section"))?;
    }
    let mut tables = Vec::new();
    let mut count = 0;
    for c in colls.iter().filter(|c| c.section_id == section) {
        let schema = own::schema_of(&env.reg, c)
            .ok_or_else(|| anyhow::anyhow!("no schema {}", c.schema_id))?;
        let recs = all(conn, &schema, c)?;
        count += recs.len();
        if !recs.is_empty() {
            tables.push(table(env, c, &schema, recs, None));
        }
    }
    let mut by_table: BTreeMap<String, Vec<Rec>> = BTreeMap::new();
    for (n, id) in extra.iter().enumerate() {
        let (_, coll) = records::locate(conn, id)?
            .filter(|(ws, _)| *ws == a.ws.id)
            .ok_or_else(|| ApiError::not_found("record").field(format!("from.records.{n}")))?;
        let c = colls
            .iter()
            .find(|c| c.id == coll)
            .ok_or_else(|| ApiError::not_found("record").field(format!("from.records.{n}")))?;
        if c.section_id == section {
            continue;
        }
        let schema = own::schema_of(&env.reg, c)
            .ok_or_else(|| anyhow::anyhow!("no schema {}", c.schema_id))?;
        let r = records::get(conn, &schema, id)?
            .filter(|r| r.deleted_at.is_none())
            .ok_or_else(|| ApiError::not_found("record"))?;
        by_table.entry(coll).or_default().push(Rec {
            id: r.id,
            fields: values(r.fields),
        });
    }
    for (coll, recs) in by_table {
        let c = colls
            .iter()
            .find(|c| c.id == coll)
            .ok_or_else(|| ApiError::not_found("collection"))?;
        let schema = own::schema_of(&env.reg, c)
            .ok_or_else(|| anyhow::anyhow!("no schema {}", c.schema_id))?;
        let Some(iface) = schema.implements.first().cloned() else {
            return Err(ApiError::invalid(
                "no_interface",
                format!("The table «{}» implements no interface: a package finds a workspace's table by one.", c.name),
            )
            .field("from.records"));
        };
        count += recs.len();
        tables.push(table(env, c, &schema, recs, Some(iface)));
    }
    if count > MAX_RECORDS {
        return Err(too_many());
    }
    Ok(Pack { tables, plan: None })
}
