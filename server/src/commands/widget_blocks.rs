//! Checks of a widget block (docs/023): the widget exists, its targets are bound to
//! tables of the workspace that fit, its own goals, period and range make sense, and the
//! field series it may choose reads fields its table has.

use chrono::NaiveDate;
use rusqlite::Connection;

use super::access::Access;
use super::block_defs::Shown;
use super::blocks::bad;
use super::rules::check_targets;
use crate::db::collections;
use crate::error::ApiError;
use crate::metrics::buckets;
use crate::metrics::def::{MetricDef, Period, FIELD_SERIES};
use crate::metrics::fields::problems;
use crate::metrics::widget::{reads, WidgetBlock, FLASHCARDS, MAX_TITLE, MAX_WIDTH};

const MAX_SKIP: usize = 100;
/// New flashcards a block may give in a day (docs/078).
pub const MAX_NEW_PER_DAY: u16 = 200;
use crate::fields::Field;
use crate::packages::{own, Registry};
use crate::views::Fields;

/// The fields metrics may read in a table of the workspace: its schema's columns, an own
/// table's too; extra fields of a table live elsewhere.
pub fn metric_fields(
    conn: &Connection,
    reg: &Registry,
    ws_id: &str,
    coll_id: &str,
) -> Result<Fields, ApiError> {
    let coll =
        collections::get(conn, ws_id, coll_id)?.ok_or_else(|| ApiError::not_found("collection"))?;
    let schema = own::schema_of(reg, &coll)
        .ok_or_else(|| anyhow::anyhow!("unknown schema {}", coll.schema_id))?;
    Ok(Fields {
        list: schema
            .fields
            .iter()
            .filter_map(|f| Field::new(f.def.clone()).ok())
            .collect(),
        exact: true,
    })
}

pub fn parse_day(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

/// Does the widget show a series in time, so a period applies to it?
pub fn in_time(reg: &Registry, w: &Shown) -> bool {
    w.def.uses_field_series() || w.metrics(reg).iter().any(|m| m.period().is_some())
}

/// Does a range of days apply to what the widget counts?
pub fn ranged(reg: &Registry, w: &Shown) -> bool {
    w.def.uses_field_series() || w.metrics(reg).iter().any(|m| m.range_field().is_some())
}

pub fn check(
    conn: &Connection,
    reg: &Registry,
    a: &Access,
    n: usize,
    b: &WidgetBlock,
) -> Result<(), ApiError> {
    let at = |what: &str| format!("blocks.{n}.{what}");
    let shown = match (&b.widget, &b.def) {
        (Some(_), Some(_)) | (None, None) => {
            return Err(bad(at("widget"), "name a widget or keep one in `def`"))
        }
        (Some(id), None) => {
            Shown::of(reg, b).ok_or_else(|| bad(at("widget"), format!("no widget `{id}`")))?
        }
        (None, Some(_)) => Shown::of(reg, b).ok_or_else(|| anyhow::anyhow!("a kept widget"))?,
    };
    let w = &shown.def;
    if let Some(spec) = &b.def {
        super::widget_specs::check_shape(spec, w).map_err(|m| bad(at("def"), m))?;
    }
    check_targets(conn, reg, a, &w.targets, &b.targets, false)?;
    if let Some(spec) = &b.def {
        super::widget_specs::check_fields(conn, reg, a, b, spec)?.map_err(|m| bad(at("def"), m))?;
    }
    if let Some(t) = &b.title {
        if t.trim().is_empty() || t.chars().count() > MAX_TITLE || t.trim() != t {
            return Err(bad(
                at("title"),
                format!("1 to {MAX_TITLE} characters, no spaces at the ends"),
            ));
        }
    }
    if !(1..=MAX_WIDTH).contains(&b.width) {
        return Err(bad(at("width"), format!("1 to {MAX_WIDTH} columns")));
    }
    if b.lines.len() > w.lines.len() {
        return Err(bad(
            at("lines"),
            format!("the widget has {} goal lines", w.lines.len()),
        ));
    }
    if let Some(v) = b.lines.iter().find(|v| !crate::packages::decimal_ok(v)) {
        return Err(bad(at("lines"), format!("`{v}` is not a number")));
    }
    if !b.skip.is_empty() {
        let ifaces = reads(&w.kind);
        if ifaces.is_empty() {
            return Err(bad(
                at("skip"),
                "only a widget that finds its tables leaves some out",
            ));
        }
        if b.skip.len() > MAX_SKIP {
            return Err(bad(at("skip"), format!("at most {MAX_SKIP} tables")));
        }
        for id in &b.skip {
            let Some(c) = collections::get(conn, &a.ws.id, id)? else {
                return Err(bad(at("skip"), format!("no table `{id}` in the workspace")));
            };
            if !ifaces.iter().any(|i| reg.fits_collection(&c, i)) {
                return Err(bad(
                    at("skip"),
                    format!("the widget does not show table `{id}`"),
                ));
            }
        }
    }
    check_cards(conn, reg, a, b, &w.kind, &at)?;
    if !in_time(reg, &shown) && b.period.is_some() {
        return Err(bad(at("period"), "the widget shows no series in time"));
    }
    if !ranged(reg, &shown) && b.pinned() {
        return Err(bad(at("from"), "the widget counts no dates"));
    }
    if b.chart.is_some() && w.kind != "core.chart" {
        return Err(bad(at("chart"), "a style is for charts"));
    }
    if b.transform.is_some() && (w.kind != "core.chart" || !in_time(reg, &shown)) {
        return Err(bad(at("transform"), "for charts of a series in time"));
    }
    let day = |s: &Option<String>, what: &str| -> Result<Option<NaiveDate>, ApiError> {
        s.as_deref()
            .map(|v| parse_day(v).ok_or_else(|| bad(at(what), "a date like 2026-12-31")))
            .transpose()
    };
    if let (Some(from), Some(to)) = (day(&b.from, "from")?, day(&b.to, "to")?) {
        buckets::list(from, to, b.period.unwrap_or(Period::Day)).map_err(|m| bad(at("to"), m))?;
    }
    match (w.uses_field_series(), &b.field) {
        (true, None) => Err(bad(
            at("field"),
            "choose the field, the date and how to count",
        )),
        (false, Some(_)) => Err(bad(at("field"), "the widget does not count a chosen field")),
        (true, Some(fs)) => {
            let key = &w
                .series
                .iter()
                .find(|s| s.metric == FIELD_SERIES)
                .map(|s| s.target.clone());
            let coll_id = key
                .as_ref()
                .and_then(|k| b.targets.get(k))
                .cloned()
                .unwrap_or_default();
            let fields = metric_fields(conn, reg, &a.ws.id, &coll_id)?;
            let m = MetricDef::field_series(fs, b.period.unwrap_or(Period::Day));
            match problems(&m, &fields).into_iter().next() {
                Some(e) => Err(bad(at("field"), e)),
                None => Ok(()),
            }
        }
        (false, None) => Ok(()),
    }
}

/// A flashcards block's new cards a day and its conditions, over the table its target is
/// bound to; other blocks have neither.
fn check_cards(
    conn: &Connection,
    reg: &Registry,
    a: &Access,
    b: &WidgetBlock,
    kind: &str,
    at: &dyn Fn(&str) -> String,
) -> Result<(), ApiError> {
    if kind != FLASHCARDS {
        if b.new_per_day.is_some() {
            return Err(bad(at("new_per_day"), "only a flashcards block has it"));
        }
        if !b.filters.is_empty() {
            return Err(bad(at("where"), "only a flashcards block has it"));
        }
        return Ok(());
    }
    if let Some(n) = b.new_per_day {
        if !(1..=MAX_NEW_PER_DAY).contains(&n) {
            return Err(bad(at("new_per_day"), format!("1 to {MAX_NEW_PER_DAY}")));
        }
    }
    if b.filters.is_empty() {
        return Ok(());
    }
    let Some(coll) = b.targets.values().next() else {
        return Ok(());
    };
    metric_fields(conn, reg, &a.ws.id, coll)?
        .check_filters(&b.filters)
        .map_err(|m| bad(at("where"), m))
}
