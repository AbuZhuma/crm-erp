//! User fields of a collection (docs/003, owner's decision 1): extra fields on top of the
//! schema, values in `extra`. The type and options of a field are fixed once created;
//! the title and "required" can change. A field with data cannot be removed.

use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Map, Value as Json};

use super::access::{self, Access, Need};
use super::{check_revision, values, Caller, Entry, Env, Journal, MAX_USER_FIELDS};
use crate::access::atoms::SECTION_CONFIGURE;
use crate::access::Scope;
use crate::db::collections::{self, Collection};
use crate::db::records;
use crate::error::ApiError;
use crate::fields::{FieldDef, Title};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddInput {
    pub revision: i64,
    /// The field: `{"id", "type", "title", "required", ...type options}`.
    pub field: Map<String, Json>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateInput {
    pub revision: i64,
    pub title: Option<Title>,
    pub required: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoveInput {
    pub revision: i64,
}

/// A user field addressed by its path: workspace, collection, field.
pub struct FieldPath<'a> {
    pub ws: &'a str,
    pub coll: &'a str,
    pub field: &'a str,
}

fn open(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
    coll_id: &str,
    revision: i64,
) -> Result<(Access, values::Target), ApiError> {
    let a = access::workspace(conn, env, caller, ws_id, Need::Write)?;
    a.find_collection(coll_id)?;
    a.require(SECTION_CONFIGURE, &Scope::Collection(coll_id.to_string()))?;
    let t = values::load(conn, &env.reg, ws_id, coll_id)?;
    if t.coll.archived_at.is_some() {
        return Err(ApiError::conflict(
            "archived",
            "The collection is archived; restore it first.",
        ));
    }
    check_revision(t.coll.revision, revision)?;
    Ok((a, t))
}

fn check_title(title: &Title) -> Result<(), ApiError> {
    let ok = match title {
        Title::Plain(s) => !s.trim().is_empty() && s.chars().count() <= 100,
        Title::Both(t) => !t.ru.trim().is_empty() && !t.en.trim().is_empty(),
    };
    if ok {
        Ok(())
    } else {
        Err(ApiError::invalid("invalid_title", "1 to 100 characters").field("title"))
    }
}

/// What a command did to the field list, for the journal.
struct FieldChange {
    op: &'static str,
    before: Option<Json>,
    after: Option<Json>,
}

fn save(
    conn: &Connection,
    j: &mut Journal,
    a: &Access,
    coll: &Collection,
    fields: &[FieldDef],
    change: FieldChange,
) -> Result<Collection, ApiError> {
    let FieldChange { op, before, after } = change;
    collections::set_fields(conn, &coll.id, fields)?;
    j.record(
        conn,
        &a.ws.id,
        &a.member_id,
        Entry {
            entity: "collection",
            entity_id: &coll.id,
            collection_id: Some(&coll.id),
            op,
            before,
            after,
        },
    )?;
    collections::get(conn, &a.ws.id, &coll.id)?.ok_or_else(|| ApiError::not_found("collection"))
}

pub fn add(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
    coll_id: &str,
    input: AddInput,
) -> Result<Collection, ApiError> {
    let (a, t) = open(conn, env, caller, ws_id, coll_id, input.revision)?;
    if t.coll.fields.len() >= MAX_USER_FIELDS {
        return Err(ApiError::conflict(
            "limit_reached",
            format!("At most {MAX_USER_FIELDS} user fields in a collection."),
        ));
    }
    let def = FieldDef::from_json(input.field, false)
        .map_err(|m| ApiError::invalid("invalid_field", m).field("field"))?;
    check_title(&def.title)?;
    if t.schema.field(&def.id).is_some() || t.coll.fields.iter().any(|f| f.id == def.id) {
        return Err(ApiError::conflict(
            "field_exists",
            format!("field `{}` already exists", def.id),
        )
        .field("field.id"));
    }
    if let Some(target) = &def.options.target {
        if env.reg.schema(target).is_none() && !env.reg.interfaces.contains_key(target) {
            return Err(
                ApiError::invalid("invalid_field", format!("unknown target `{target}`"))
                    .field("field.target"),
            );
        }
    }
    if def.required && records::count_missing_extra(conn, &t.schema, coll_id, &def.id)? > 0 {
        return Err(ApiError::conflict("field_has_gaps", "Existing records have no value yet; add the field as optional, fill it, then make it required."));
    }
    let after = serde_json::to_value(&def)?;
    let mut fields = t.coll.fields.clone();
    fields.push(def);
    save(
        conn,
        j,
        &a,
        &t.coll,
        &fields,
        FieldChange {
            op: "field_add",
            before: None,
            after: Some(json!({ "field": after })),
        },
    )
}

pub fn update(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    path: FieldPath,
    input: UpdateInput,
) -> Result<Collection, ApiError> {
    let FieldPath {
        ws: ws_id,
        coll: coll_id,
        field: field_id,
    } = path;
    let (a, t) = open(conn, env, caller, ws_id, coll_id, input.revision)?;
    let mut fields = t.coll.fields.clone();
    let def = fields
        .iter_mut()
        .find(|f| f.id == field_id)
        .ok_or_else(|| ApiError::not_found("field"))?;
    let (mut before, mut after) = (Map::new(), Map::new());
    if let Some(title) = input.title.filter(|t| *t != def.title) {
        check_title(&title)?;
        before.insert("title".into(), serde_json::to_value(&def.title)?);
        after.insert("title".into(), serde_json::to_value(&title)?);
        def.title = title;
    }
    if let Some(required) = input.required.filter(|r| *r != def.required) {
        if required && records::count_missing_extra(conn, &t.schema, coll_id, field_id)? > 0 {
            return Err(ApiError::conflict(
                "field_has_gaps",
                "Some records have no value in this field yet.",
            ));
        }
        before.insert("required".into(), json!(def.required));
        after.insert("required".into(), json!(required));
        def.required = required;
    }
    if after.is_empty() {
        return Ok(t.coll);
    }
    before.insert("id".into(), json!(field_id));
    after.insert("id".into(), json!(field_id));
    save(
        conn,
        j,
        &a,
        &t.coll,
        &fields,
        FieldChange {
            op: "field_update",
            before: Some(Json::Object(before)),
            after: Some(Json::Object(after)),
        },
    )
}

pub fn remove(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    path: FieldPath,
    input: RemoveInput,
) -> Result<Collection, ApiError> {
    let FieldPath {
        ws: ws_id,
        coll: coll_id,
        field: field_id,
    } = path;
    let (a, t) = open(conn, env, caller, ws_id, coll_id, input.revision)?;
    let Some(pos) = t.coll.fields.iter().position(|f| f.id == field_id) else {
        return Err(ApiError::not_found("field"));
    };
    let used = records::count_extra(conn, &t.schema, coll_id, field_id)?;
    if used > 0 {
        return Err(ApiError::conflict(
            "field_has_data",
            format!("{used} record(s) have a value in this field; clear them first."),
        )
        .details(json!({ "records": used })));
    }
    let mut fields = t.coll.fields.clone();
    let removed = fields.remove(pos);
    save(
        conn,
        j,
        &a,
        &t.coll,
        &fields,
        FieldChange {
            op: "field_remove",
            before: Some(json!({ "field": serde_json::to_value(&removed)? })),
            after: None,
        },
    )
}
