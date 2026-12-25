//! A table as an Excel file (docs/032): the same rows and columns as its CSV, on one
//! sheet. Numbers stay numbers, days are dates and time is hours and minutes, so the file
//! can be counted further; the rest is the text the CSV has.

use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::Value as Json;

use super::export::{self, Column, Kind, Plan};
use super::export_table::{Cell, Table};
use super::export_xlsx;
use super::{Caller, Env};
use crate::error::ApiError;
use crate::i18n::Lang;

/// The whole file, built in memory: at most [`export::MAX_ROWS`] rows.
pub fn xlsx(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    plan: &Plan,
) -> Result<Vec<u8>, ApiError> {
    let s = Lang::from_tag(&plan.lang)
        .unwrap_or(Lang::DEFAULT)
        .strings();
    let mut rows = Vec::new();
    export::each(conn, env, caller, plan, |item| {
        rows.push(plan.columns.iter().map(|c| typed(plan, c, item)).collect());
        true
    })?;
    let t = Table {
        title: plan.table.clone(),
        range: None,
        head: plan.columns.iter().map(|c| c.title.clone()).collect(),
        rows,
        notes: Vec::new(),
    };
    Ok(export_xlsx::table_book(&t, s).map_err(|e| anyhow::anyhow!("xlsx: {e}"))?)
}

/// A cell with its type kept where a spreadsheet can count it.
fn typed(plan: &Plan, c: &Column, item: &Json) -> Cell {
    if let Kind::Field(f, extra) = &c.kind {
        let v = &item[if *extra { "extra" } else { "fields" }][f.id()];
        let found = match f.def.type_id.as_str() {
            "core.integer" | "core.decimal" => number(v).map(Cell::Number),
            "core.duration" => v.as_i64().map(Cell::Duration),
            "core.date" => v
                .as_str()
                .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
                .map(Cell::Day),
            _ => None,
        };
        if let Some(cell) = found {
            return cell;
        }
    }
    let (text, _) = export::cell(plan, c, item);
    if text.is_empty() {
        Cell::Empty
    } else {
        Cell::Text(text)
    }
}

/// A number as the API writes it: a JSON number, or a decimal in a string.
fn number(v: &Json) -> Option<String> {
    match v {
        Json::Number(n) => Some(n.to_string()),
        Json::String(s) if s.parse::<f64>().is_ok() => Some(s.clone()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::number;
    use serde_json::json;

    #[test]
    fn numbers_come_as_numbers_or_decimal_strings() {
        assert_eq!(number(&json!(3)).as_deref(), Some("3"));
        assert_eq!(number(&json!("2.50")).as_deref(), Some("2.50"));
        assert_eq!(number(&json!("two")), None);
        assert_eq!(number(&json!(null)), None);
    }
}
