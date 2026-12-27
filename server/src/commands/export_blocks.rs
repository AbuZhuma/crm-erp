//! Exports of analytics (docs/027): a block of a page or a result of the report builder
//! as CSV, a whole page as an Excel file. What is counted, and who may see it, is exactly
//! what the block's data API answers; this only names and lays it out.

use rusqlite::Connection;
use serde_json::json;

use super::access::{self, Access, Need};
use super::block_defs::Shown;
use super::export_items;
use super::export_labels as labels;
use super::export_plan::plan_table;
use super::export_table::{self, Table};
use super::export_xlsx::{self, Block};
use super::metrics::{query_as, QueryInput};
use super::widget_data::{self, Item};
use super::{Caller, Env};
use crate::db::{pages, sections};
use crate::error::ApiError;
use crate::i18n::{Lang, Strings};
use crate::metrics::def::FIELD_SERIES;
use crate::metrics::widget::{shows_metrics, WidgetBlock, WidgetDef, MAX_TITLE};
use crate::views::PageBlock;

const PLAN: &str = "core.task_plan";

pub struct File {
    pub name: String,
    pub content_type: &'static str,
    pub bytes: Vec<u8>,
}

const CSV: &str = "text/csv; charset=utf-8";
pub const XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

fn lang_of(caller: &Caller) -> (&'static str, &'static Strings) {
    let lang = caller
        .user
        .lang
        .as_deref()
        .and_then(Lang::from_tag)
        .unwrap_or(Lang::DEFAULT);
    (lang.code(), lang.strings())
}

fn not_exportable() -> ApiError {
    ApiError::bad_request("not_exportable", "this block shows records, not numbers")
}

/// A block's table, none when its kind has no numbers.
fn block_table(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    a: &Access,
    b: &WidgetBlock,
    shown: &Shown,
    params: &[(String, String)],
) -> Result<Option<Table>, ApiError> {
    let w = &shown.def;
    let (lang, s) = lang_of(caller);
    let title = b
        .title
        .clone()
        .unwrap_or_else(|| w.title.get(lang).to_string());
    if w.kind == PLAN {
        return plan_table(conn, env, caller, a, params, title, s, lang).map(Some);
    }
    if !shows_metrics(&w.kind) {
        return Ok(None);
    }
    let items = widget_data::items(conn, env, caller, a, b, shown, params)?;
    let named: Vec<(String, &Item)> = items
        .iter()
        .map(|i| (series_name(w, i, &title, lang), i))
        .collect();
    let lines: Vec<(String, String)> = w
        .lines
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let value = b.lines.get(i).unwrap_or(&l.value).clone();
            (l.title.get(lang).to_string(), value)
        })
        .collect();
    export_items::of_items(conn, env, a, s, lang, title, &named, &lines).map(Some)
}

/// The series' own title, else its metric's; a field series or a ratio is the block.
fn series_name(w: &WidgetDef, item: &Item, block: &str, lang: &str) -> String {
    let metric = item.json["metric"].as_str().unwrap_or_default();
    let target = item.json["target"].as_str().unwrap_or_default();
    let own = w
        .series
        .iter()
        .find(|s| s.metric == metric && s.target == target)
        .and_then(|s| s.title.as_ref());
    if let Some(t) = own {
        return t.get(lang).to_string();
    }
    if w.ratio.is_some() || metric == FIELD_SERIES {
        return block.to_string();
    }
    item.def
        .as_ref()
        .map_or_else(|| metric.to_string(), |m| m.title.get(lang).to_string())
}

/// `GET /pages/{id}/blocks/{n}/export`: the block's numbers as CSV.
pub fn block_csv(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    page_id: &str,
    n: usize,
    params: &[(String, String)],
) -> Result<File, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    let (_, b, w) = widget_data::find(conn, env, &a, page_id, n)?;
    let t = block_table(conn, env, caller, &a, &b, &w, params)?.ok_or_else(not_exportable)?;
    Ok(csv_file(&t))
}

fn csv_file(t: &Table) -> File {
    File {
        name: format!("{}.csv", t.title),
        content_type: CSV,
        bytes: export_table::csv(t).into_bytes(),
    }
}

/// `POST /collections/{id}/query/export?title=`: a result of the report builder as CSV,
/// named as the screen names it.
pub fn query_csv(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    coll_id: &str,
    input: QueryInput,
    title: Option<&str>,
) -> Result<File, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    let (lang, s) = lang_of(caller);
    let (def, counted) = query_as(conn, env, caller, &a, coll_id, input)?;
    let title = match title.map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => t.chars().take(MAX_TITLE).collect(),
        None => super::collections::find(conn, &a, coll_id)?.name,
    };
    let item = Item {
        def: Some(def),
        json: json!({ "metric": FIELD_SERIES, "collection": coll_id, "result": counted }),
    };
    let t = export_items::of_items(
        conn,
        env,
        &a,
        s,
        lang,
        title.clone(),
        &[(title, &item)],
        &[],
    )?;
    Ok(csv_file(&t))
}

/// `GET /pages/{id}/export`: the page as an Excel file, over the page's range.
pub fn page_xlsx(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    page_id: &str,
    params: &[(String, String)],
) -> Result<File, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    let (lang, s) = lang_of(caller);
    let page = pages::get(conn, ws, page_id)?
        .filter(|p| a.sees_section(&p.section_id))
        .ok_or_else(|| ApiError::not_found("page"))?;
    let section = sections::get(conn, ws, &page.section_id)?
        .map(|s| s.name)
        .unwrap_or_default();
    let mut blocks = Vec::new();
    for block in &page.blocks {
        let PageBlock::Widget(b) = block else {
            continue;
        };
        let Some(w) = Shown::of(&env.reg, b) else {
            continue;
        };
        let title = b
            .title
            .clone()
            .unwrap_or_else(|| w.def.title.get(lang).to_string());
        let table = block_table(conn, env, caller, &a, b, &w, params)?;
        blocks.push(Block { title, table });
    }
    let about = about(caller, &a, &section, &page.name, params, s);
    let bytes =
        export_xlsx::workbook(&about, &blocks, s).map_err(|e| anyhow::anyhow!("xlsx: {e}"))?;
    Ok(File {
        name: format!("{section} — {}.xlsx", page.name),
        content_type: XLSX,
        bytes,
    })
}

/// The summary's lines: where, which days, when and by whom.
fn about(
    caller: &Caller,
    a: &Access,
    section: &str,
    page: &str,
    params: &[(String, String)],
    s: &Strings,
) -> Vec<(String, String)> {
    let get = |k: &str| params.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    let range = match (get("range"), get("from"), get("to")) {
        (Some("all"), ..) => s.export_range_all.to_string(),
        (_, Some(from), Some(to)) => labels::range_text(from, to, s),
        _ => s.export_range_own.to_string(),
    };
    let tz = super::metrics::tz_of(caller);
    let now = chrono::Utc::now().with_timezone(&tz);
    let at = format!(
        "{} {} ({})",
        labels::day_text(now.date_naive(), s),
        now.format("%H:%M"),
        tz.name()
    );
    [
        (s.export_workspace, a.ws.name.clone()),
        (s.export_section, section.to_string()),
        (s.export_page, page.to_string()),
        (s.export_range, range),
        (s.export_at, at),
        (s.export_by, caller.user.username.clone()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect()
}
