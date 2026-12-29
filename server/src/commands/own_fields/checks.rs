//! Checks of the own-table field constructor (docs/056): where a reference may point,
//! which options may go, and what still shows a field.

use rusqlite::Connection;
use serde_json::json;

use super::ChoiceInput;
use crate::db::{collections, forms, own_tables, pages};
use crate::error::ApiError;
use crate::fields::{Choice, Field, FieldDef};
use crate::packages::{own, Registry};
use crate::views::PageBlock;

/// A reference may point to a package schema or interface, or to an own table here.
pub(in crate::commands) fn check_target(
    conn: &Connection,
    reg: &Registry,
    ws: &str,
    target: &str,
) -> Result<(), ApiError> {
    let known = if own::is_own(target) {
        collections::by_schema(conn, ws, target)?.is_some()
    } else {
        reg.schema(target).is_some() || reg.interfaces.contains_key(target)
    };
    if known {
        Ok(())
    } else {
        Err(
            ApiError::invalid("invalid_field", format!("unknown target `{target}`"))
                .field("field.target"),
        )
    }
}

/// The first column of a field: what "has a value" is told by.
pub(super) fn first_column(def: &FieldDef) -> Result<String, ApiError> {
    let f = Field::new(def.clone()).map_err(anyhow::Error::msg)?;
    let suffix = f.ty.columns().first().map_or("", |c| c.suffix);
    Ok(format!("{}{suffix}", def.id))
}

/// The new list of options: kept ones by ID, new ones get the next free `o<n>`. An option
/// left out is gone only if no record, in the trash or not, holds it.
pub(super) fn choices(
    conn: &Connection,
    table: &str,
    coll_id: &str,
    def: &FieldDef,
    list: Vec<ChoiceInput>,
) -> Result<Vec<Choice>, ApiError> {
    let multiple = match def.type_id.as_str() {
        "core.choice" => false,
        "core.multi" => true,
        _ => {
            return Err(
                ApiError::invalid("invalid_field", "only a choice field has options")
                    .field("options"),
            )
        }
    };
    if list.is_empty() {
        return Err(ApiError::invalid("invalid_field", "at least one option").field("options"));
    }
    let old = def.options.options.clone().unwrap_or_default();
    let mut used: Vec<String> = old.iter().map(|c| c.id.clone()).collect();
    let mut out = Vec::new();
    for c in list {
        crate::commands::user_fields::check_title(&c.title).map_err(|e| e.field("options"))?;
        let id = match c.id {
            Some(id) if old.iter().any(|o| o.id == id) => id,
            Some(id) => {
                return Err(
                    ApiError::invalid("invalid_field", format!("no option `{id}`"))
                        .field("options"),
                )
            }
            None => {
                let next = (1..).map(|n| format!("o{n}")).find(|x| !used.contains(x));
                let id = next.unwrap_or_default();
                used.push(id.clone());
                id
            }
        };
        if out.iter().any(|x: &Choice| x.id == id) {
            return Err(
                ApiError::invalid("invalid_field", format!("option `{id}` twice")).field("options"),
            );
        }
        out.push(Choice {
            id,
            title: c.title,
            closed: c.closed,
        });
    }
    for gone in old.iter().filter(|o| !out.iter().any(|x| x.id == o.id)) {
        let n = own_tables::with_option(conn, table, coll_id, &def.id, &gone.id, multiple)?;
        if n > 0 {
            return Err(ApiError::conflict(
                "option_in_use",
                format!("{n} record(s) hold the option `{}`.", gone.title.get("en")),
            )
            .details(json!({ "option": gone.id, "records": n })));
        }
    }
    Ok(out)
}

/// Names of the live pages and forms that show the field of this collection.
pub(super) fn uses(
    conn: &Connection,
    ws: &str,
    coll_id: &str,
    field: &str,
) -> Result<Vec<String>, ApiError> {
    let mut out = Vec::new();
    for p in pages::list(conn, ws)?
        .iter()
        .filter(|p| p.archived_at.is_none())
    {
        if p.blocks.iter().any(|b| block_shows(b, coll_id, field)) {
            out.push(p.name.clone());
        }
    }
    for f in forms::of_collection(conn, coll_id)?
        .iter()
        .filter(|f| f.archived_at.is_none())
    {
        if f.groups.iter().any(|g| g.fields.iter().any(|x| x == field)) {
            out.push(f.name.clone());
        }
    }
    Ok(out)
}

/// Names of the live pages whose filters or widgets read the field's values: a new type
/// would make them mean something else, so they are changed first.
pub(super) fn read_by(
    conn: &Connection,
    ws: &str,
    coll_id: &str,
    field: &str,
) -> Result<Vec<String>, ApiError> {
    Ok(pages::list(conn, ws)?
        .into_iter()
        .filter(|p| p.archived_at.is_none())
        .filter(|p| {
            p.blocks.iter().any(|b| match b {
                PageBlock::View(v) => {
                    v.collection == coll_id
                        && v.filters
                            .as_ref()
                            .is_some_and(|fs| fs.iter().any(|f| f.field == field))
                }
                PageBlock::Widget(_) => block_shows(b, coll_id, field),
            })
        })
        .map(|p| p.name)
        .collect())
}

pub(crate) fn block_shows(b: &PageBlock, coll_id: &str, field: &str) -> bool {
    match b {
        PageBlock::View(v) => {
            v.collection == coll_id
                && (v
                    .columns
                    .as_ref()
                    .is_some_and(|c| c.iter().any(|x| x == field))
                    || v.sort.as_ref().is_some_and(|s| s.field == field)
                    || v.filters
                        .as_ref()
                        .is_some_and(|fs| fs.iter().any(|f| f.field == field))
                    || v.badge.as_deref() == Some(field)
                    || v.text.as_deref() == Some(field)
                    || v.group_by.as_deref() == Some(field)
                    || v.export
                        .as_ref()
                        .is_some_and(|x| x.columns.iter().any(|c| c == field))
                    || v.groups
                        .as_ref()
                        .is_some_and(|gs| gs.iter().any(|g| g.fields.iter().any(|f| f == field))))
        }
        PageBlock::Widget(w) if crate::commands::block_defs::kept_reads(w, coll_id, field) => true,
        PageBlock::Widget(w) => {
            w.targets.values().any(|c| c == coll_id)
                && (w.filters.iter().any(|f| f.field == field)
                    || w.field.as_ref().is_some_and(|s| {
                        s.field.as_deref() == Some(field)
                            || s.date == field
                            || s.by.as_deref() == Some(field)
                            || s.split.as_deref() == Some(field)
                            || s.filters.iter().any(|f| f.field == field)
                    }))
        }
    }
}
