//! Checks of what pages and own forms name: blocks (a view over a collection of the
//! section, with a form and settings) and the fields of a collection.

use rusqlite::Connection;

use crate::db::collections::{self, Collection};
use crate::db::forms;
use crate::error::ApiError;
use crate::fields::Field;
use crate::packages::Registry;
use crate::views::{Block, Fields, MAX_BLOCKS};

fn bad(field: String, message: impl Into<String>) -> ApiError {
    ApiError::invalid("invalid_block", message).field(field)
}

/// Every field of a collection: its schema's, then its own.
pub fn collection_fields(reg: &Registry, c: &Collection) -> Result<Fields, ApiError> {
    let schema = reg
        .schema(&c.schema_id)
        .ok_or_else(|| anyhow::anyhow!("collection {} has unknown schema {}", c.id, c.schema_id))?;
    let list = schema
        .fields
        .iter()
        .map(|f| f.def.clone())
        .chain(c.fields.iter().cloned())
        .filter_map(|d| Field::new(d).ok())
        .collect();
    Ok(Fields { list, exact: true })
}

/// Blocks of a page of `section_id`. A collection or form that was archived later still
/// counts, so a page can be saved while its blocks wait to be changed.
pub fn check(
    conn: &Connection,
    reg: &Registry,
    ws_id: &str,
    section_id: &str,
    blocks: &[Block],
) -> Result<(), ApiError> {
    if blocks.len() > MAX_BLOCKS {
        return Err(ApiError::invalid(
            "invalid_block",
            format!("at most {MAX_BLOCKS} blocks on a page"),
        )
        .field("blocks"));
    }
    for (n, b) in blocks.iter().enumerate() {
        let at = |what: &str| format!("blocks.{n}.{what}");
        let view = reg
            .views
            .get(&b.view)
            .ok_or_else(|| bad(at("view"), format!("no view `{}`", b.view)))?;
        let coll = collections::get(conn, ws_id, &b.collection)?
            .filter(|c| c.section_id == section_id)
            .ok_or_else(|| bad(at("collection"), "no such collection in this section"))?;
        if !reg.fits(&coll.schema_id, &view.requires) {
            return Err(bad(
                at("view"),
                format!(
                    "the view needs `{}`; the collection is `{}`",
                    view.requires, coll.schema_id
                ),
            ));
        }
        if let Some(form) = &b.form {
            check_form(conn, reg, ws_id, &coll, form, at("form"))?;
        }
        collection_fields(reg, &coll)?
            .check_block(b)
            .map_err(|m| bad(format!("blocks.{n}"), m))?;
    }
    Ok(())
}

/// A package form that fits the collection, or an own form of the collection.
fn check_form(
    conn: &Connection,
    reg: &Registry,
    ws_id: &str,
    coll: &Collection,
    form: &str,
    at: String,
) -> Result<(), ApiError> {
    if let Some(f) = reg.forms.get(form) {
        return if reg.fits(&coll.schema_id, &f.requires) {
            Ok(())
        } else {
            Err(bad(at, format!("the form needs `{}`", f.requires)))
        };
    }
    match forms::get(conn, ws_id, form)? {
        Some(f) if f.collection_id == coll.id => Ok(()),
        _ => Err(bad(at, format!("no form `{form}` for this collection"))),
    }
}
