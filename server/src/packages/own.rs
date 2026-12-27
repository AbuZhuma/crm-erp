//! Own tables (docs/056): a structure made in the interface instead of a package schema.
//! It becomes a [`Schema`] like any other, so records, lists, metrics and the API treat
//! both alike. Its ID is `own.t<collection ID without dashes>`, its table
//! `d_own__t<...>`. It implements the interfaces of the core its structure declares
//! (docs/068).

use std::sync::Arc;

use super::registry::{table_name, Registry, Schema};
use crate::db::collections::{Collection, Own};
use crate::fields::{Field, FieldDef, I18n};

pub const PREFIX: &str = "own.";

pub fn is_own(schema_id: &str) -> bool {
    schema_id.starts_with(PREFIX)
}

/// The schema ID of the own table with this collection ID.
pub fn schema_id(collection_id: &str) -> String {
    format!("{PREFIX}t{}", collection_id.replace('-', ""))
}

fn build(coll: &Collection, defs: &[FieldDef], implements: &[String]) -> Option<Arc<Schema>> {
    let fields = defs
        .iter()
        .map(|d| Field::new(d.clone()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| tracing::error!("own table {}: {e}", coll.id))
        .ok()?;
    Some(Arc::new(Schema {
        id: coll.schema_id.clone(),
        package: "own".into(),
        title: I18n {
            ru: coll.name.clone(),
            en: coll.name.clone(),
        },
        implements: implements.to_vec(),
        fields,
        table: table_name(&coll.schema_id),
    }))
}

/// The schema of a collection: its own structure, or the package schema it was made of.
pub fn schema_of(reg: &Registry, coll: &Collection) -> Option<Arc<Schema>> {
    match &coll.own {
        Some(own) => build(coll, &own.fields, &own.implements),
        None => reg.schema(&coll.schema_id).cloned(),
    }
}

/// The fields the table shows once `own` is stored: what everything reading it sees.
pub fn live_schema(coll: &Collection, own: &Own) -> Option<Arc<Schema>> {
    build(coll, &own.fields, &own.implements)
}

/// Every column the table has: live fields and removed ones, whose data is kept.
pub fn table_schema(coll: &Collection, own: &Own) -> Option<Arc<Schema>> {
    let all: Vec<FieldDef> = own.fields.iter().chain(&own.removed).cloned().collect();
    build(coll, &all, &own.implements)
}
