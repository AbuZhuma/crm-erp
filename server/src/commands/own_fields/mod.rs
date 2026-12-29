//! The field constructor of own tables (docs/056). Every field has real columns in the
//! table; IDs are given by the server (`f1`, `f2`, ...) and never used twice. A removed
//! field keeps its columns and data and can be restored. The type is fixed for now; its
//! change with a check of the data is a later part of the plan.

use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Map, Value as Json};

pub(crate) mod checks;
mod interfaces;
mod notebook;
mod retype;

pub(super) use checks::check_target;
use checks::{choices, first_column, uses};
pub use interfaces::{check as check_interfaces, declare, undeclare};
pub use retype::retype;

use super::access::Access;
use super::{values, Entry, Journal, MAX_OWN_FIELDS};
use crate::db::collections::{self, Collection, Own};
use crate::db::own_tables;
use crate::error::ApiError;
use crate::fields::{Field, FieldDef, Title};
use crate::packages::{own, Registry};

/// An option of a choice field as the constructor sends it; a new one has no ID yet.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChoiceInput {
    pub id: Option<String>,
    pub title: Title,
    #[serde(default)]
    pub closed: bool,
}

/// A field to add: like a user field, without `id`.
pub fn add(
    conn: &Connection,
    j: &mut Journal,
    reg: &Registry,
    a: &Access,
    t: &values::Target,
    mut field: Map<String, Json>,
) -> Result<Collection, ApiError> {
    let mut own = own_of(&t.coll)?;
    if own.fields.len() + own.removed.len() >= MAX_OWN_FIELDS {
        return Err(ApiError::conflict(
            "limit_reached",
            format!("At most {MAX_OWN_FIELDS} fields in a table, removed ones included."),
        ));
    }
    let id = format!("f{}", own.next);
    field.insert("id".into(), json!(id));
    field.remove("index");
    // A role belongs to package schemas only (docs/068).
    field.remove("role");
    let mut def = FieldDef::from_json(field, false)
        .map_err(|m| ApiError::invalid("invalid_field", m).field("field"))?;
    crate::commands::user_fields::check_title(&def.title)?;
    notebook::normal(&mut def);
    if def.options.reading == Some(false) {
        def.options.reading = None;
    }
    if def.options.notebook.is_some() {
        notebook::only(&mut own, &id);
    }
    if let Some(target) = &def.options.target {
        check_target(conn, reg, &a.ws.id, target)?;
    }
    let made = Field::new(def.clone())
        .map_err(|m| ApiError::invalid("invalid_field", m).field("field"))?;
    // One plain column: filters and sorting on it come from an index.
    def.index = matches!(made.ty.columns(), [c] if c.suffix.is_empty());
    if def.required && own_tables::live(conn, &t.schema.table, &t.coll.id)? > 0 {
        return Err(ApiError::conflict(
            "field_has_gaps",
            "Existing records have no value yet; add the field as optional, fill it, then make it required.",
        ));
    }
    let after = serde_json::to_value(&def)?;
    own.fields.push(def);
    own.next += 1;
    save(
        conn,
        j,
        reg,
        a,
        &t.coll,
        &own,
        "field_add",
        None,
        Some(json!({ "field": after })),
    )
}

fn own_of(coll: &Collection) -> Result<Own, ApiError> {
    coll.own
        .clone()
        .ok_or_else(|| ApiError::invalid("not_own_table", "the table is made from a schema"))
}

fn find<'a>(own: &'a mut Own, id: &str) -> Result<&'a mut FieldDef, ApiError> {
    own.fields
        .iter_mut()
        .find(|f| f.id == id)
        .ok_or_else(|| ApiError::not_found("field"))
}

/// Title, required, the options of a choice field, the notebook of a long text, a long
/// text to read.
pub struct Change {
    pub title: Option<Title>,
    pub required: Option<bool>,
    pub options: Option<Vec<ChoiceInput>>,
    pub notebook: Option<bool>,
    pub reading: Option<bool>,
}

pub fn update(
    conn: &Connection,
    j: &mut Journal,
    reg: &Registry,
    a: &Access,
    t: &values::Target,
    field_id: &str,
    change: Change,
) -> Result<Collection, ApiError> {
    let mut own = own_of(&t.coll)?;
    let table = t.schema.table.clone();
    let (mut before, mut after) = (Map::new(), Map::new());
    if let Some(on) = change.notebook {
        notebook::set(&mut own, field_id, on, &mut before, &mut after)?;
    }
    let def = find(&mut own, field_id)?;
    if let Some(on) = change
        .reading
        .filter(|on| *on != (def.options.reading == Some(true)))
    {
        if on && def.type_id != "core.long_text" {
            return Err(
                ApiError::invalid("invalid_field", "only a long text is a text to read")
                    .field("reading"),
            );
        }
        before.insert("reading".into(), json!(!on));
        after.insert("reading".into(), json!(on));
        def.options.reading = on.then_some(true);
    }
    if let Some(title) = change.title.filter(|x| *x != def.title) {
        crate::commands::user_fields::check_title(&title)?;
        before.insert("title".into(), serde_json::to_value(&def.title)?);
        after.insert("title".into(), serde_json::to_value(&title)?);
        def.title = title;
    }
    if let Some(required) = change.required.filter(|r| *r != def.required) {
        if required && own_tables::missing(conn, &table, &t.coll.id, &first_column(def)?)? > 0 {
            return Err(ApiError::conflict(
                "field_has_gaps",
                "Some records have no value in this field yet.",
            ));
        }
        before.insert("required".into(), json!(def.required));
        after.insert("required".into(), json!(required));
        def.required = required;
    }
    if let Some(list) = change.options {
        let options = choices(conn, &table, &t.coll.id, def, list)?;
        if def.options.options.as_ref() != Some(&options) {
            before.insert(
                "options".into(),
                serde_json::to_value(&def.options.options)?,
            );
            after.insert("options".into(), serde_json::to_value(&options)?);
            def.options.options = Some(options);
        }
    }
    if after.is_empty() {
        return Ok(t.coll.clone());
    }
    before.insert("id".into(), json!(field_id));
    after.insert("id".into(), json!(field_id));
    let (b, af) = (Some(Json::Object(before)), Some(Json::Object(after)));
    save(conn, j, reg, a, &t.coll, &own, "field_update", b, af)
}

/// To the removed fields: its columns and data stay, it can come back. A field that pages
/// or forms show is not removed: they would lose it unseen.
pub fn remove(
    conn: &Connection,
    j: &mut Journal,
    reg: &Registry,
    a: &Access,
    t: &values::Target,
    field_id: &str,
) -> Result<Collection, ApiError> {
    let mut own = own_of(&t.coll)?;
    let Some(pos) = own.fields.iter().position(|f| f.id == field_id) else {
        return Err(ApiError::not_found("field"));
    };
    let shown = uses(conn, &a.ws.id, &t.coll.id, field_id)?;
    if !shown.is_empty() {
        return Err(ApiError::conflict(
            "field_in_use",
            format!("Shown by: {}. Take it out of them first.", shown.join(", ")),
        )
        .details(json!({ "used_by": shown })));
    }
    let def = own.fields.remove(pos);
    let before = json!({ "field": serde_json::to_value(&def)? });
    own.removed.push(def);
    save(
        conn,
        j,
        reg,
        a,
        &t.coll,
        &own,
        "field_remove",
        Some(before),
        None,
    )
}

/// Back from the removed fields, last in the list, with its data.
pub fn restore(
    conn: &Connection,
    j: &mut Journal,
    reg: &Registry,
    a: &Access,
    t: &values::Target,
    field_id: &str,
) -> Result<Collection, ApiError> {
    let mut own = own_of(&t.coll)?;
    let Some(pos) = own.removed.iter().position(|f| f.id == field_id) else {
        return Err(ApiError::not_found("field"));
    };
    let mut def = own.removed.remove(pos);
    // Records made meanwhile have no value: the field comes back optional.
    def.required = false;
    let after = json!({ "field": serde_json::to_value(&def)? });
    own.fields.push(def);
    save(
        conn,
        j,
        reg,
        a,
        &t.coll,
        &own,
        "field_restore",
        None,
        Some(after),
    )
}

/// A new place in the order of the fields.
pub fn move_to(
    conn: &Connection,
    j: &mut Journal,
    reg: &Registry,
    a: &Access,
    t: &values::Target,
    field_id: &str,
    position: i64,
) -> Result<Collection, ApiError> {
    let mut own = own_of(&t.coll)?;
    let Some(from) = own.fields.iter().position(|f| f.id == field_id) else {
        return Err(ApiError::not_found("field"));
    };
    let def = own.fields.remove(from);
    let to = super::place(Some(position), own.fields.len());
    own.fields.insert(to, def);
    if to == from {
        return Ok(t.coll.clone());
    }
    let (b, af) = (
        json!({ "id": field_id, "position": from }),
        json!({ "id": field_id, "position": to }),
    );
    save(
        conn,
        j,
        reg,
        a,
        &t.coll,
        &own,
        "field_move",
        Some(b),
        Some(af),
    )
}

/// Store the structure, give the table its new columns, write the journal. Own
/// processes, actions and rules (docs/058) and declared interfaces (docs/068) must still
/// fit the new shape; the command
/// runs in one transaction, so a refusal here undoes a change of type made before.
#[allow(clippy::too_many_arguments)]
fn save(
    conn: &Connection,
    j: &mut Journal,
    reg: &Registry,
    a: &Access,
    coll: &Collection,
    own: &Own,
    op: &'static str,
    before: Option<Json>,
    after: Option<Json>,
) -> Result<Collection, ApiError> {
    let live = own::live_schema(coll, own)
        .ok_or_else(|| ApiError::invalid("invalid_field", "the structure does not build"))?;
    super::own_logic::check_structure(conn, reg, &a.ws.id, live)?;
    interfaces::check(reg, own)?;
    let schema = own::table_schema(coll, own)
        .ok_or_else(|| ApiError::invalid("invalid_field", "the structure does not build"))?;
    crate::db::schema_sync::sync_own(conn, reg, &schema)?;
    collections::set_own(conn, &coll.id, own)?;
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
