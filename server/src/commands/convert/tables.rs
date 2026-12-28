//! A table made from a package schema becomes an own table (docs/076): the schema's
//! fields, then its user fields, with the same IDs and roles; its records copied into a
//! table of its own, user fields' values moved from `extra` into columns.

use rusqlite::Connection;
use serde_json::{Map, Value as Json};

use super::plan::{cannot, Plan};
use crate::db::collections::{Collection, Own};
use crate::db::{self, convert as sql};
use crate::error::ApiError;
use crate::fields::{Field, FieldDef};
use crate::packages::{own, Registry};
use crate::wiki::core_interface;

/// The own structure of a table made from a package schema. A reference of the schema
/// with no table to point to and no value is put away with the removed fields: nothing
/// could be chosen in it.
pub(super) fn structure(conn: &Connection, plan: &Plan, c: &Collection) -> Result<Own, ApiError> {
    let schema = plan
        .reg
        .schema(&c.schema_id)
        .ok_or_else(|| cannot(format!("table «{}»: no schema", c.name)))?;
    let user = c.fields.iter().cloned().map(indexed);
    let all: Vec<FieldDef> = schema
        .fields
        .iter()
        .map(|f| Ok(f.def.clone()))
        .chain(user)
        .collect::<Result<_, _>>()?;
    let (mut fields, mut removed) = (Vec::new(), Vec::new());
    for mut f in all {
        let Some(t) = f.options.target.clone() else {
            fields.push(f);
            continue;
        };
        match plan.target(c, &t) {
            Ok(to) => {
                f.options.target = Some(to);
                fields.push(f);
            }
            Err(e) => {
                let in_schema = schema.field(&f.id).is_some();
                if !in_schema || sql::has_values(conn, &schema.table, &c.id, &f.id)? {
                    return Err(e);
                }
                f.required = false;
                removed.push(f);
            }
        }
    }
    let next = fields
        .iter()
        .chain(&removed)
        .filter_map(|f| f.id.strip_prefix('f')?.parse::<u32>().ok())
        .max()
        .map_or(1, |n| n + 1);
    let implements = schema
        .implements
        .iter()
        .filter(|i| core_interface(i))
        .cloned()
        .collect();
    Ok(Own {
        fields,
        removed,
        next,
        implements,
    })
}

/// A user field lived in JSON, unindexed; as a column it is indexed like any own field
/// with one plain column.
fn indexed(mut def: FieldDef) -> Result<FieldDef, ApiError> {
    let made = Field::new(def.clone()).map_err(|m| cannot(format!("field `{}`: {m}", def.id)))?;
    def.index = matches!(made.ty.columns(), [c] if c.suffix.is_empty());
    Ok(def)
}

/// Make the own table and copy the records into it; the number copied.
pub(super) fn move_rows(
    conn: &Connection,
    reg: &Registry,
    c: &Collection,
    schema_id: &str,
    own: &Own,
) -> Result<usize, ApiError> {
    let from = reg
        .schema(&c.schema_id)
        .ok_or_else(|| cannot(format!("table «{}»: no schema", c.name)))?;
    let mut moved = c.clone();
    moved.schema_id = schema_id.to_string();
    let to = own::table_schema(&moved, own)
        .ok_or_else(|| cannot(format!("table «{}»: the structure does not read", c.name)))?;
    db::schema_sync::sync_own(conn, reg, &to)?;
    let columns: Vec<String> = from
        .fields
        .iter()
        .flat_map(|f| {
            f.ty.columns()
                .iter()
                .map(move |col| format!("{}{}", f.id(), col.suffix))
        })
        .collect();
    let n = sql::copy_rows(conn, &from.table, &to.table, &c.id, &columns)?;
    if !c.fields.is_empty() {
        move_extra(conn, &to.table, c)?;
    }
    Ok(n)
}

/// Values of user fields go from `extra` to their columns. A value its field no longer
/// takes stays in `extra`, where it was: nothing is lost.
fn move_extra(conn: &Connection, table: &str, c: &Collection) -> Result<(), ApiError> {
    let fields: Vec<Field> = c
        .fields
        .iter()
        .map(|d| Field::new(d.clone()).map_err(|m| cannot(format!("field `{}`: {m}", d.id))))
        .collect::<Result<_, _>>()?;
    for (id, extra) in sql::extras(conn, table, &c.id)? {
        let Ok(Json::Object(mut left)) = serde_json::from_str::<Json>(&extra) else {
            continue;
        };
        let mut columns = Vec::new();
        for f in &fields {
            let Some(value) = left.get(f.id()) else {
                continue;
            };
            let Ok(written) = f.to_columns(value) else {
                continue;
            };
            let names =
                f.ty.columns()
                    .iter()
                    .map(|col| format!("{}{}", f.id(), col.suffix));
            columns.extend(names.zip(written.unwrap_or_default()));
            left.remove(f.id());
        }
        let left = Json::Object(std::mem::take(&mut left)).to_string();
        sql::set_columns(conn, table, &id, &columns, &left)?;
    }
    Ok(())
}

/// What a moved table was, for the journal: enough to put it back.
pub(super) fn before(c: &Collection) -> Json {
    let mut m = Map::new();
    m.insert("schema".into(), Json::String(c.schema_id.clone()));
    m.insert(
        "fields".into(),
        serde_json::to_value(&c.fields).unwrap_or_default(),
    );
    m.insert(
        "processes".into(),
        serde_json::to_value(&c.processes).unwrap_or_default(),
    );
    m.insert(
        "actions".into(),
        serde_json::to_value(&c.actions).unwrap_or_default(),
    );
    Json::Object(m)
}
