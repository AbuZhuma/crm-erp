//! What a widget is made of, checked the same for a file and for a block that keeps one
//! (docs/070): its kind, targets, series, source and lines. What its metrics and source
//! read is checked by the caller against the fields it knows.

use super::fields::date_kind;
use super::widget::{
    data_of, shows_metrics, Data, Source, WidgetDef, MAX_LINES, MAX_SERIES, WIDGET_KINDS,
};
use crate::packages::decimal_ok;
use crate::views::Fields;

pub const MAX_TARGETS: usize = 4;
const MAX_LIST: u32 = 20;
const MAX_LIST_COLUMNS: usize = 6;

/// What is wrong with the shape of a widget; empty: nothing. An unknown kind is the only
/// problem told then.
pub fn shape_problems(w: &WidgetDef) -> Vec<String> {
    if !WIDGET_KINDS.iter().any(|(k, ..)| *k == w.kind) {
        let known: Vec<&str> = WIDGET_KINDS.iter().map(|(k, ..)| *k).collect();
        return vec![format!(
            "unknown kind `{}`; known: {}",
            w.kind,
            known.join(", ")
        )];
    }
    let mut out = Vec::new();
    if matches!(data_of(&w.kind), Some(Data::Own(_))) {
        if !w.targets.is_empty() || !w.series.is_empty() || w.source.is_some() {
            out.push(format!(
                "`{}` finds its tables itself: no targets, series or source",
                w.kind
            ));
        }
    } else if data_of(&w.kind) == Some(Data::Target) {
        if w.targets.len() != 1 || !w.series.is_empty() || w.source.is_some() {
            out.push(format!(
                "`{}` works over one table: one target, no series or source",
                w.kind
            ));
        }
    } else if w.targets.is_empty() || w.targets.len() > MAX_TARGETS {
        out.push(format!("targets: 1 to {MAX_TARGETS}"));
    }
    for (n, t) in w.targets.iter().enumerate() {
        if w.targets[..n].iter().any(|x| x.key == t.key) {
            out.push(format!("target `{}` is listed twice", t.key));
        }
    }
    if shows_metrics(&w.kind) {
        out.extend(series_problems(w));
    } else if data_of(&w.kind) == Some(Data::Records) {
        if !w.series.is_empty() {
            out.push("series are for numbers, charts and progress".into());
        }
        match &w.source {
            Some(s) if w.target(&s.target).is_none() => {
                out.push(format!("source: no target `{}`", s.target))
            }
            Some(_) => {}
            None => out.push(format!("`{}` shows records: give [source]", w.kind)),
        }
    }
    if w.transform.is_some() && w.kind != "core.chart" {
        out.push("transform: for charts".into());
    }
    if w.lines.len() > MAX_LINES || (!w.lines.is_empty() && w.kind != "core.chart") {
        out.push(format!("lines: up to {MAX_LINES}, on charts only"));
    }
    out.extend(
        w.lines
            .iter()
            .filter(|l| !decimal_ok(&l.value))
            .map(|l| format!("lines: `{}` is not a number", l.value)),
    );
    out
}

fn series_problems(w: &WidgetDef) -> Vec<String> {
    let mut out = Vec::new();
    let want = match (w.kind.as_str(), w.ratio) {
        (_, Some(_)) => 2..=2,
        ("core.number" | "core.calendar" | "core.share" | "core.pivot", _) => 1..=1,
        ("core.progress", _) => 2..=2,
        _ => 1..=MAX_SERIES,
    };
    if w.ratio.is_some() && !matches!(w.kind.as_str(), "core.number" | "core.chart") {
        out.push("ratio: for numbers and charts".into());
    }
    if !want.contains(&w.series.len()) {
        out.push(format!(
            "series: {} to {} for `{}`",
            want.start(),
            want.end(),
            w.kind
        ));
    }
    if w.source.is_some() {
        out.push("source is for countdowns and lists".into());
    }
    for (n, s) in w.series.iter().enumerate() {
        if w.target(&s.target).is_none() {
            out.push(format!("series #{}: no target `{}`", n + 1, s.target));
        }
    }
    out
}

/// What the source of a countdown or a list reads, over the fields of its table.
pub fn source_problems(kind: &str, s: &Source, fields: &Fields) -> Vec<String> {
    let mut out = Vec::new();
    if !(1..=MAX_LIST).contains(&s.limit) {
        out.push(format!("source: limit 1 to {MAX_LIST}"));
    }
    if let Err(e) = fields.check_filters(&s.filters) {
        out.push(format!("source: where: {e}"));
    }
    if let Some(sort) = &s.sort {
        if let Err(e) = fields.check_sort(sort) {
            out.push(format!("source: {e}"));
        }
    }
    if kind == "core.countdown" {
        match &s.date {
            Some(d) if date_kind(fields, d).is_some() => {}
            _ => out.push("source: a countdown needs `date`, a date field".into()),
        }
    } else if s.columns.is_empty() || s.columns.len() > MAX_LIST_COLUMNS {
        out.push(format!("source: columns 1 to {MAX_LIST_COLUMNS}"));
    } else if let Err(e) = fields.check_columns(&s.columns) {
        out.push(format!("source: {e}"));
    }
    out
}
