//! The author's side of a data package (docs/079, part 6): the plan set on the draft and
//! checked, kept when the records are taken again, required to publish; and the package
//! as its page shows it.

use rusqlite::Connection;
use serde_json::{json, Value as Json};

use super::{check::check, Pack, Plan};
use crate::commands::market::content::{Content, DATA, SECTION};
use crate::db::market::{self, Build};
use crate::error::ApiError;

/// Rows of each table the package's page shows.
const SHOWN_ROWS: usize = 5;

/// What the caller sees of a build: the draft for those who change it, else the last
/// version.
pub fn content_for(conn: &Connection, b: &Build, editor: bool) -> Result<Content, ApiError> {
    if editor || b.version == 0 {
        draft(conn, &b.id)
    } else {
        crate::commands::market::install::last(conn, b)
    }
}

fn draft(conn: &Connection, id: &str) -> Result<Content, ApiError> {
    let text = market::draft_content(conn, id)?.ok_or_else(|| ApiError::not_found("build"))?;
    Ok(serde_json::from_str(&text).map_err(|e| anyhow::anyhow!("build {id}: {e}"))?)
}

fn pack(c: &Content) -> Result<&Pack, ApiError> {
    c.data
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("a data build without data").into())
}

/// The plan of a data build's draft, checked; the section build it names links to it.
pub fn set_plan(conn: &Connection, b: &Build, plan: Plan, now: i64) -> Result<Build, ApiError> {
    if b.kind != DATA {
        return Err(ApiError::invalid("not_data", "only a data package has a plan").field("kind"));
    }
    let mut c = draft(conn, &b.id)?;
    check(pack(&c)?, &plan)?;
    if let Some(owner) = &plan.section_build {
        let ok =
            market::get(conn, owner)?.is_some_and(|o| o.kind == SECTION && o.archived_at.is_none());
        if !ok {
            return Err(ApiError::invalid("invalid_plan", "no such section build")
                .field("plan.section_build"));
        }
    }
    market::set_part_of(conn, &b.id, plan.section_build.as_deref())?;
    if let Some(p) = c.data.as_mut() {
        p.plan = Some(plan);
    }
    market::set_content(
        conn,
        &b.id,
        &serde_json::to_string(&c)?,
        super::super::content::VERSION,
        &b.preview.to_string(),
        now,
    )?;
    market::get(conn, &b.id)?.ok_or_else(|| ApiError::not_found("build"))
}

/// Records taken again keep the plan of the draft before; it must still fit them.
pub fn carry_plan(conn: &Connection, id: &str, fresh: &mut Content) -> Result<(), ApiError> {
    let old = draft(conn, id)?;
    let plan = old.data.and_then(|d| d.plan);
    if let (Some(p), Some(plan)) = (fresh.data.as_mut(), plan) {
        check(p, &plan)?;
        p.plan = Some(plan);
    }
    Ok(())
}

/// A data package is published with a plan that fits it.
pub fn publishable(conn: &Connection, b: &Build) -> Result<(), ApiError> {
    if b.kind != DATA {
        return Ok(());
    }
    let c = draft(conn, &b.id)?;
    let p = pack(&c)?;
    let plan = p.plan.as_ref().ok_or_else(|| {
        ApiError::invalid("no_plan", "set the package's form before publishing").field("plan")
    })?;
    check(p, plan)
}

/// The package for its page: the plan, and each table with its count and first rows.
pub fn show(c: &Content) -> Json {
    let Some(p) = &c.data else { return Json::Null };
    let tables: Vec<Json> = p
        .tables
        .iter()
        .map(|t| {
            json!({
                "key": t.key,
                "name": t.name,
                "interface": t.interface,
                "count": t.records.len(),
                "fields": t.fields.iter().map(|f| json!({ "id": f.id, "type": f.type_id, "title": t.titles.get(&f.id) })).collect::<Vec<_>>(),
                "rows": t.records.iter().take(SHOWN_ROWS).map(|r| &r.fields).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({ "plan": p.plan, "tables": tables })
}
