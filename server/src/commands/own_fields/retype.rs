//! A new type for a field of an own table (docs/056). Every value is converted by the
//! rules of [`crate::fields::convert`] first; if any does not fit, the server says how many
//! and changes nothing. Then, in the same transaction, the old columns are set aside with
//! their data, the new ones are made and filled, and the journal says what was before.

use rusqlite::types::Value as Sql;
use rusqlite::Connection;
use serde_json::{json, Map, Value as Json};

use super::checks::{check_target, read_by};
use super::{own_of, save};
use crate::commands::access::Access;
use crate::commands::{values, Journal};
use crate::db::collections::Collection;
use crate::db::{now_ms, own_tables, schema_sync};
use crate::error::ApiError;
use crate::fields::convert::convert;
use crate::fields::{Field, FieldDef};
use crate::packages::{own, Registry};

/// Records named in a refusal, at most.
const EXAMPLES: usize = 5;

/// `field`: the new type and its options (`{"type", "scale", "options", "target", ...}`);
/// the title and "required" stay.
pub fn retype(
    conn: &Connection,
    j: &mut Journal,
    reg: &Registry,
    a: &Access,
    t: &values::Target,
    field_id: &str,
    mut field: Map<String, Json>,
) -> Result<Collection, ApiError> {
    let mut own = own_of(&t.coll)?;
    let at = own
        .fields
        .iter()
        .position(|f| f.id == field_id)
        .ok_or_else(|| ApiError::not_found("field"))?;
    let before = own.fields[at].clone();
    field.insert("id".into(), json!(field_id));
    field.insert("title".into(), serde_json::to_value(&before.title)?);
    field.insert("required".into(), json!(before.required));
    field.remove("index");
    // A role belongs to package schemas only (docs/068).
    field.remove("role");
    let mut def = FieldDef::from_json(field, false)
        .map_err(|m| ApiError::invalid("invalid_field", m).field("field"))?;
    super::notebook::keep(&mut own, &before, &mut def);
    // Still a long text, a text to read stays one unless asked otherwise.
    if def.options.reading.is_none() && def.type_id == "core.long_text" {
        def.options.reading = before.options.reading;
    }
    if def.options.reading == Some(false) {
        def.options.reading = None;
    }
    if let Some(target) = &def.options.target {
        check_target(conn, reg, &a.ws.id, target)?;
    }
    let new = Field::new(def.clone())
        .map_err(|m| ApiError::invalid("invalid_field", m).field("field"))?;
    def.index = matches!(new.ty.columns(), [c] if c.suffix.is_empty());
    if def == before {
        return Ok(t.coll.clone());
    }
    let pages = read_by(conn, &a.ws.id, &t.coll.id, field_id)?;
    if !pages.is_empty() {
        return Err(ApiError::conflict(
            "field_in_use",
            format!(
                "Filters or widgets of these pages read the field: {}.",
                pages.join(", ")
            ),
        )
        .details(json!({ "pages": pages })));
    }
    let old = Field::new(before.clone()).map_err(anyhow::Error::msg)?;
    let rows = converted(conn, t, &old, &new)?;

    schema_sync::set_aside(
        conn,
        &t.schema.id,
        &t.schema.table,
        field_id,
        &old.column_names(),
        now_ms(),
    )?;
    own.fields[at] = def.clone();
    let schema = own::table_schema(&t.coll, &own)
        .ok_or_else(|| ApiError::invalid("invalid_field", "the structure does not build"))?;
    schema_sync::sync_own(conn, reg, &schema)?;
    own_tables::write_values(conn, &t.schema.table, &new.column_names(), &rows)?;
    let n = rows.len();
    save(
        conn,
        j,
        reg,
        a,
        &t.coll,
        &own,
        "field_type",
        Some(json!({ "field": before })),
        Some(json!({ "field": def, "records": n })),
    )
}

/// Every stored value in the new type's columns, or a refusal naming how many do not fit.
fn converted(
    conn: &Connection,
    t: &values::Target,
    old: &Field,
    new: &Field,
) -> Result<Vec<(String, Vec<Sql>)>, ApiError> {
    let stored = own_tables::values(conn, &t.schema.table, &t.coll.id, &old.column_names())?;
    let (mut rows, mut misfits) = (Vec::with_capacity(stored.len()), Vec::new());
    for (id, cols) in stored {
        let fit =
            convert(old, new, &old.value_of(&cols)).and_then(|v| new.to_columns(&v).ok().flatten());
        match fit {
            Some(cols) => rows.push((id, cols)),
            None => misfits.push(id),
        }
    }
    if misfits.is_empty() {
        return Ok(rows);
    }
    let n = misfits.len();
    misfits.truncate(EXAMPLES);
    Err(ApiError::conflict(
        "type_mismatch",
        format!(
            "{n} record(s) hold values that do not fit `{}`; nothing changed.",
            new.def.type_id
        ),
    )
    .details(json!({ "records": n, "examples": misfits })))
}
