//! Checking record values sent by a client: schema fields and the collection's user
//! fields (`extra`). Every value is converted to its canonical form, so what is stored,
//! journaled and returned is exactly the same.

use rusqlite::types::Value as Sql;
use rusqlite::Connection;
use serde_json::{Map, Value as Json};
use std::sync::Arc;

use super::files::{self, Writer};
use crate::db::collections::{self, Collection};
use crate::db::members;
use crate::db::records::{self, Record};
use crate::error::ApiError;
use crate::fields::{Field, FieldError};
use crate::packages::{Registry, Schema};

/// A collection with what is needed to write its records.
pub struct Target {
    pub coll: Collection,
    pub schema: Arc<Schema>,
    pub user_fields: Vec<Field>,
}

pub fn load(
    conn: &Connection,
    reg: &Registry,
    ws_id: &str,
    coll_id: &str,
) -> Result<Target, ApiError> {
    let coll =
        collections::get(conn, ws_id, coll_id)?.ok_or_else(|| ApiError::not_found("collection"))?;
    let schema = crate::packages::own::schema_of(reg, &coll).ok_or_else(|| {
        anyhow::anyhow!(
            "collection {} uses unknown schema {}",
            coll.id,
            coll.schema_id
        )
    })?;
    let user_fields = coll
        .fields
        .iter()
        .cloned()
        .map(Field::new)
        .collect::<Result<Vec<_>, _>>()
        .map_err(anyhow::Error::msg)?;
    Ok(Target {
        coll,
        schema,
        user_fields,
    })
}

fn field_error(e: FieldError, field: String) -> ApiError {
    ApiError::invalid(e.code, e.message).field(field)
}

/// A reference must point to a live record of the same workspace that fits the target.
fn check_ref(
    conn: &Connection,
    reg: &Registry,
    ws_id: &str,
    field: &Field,
    value: &Json,
    name: &str,
) -> Result<(), ApiError> {
    let (Some(target), Json::String(id)) = (field.ty.target(), value) else {
        return Ok(());
    };
    let bad = |m: &str| ApiError::invalid("invalid_reference", m.to_string()).field(name);
    let Some((rec_ws, rec_coll)) = records::locate(conn, id)? else {
        return Err(bad("no such record"));
    };
    if rec_ws != ws_id {
        return Err(bad("no such record"));
    }
    let coll = collections::get(conn, ws_id, &rec_coll)?.ok_or_else(|| bad("no such record"))?;
    let schema =
        crate::packages::own::schema_of(reg, &coll).ok_or_else(|| bad("no such record"))?;
    if !schema.fits(target) {
        return Err(bad(&format!(
            "the record is a `{}`, this field needs `{target}`",
            schema.id
        )));
    }
    match records::deleted_at(conn, &schema.table, id)? {
        Some(None) => Ok(()),
        Some(Some(_)) => Err(bad("the record is deleted")),
        None => Err(bad("no such record")),
    }
}

/// A member field must name a member of the workspace who is still in it.
fn check_member(
    conn: &Connection,
    ws_id: &str,
    field: &Field,
    value: &Json,
    name: &str,
) -> Result<(), ApiError> {
    let (true, Json::String(id)) = (field.ty.is_member(), value) else {
        return Ok(());
    };
    match members::get(conn, ws_id, id, crate::db::now_ms())? {
        Some(m) if m.is("active") => Ok(()),
        _ => {
            Err(ApiError::invalid("invalid_member", "no such member in this workspace").field(name))
        }
    }
}

/// A canonical value of `field` that points somewhere: a record or a member.
pub(super) fn check_links(
    conn: &Connection,
    reg: &Registry,
    ws_id: &str,
    field: &Field,
    value: &Json,
    name: &str,
) -> Result<(), ApiError> {
    check_ref(conn, reg, ws_id, field, value, name)?;
    check_member(conn, ws_id, field, value, name)
}

/// Column values of a canonical value (it passed checks once, so it passes again).
fn columns_of(f: &Field, canonical: &Json) -> Result<Vec<Sql>, ApiError> {
    match f.to_columns(canonical) {
        Ok(Some(cols)) => Ok(cols),
        Ok(None) => Ok(vec![Sql::Null; f.ty.columns().len()]),
        Err(e) => Err(field_error(e, f.id().to_string())),
    }
}

fn unknown_keys(input: &Map<String, Json>, known: &[Field], prefix: &str) -> Result<(), ApiError> {
    match input
        .keys()
        .find(|k| !known.iter().any(|f| f.id() == k.as_str()))
    {
        Some(k) => {
            Err(ApiError::invalid("unknown_field", "no such field").field(format!("{prefix}{k}")))
        }
        None => Ok(()),
    }
}

pub struct NewValues {
    /// Every schema field, canonical.
    pub fields: Map<String, Json>,
    /// One per column of the schema table.
    pub columns: Vec<Sql>,
    /// User fields with a value.
    pub extra: Map<String, Json>,
    /// File fields with files: `(fields.<id> or extra.<id>, value)` (docs/034).
    pub files: Vec<(String, Json)>,
}

/// A value as sent; for a file field, the uploads it names checked and completed.
fn incoming(
    conn: &Connection,
    who: &Writer,
    f: &Field,
    name: &str,
    raw: &Json,
) -> Result<Json, ApiError> {
    if f.ty.is_file() {
        files::resolve(conn, who, name, raw)
    } else {
        Ok(raw.clone())
    }
}

pub fn for_create(
    conn: &Connection,
    reg: &Registry,
    who: &Writer,
    t: &Target,
    fields_in: &Map<String, Json>,
    extra_in: &Map<String, Json>,
) -> Result<NewValues, ApiError> {
    let ws_id = who.ws_id;
    unknown_keys(fields_in, &t.schema.fields, "fields.")?;
    unknown_keys(extra_in, &t.user_fields, "extra.")?;
    let mut fields = Map::new();
    let mut columns = Vec::new();
    let mut with_files = Vec::new();
    for f in &t.schema.fields {
        let name = format!("fields.{}", f.id());
        let raw = incoming(
            conn,
            who,
            f,
            &name,
            fields_in.get(f.id()).unwrap_or(&Json::Null),
        )?;
        let v = f
            .canonical(&raw)
            .map_err(|e| field_error(e, name.clone()))?;
        if v.is_null() && f.def.required {
            return Err(ApiError::invalid("required", "a value is required").field(name));
        }
        check_ref(conn, reg, ws_id, f, &v, &name)?;
        check_member(conn, ws_id, f, &v, &name)?;
        columns.extend(columns_of(f, &v)?);
        if f.ty.is_file() && !v.is_null() {
            with_files.push((name, v.clone()));
        }
        fields.insert(f.id().to_string(), v);
    }
    let mut extra = Map::new();
    for f in &t.user_fields {
        let name = format!("extra.{}", f.id());
        let raw = incoming(
            conn,
            who,
            f,
            &name,
            extra_in.get(f.id()).unwrap_or(&Json::Null),
        )?;
        let v = f
            .canonical(&raw)
            .map_err(|e| field_error(e, name.clone()))?;
        if v.is_null() {
            if f.def.required {
                return Err(ApiError::invalid("required", "a value is required").field(name));
            }
            continue;
        }
        check_ref(conn, reg, ws_id, f, &v, &name)?;
        check_member(conn, ws_id, f, &v, &name)?;
        if f.ty.is_file() {
            with_files.push((name, v.clone()));
        }
        extra.insert(f.id().to_string(), v);
    }
    Ok(NewValues {
        fields,
        columns,
        extra,
        files: with_files,
    })
}

/// What an update really changes; values equal to the stored ones are left out.
#[derive(Default)]
pub struct Changed {
    pub before: Map<String, Json>,
    pub after: Map<String, Json>,
    pub sets: Vec<(String, Sql)>,
    pub extra_before: Map<String, Json>,
    pub extra_after: Map<String, Json>,
    /// The record's whole new `extra`, if any user field changed.
    pub new_extra: Option<Map<String, Json>>,
    /// File fields that changed: `(key, before, after)` (docs/034).
    pub files: Vec<(String, Json, Json)>,
}

impl Changed {
    pub fn is_empty(&self) -> bool {
        self.after.is_empty() && self.extra_after.is_empty()
    }
}

pub fn for_update(
    conn: &Connection,
    reg: &Registry,
    who: &Writer,
    t: &Target,
    old: &Record,
    fields_in: &Map<String, Json>,
    extra_in: &Map<String, Json>,
) -> Result<Changed, ApiError> {
    let ws_id = who.ws_id;
    unknown_keys(fields_in, &t.schema.fields, "fields.")?;
    unknown_keys(extra_in, &t.user_fields, "extra.")?;
    let mut c = Changed::default();
    for f in t
        .schema
        .fields
        .iter()
        .filter(|f| fields_in.contains_key(f.id()))
    {
        let name = format!("fields.{}", f.id());
        let raw = incoming(conn, who, f, &name, &fields_in[f.id()])?;
        let v = f
            .canonical(&raw)
            .map_err(|e| field_error(e, name.clone()))?;
        let prev = old.fields.get(f.id()).cloned().unwrap_or_default();
        if v == prev {
            continue;
        }
        if v.is_null() && f.def.required {
            return Err(ApiError::invalid("required", "a value is required").field(name));
        }
        check_ref(conn, reg, ws_id, f, &v, &name)?;
        check_member(conn, ws_id, f, &v, &name)?;
        for (col, val) in f.column_names().into_iter().zip(columns_of(f, &v)?) {
            c.sets.push((col, val));
        }
        if f.ty.is_file() {
            c.files.push((name.clone(), prev.clone(), v.clone()));
        }
        c.before.insert(f.id().to_string(), prev);
        c.after.insert(f.id().to_string(), v);
    }
    let mut extra = old.extra.clone();
    for f in t
        .user_fields
        .iter()
        .filter(|f| extra_in.contains_key(f.id()))
    {
        let name = format!("extra.{}", f.id());
        let raw = incoming(conn, who, f, &name, &extra_in[f.id()])?;
        let v = f
            .canonical(&raw)
            .map_err(|e| field_error(e, name.clone()))?;
        let prev = old.extra.get(f.id()).cloned().unwrap_or_default();
        if v == prev {
            continue;
        }
        if v.is_null() && f.def.required {
            return Err(ApiError::invalid("required", "a value is required").field(name));
        }
        check_ref(conn, reg, ws_id, f, &v, &name)?;
        check_member(conn, ws_id, f, &v, &name)?;
        if f.ty.is_file() {
            c.files.push((name.clone(), prev.clone(), v.clone()));
        }
        if v.is_null() {
            extra.remove(f.id());
        } else {
            extra.insert(f.id().to_string(), v.clone());
        }
        c.extra_before.insert(f.id().to_string(), prev);
        c.extra_after.insert(f.id().to_string(), v);
    }
    if !c.extra_after.is_empty() {
        c.new_extra = Some(extra);
    }
    Ok(c)
}
