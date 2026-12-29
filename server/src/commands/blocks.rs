//! Checks of what pages and own forms name: blocks (a view over a collection of the
//! section, with a form and settings; or a widget, see `widget_blocks.rs`) and the
//! fields of a collection.

use rusqlite::Connection;

use super::access::Access;
use crate::db::collections::{self, Collection};
use crate::db::forms;
use crate::error::ApiError;
use crate::fields::{Field, Title};
use crate::packages::Registry;
use crate::views::{
    Block, ExportFormat, Fields, Group, PageBlock, FORM_KIND, MAX_BLOCKS, NOTEBOOK_KIND,
};

pub(super) fn bad(field: String, message: impl Into<String>) -> ApiError {
    ApiError::invalid("invalid_block", message).field(field)
}

/// Every field of a collection: its schema's, then its own.
pub fn collection_fields(reg: &Registry, c: &Collection) -> Result<Fields, ApiError> {
    let schema = crate::packages::own::schema_of(reg, c)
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
/// counts, so a page can be saved while its blocks wait to be changed; a widget block
/// that is already on the page (`old`) is not checked again for the same reason.
pub fn check(
    conn: &Connection,
    reg: &Registry,
    a: &Access,
    section_id: &str,
    blocks: &[PageBlock],
    old: &[PageBlock],
) -> Result<(), ApiError> {
    if blocks.len() > MAX_BLOCKS {
        return Err(ApiError::invalid(
            "invalid_block",
            format!("at most {MAX_BLOCKS} blocks on a page"),
        )
        .field("blocks"));
    }
    for (n, b) in blocks.iter().enumerate() {
        match b {
            PageBlock::View(v) => check_view(conn, reg, &a.ws.id, section_id, n, v)?,
            PageBlock::Widget(_) if old.contains(b) => {}
            PageBlock::Widget(w) => super::widget_blocks::check(conn, reg, a, n, w)?,
        }
    }
    Ok(())
}

fn check_view(
    conn: &Connection,
    reg: &Registry,
    ws_id: &str,
    section_id: &str,
    n: usize,
    b: &Block,
) -> Result<(), ApiError> {
    let at = |what: &str| format!("blocks.{n}.{what}");
    let view = reg
        .views
        .get(&b.view)
        .ok_or_else(|| bad(at("view"), format!("no view `{}`", b.view)))?;
    let notebook = view.view_kind == NOTEBOOK_KIND;
    // A notebook may gather the texts of a table of another section (docs/091).
    let coll = collections::get(conn, ws_id, &b.collection)?
        .filter(|c| notebook || c.section_id == section_id)
        .ok_or_else(|| bad(at("collection"), "no such collection in this section"))?;
    if !reg.fits_collection(&coll, &view.requires) {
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
    if view.view_kind == FORM_KIND
        && (b.columns.is_some()
            || b.sort.is_some()
            || b.filters.is_some()
            || b.badge.is_some()
            || b.export.is_some())
    {
        return Err(bad(
            format!("blocks.{n}"),
            "a form block shows no records: no columns, sort, filters, badge or export",
        ));
    }
    if b.badge.is_some() && view.view_kind != "core.cards" {
        return Err(bad(at("badge"), "a badge is for cards"));
    }
    if !notebook && (b.text.is_some() || b.group_by.is_some()) {
        return Err(bad(
            format!("blocks.{n}"),
            "`text` and `group_by` are for a notebook",
        ));
    }
    let fields = collection_fields(reg, &coll)?;
    if let Some(text) = &b.text {
        fields.check_text(text).map_err(|m| bad(at("text"), m))?;
    }
    if let Some(by) = &b.group_by {
        fields
            .check_group_by(by)
            .map_err(|m| bad(at("group_by"), m))?;
    }
    fields
        .check_block(b)
        .map_err(|m| bad(format!("blocks.{n}"), m))?;
    if let Some(badge) = &b.badge {
        fields.check_badge(badge).map_err(|m| bad(at("badge"), m))?;
    }
    if let Some(x) = &b.export {
        check_export(&fields, x).map_err(|m| bad(at("export"), m))?;
    }
    if let Some(groups) = &b.groups {
        if b.form.is_some() {
            return Err(bad(at("groups"), "a form of its own or `form`, not both"));
        }
        check_groups(&fields, groups).map_err(|m| bad(at("groups"), m))?;
    }
    Ok(())
}

/// A CSV format of a block: a title in words, known columns, a separator.
fn check_export(fields: &Fields, x: &ExportFormat) -> Result<(), String> {
    if [&x.title.ru, &x.title.en].iter().any(|t| !short_text(t)) {
        return Err(format!(
            "title: 1 to {MAX_TEXT} characters in both languages"
        ));
    }
    fields.check_export(x)
}

/// Groups of a form a block keeps: titles in words, known fields, each once.
fn check_groups(fields: &Fields, groups: &[Group]) -> Result<(), String> {
    for (n, g) in groups.iter().enumerate() {
        let ok = match &g.title {
            Title::Plain(t) => short_text(t),
            Title::Both(t) => short_text(&t.ru) && short_text(&t.en),
        };
        if !ok {
            return Err(format!(
                "group {}: a title of 1 to {MAX_TEXT} characters",
                n + 1
            ));
        }
    }
    fields.check_groups(groups)
}

const MAX_TEXT: usize = 120;

fn short_text(t: &str) -> bool {
    !t.trim().is_empty() && t.trim() == t && t.chars().count() <= MAX_TEXT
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
        return if reg.fits_collection(coll, &f.requires) {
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
