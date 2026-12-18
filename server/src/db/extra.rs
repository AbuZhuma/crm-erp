//! `crm_extra(extra, def)`: the value of a user field (kept in the record's `extra` JSON)
//! as its type would store it in a column. Filters and sorting on user fields then compare
//! exactly like on schema fields: money and decimals as scaled integers, date-times as
//! milliseconds, not as text.
//!
//! `def` is the field definition as JSON. It is a bound parameter, never part of the SQL
//! text, and the built field is kept per connection thread so a scan builds it once.

use rusqlite::functions::{Context, FunctionFlags};
use rusqlite::types::Value as Sql;
use rusqlite::Connection;
use serde_json::{Map, Value as Json};
use std::cell::RefCell;
use std::collections::HashMap;

use crate::fields::{Field, FieldDef};

/// Distinct field definitions kept per thread; a full cache is simply dropped.
const CACHE_MAX: usize = 256;

thread_local! {
    static FIELDS: RefCell<HashMap<String, Field>> = RefCell::new(HashMap::new());
}

pub fn register(conn: &Connection) -> rusqlite::Result<()> {
    conn.create_scalar_function(
        "crm_extra",
        2,
        FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
        extra_value,
    )
}

fn extra_value(ctx: &Context) -> rusqlite::Result<Sql> {
    let extra: Option<String> = ctx.get(0)?;
    let def: String = ctx.get(1)?;
    let Some(extra) = extra else {
        return Ok(Sql::Null);
    };
    let Ok(Json::Object(values)) = serde_json::from_str::<Json>(&extra) else {
        return Ok(Sql::Null);
    };
    FIELDS.with(|cache| {
        let mut cache = cache.borrow_mut();
        if !cache.contains_key(&def) {
            if cache.len() >= CACHE_MAX {
                cache.clear();
            }
            let field = build(&def).map_err(rusqlite::Error::UserFunctionError)?;
            cache.insert(def.clone(), field);
        }
        let field = &cache[&def];
        let value = values.get(field.id()).unwrap_or(&Json::Null);
        // Stored values were checked on write; one that no longer fits is "no value".
        Ok(match field.to_columns(value) {
            Ok(Some(mut cols)) if !cols.is_empty() => cols.swap_remove(0),
            _ => Sql::Null,
        })
    })
}

fn build(def: &str) -> Result<Field, Box<dyn std::error::Error + Send + Sync>> {
    let map: Map<String, Json> = serde_json::from_str(def)?;
    Ok(Field::new(FieldDef::from_json(map, false)?)?)
}

/// The SQL argument for a user field: its definition as JSON.
pub fn def_param(def: &FieldDef) -> String {
    serde_json::to_string(def).unwrap_or_default()
}
