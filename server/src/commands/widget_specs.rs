//! A widget kept whole in its block (docs/070): its shape is checked as a file's, and
//! what its metrics and source read is checked against the tables its targets are bound
//! to. Targets themselves are checked by the caller, as for any widget block.

use rusqlite::Connection;

use super::access::Access;
use super::widget_blocks::metric_fields;
use crate::db::collections;
use crate::error::ApiError;
use crate::fields::I18n;
use crate::metrics::def::FIELD_SERIES;
use crate::metrics::fields::problems;
use crate::metrics::widget::{WidgetBlock, WidgetDef, WidgetSpec, MAX_SERIES, MAX_TITLE};
use crate::metrics::widget_check::{shape_problems, source_problems};
use crate::packages::Registry;
use crate::views::Fields;

/// What is wrong with the shape of the kept widget and its list of metrics.
pub fn check_shape(spec: &WidgetSpec, def: &WidgetDef) -> Result<(), String> {
    if let Some(e) = title_problem("title", &spec.title) {
        return Err(e);
    }
    if let Some(e) = shape_problems(def).into_iter().next() {
        return Err(e);
    }
    metric_list(spec)
}

/// What its metrics and source read, over the tables its targets are bound to; the
/// inner `Err` tells what is wrong in words.
pub fn check_fields(
    conn: &Connection,
    reg: &Registry,
    a: &Access,
    b: &WidgetBlock,
    spec: &WidgetSpec,
) -> Result<Result<(), String>, ApiError> {
    for s in &spec.series {
        if s.metric == FIELD_SERIES {
            continue;
        }
        let Some(fields) = bound_fields(conn, reg, a, b, &s.target)? else {
            continue;
        };
        let Some(m) = spec.metrics.iter().find(|m| m.id == s.metric) else {
            continue;
        };
        if let Some(e) = problems(&m.to_def(), &fields).into_iter().next() {
            return Ok(Err(format!("metric `{}`: {e}", m.id)));
        }
    }
    if let Some(s) = &spec.source {
        if let Some(fields) = bound_fields(conn, reg, a, b, &s.target)? {
            if let Some(e) = source_problems(&spec.kind, s, &fields).into_iter().next() {
                return Ok(Err(e));
            }
        }
    }
    Ok(Ok(()))
}

fn title_problem(what: &str, t: &I18n) -> Option<String> {
    let bad = |s: &str| s.trim().is_empty() || s.trim() != s || s.chars().count() > MAX_TITLE;
    (bad(&t.ru) || bad(&t.en)).then(|| {
        format!("{what}: 1 to {MAX_TITLE} characters in both languages, no spaces at the ends")
    })
}

/// Its metrics: each named by a series, once, with a title; every series' metric kept.
fn metric_list(spec: &WidgetSpec) -> Result<(), String> {
    if spec.metrics.len() > MAX_SERIES {
        return Err(format!("metrics: at most {MAX_SERIES}"));
    }
    for (n, m) in spec.metrics.iter().enumerate() {
        if m.id.trim().is_empty() || m.id.len() > 100 {
            return Err(format!("metrics #{}: an ID of 1 to 100 characters", n + 1));
        }
        if spec.metrics[..n].iter().any(|x| x.id == m.id) {
            return Err(format!("metric `{}` is listed twice", m.id));
        }
        if m.id == FIELD_SERIES {
            return Err(format!("`{FIELD_SERIES}` is the block's chosen field"));
        }
        if !spec.series.iter().any(|s| s.metric == m.id) {
            return Err(format!("metric `{}` is not in a series", m.id));
        }
        if let Some(e) = title_problem(&format!("metric `{}`", m.id), &m.title) {
            return Err(e);
        }
    }
    match spec
        .series
        .iter()
        .find(|s| s.metric != FIELD_SERIES && !spec.metrics.iter().any(|m| m.id == s.metric))
    {
        Some(s) => Err(format!("series: no metric `{}` in `metrics`", s.metric)),
        None => Ok(()),
    }
}

/// Fields of the table a target is bound to; none while it is not bound to a table of
/// the workspace, which the check of targets tells.
fn bound_fields(
    conn: &Connection,
    reg: &Registry,
    a: &Access,
    b: &WidgetBlock,
    key: &str,
) -> Result<Option<Fields>, ApiError> {
    let Some(id) = b.targets.get(key) else {
        return Ok(None);
    };
    if collections::get(conn, &a.ws.id, id)?.is_none() {
        return Ok(None);
    }
    metric_fields(conn, reg, &a.ws.id, id).map(Some)
}
