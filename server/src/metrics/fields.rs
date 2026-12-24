//! Which fields a metric may read and how: numbers to aggregate, dates to make a series
//! in time, choices to make a series by option. The same rules check package files and
//! the field series a block chooses.

use super::def::{Agg, MetricDef, Part};
use crate::fields::Field;
use crate::views::Fields;

/// Every record has these; both are moments.
pub const COMMON_DATES: &[&str] = &["created_at", "updated_at"];

/// A number field: its stored integer and the scale that makes it a decimal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Numeric {
    pub scale: u32,
    pub money: bool,
    /// Seconds of a duration: shown as hours and minutes.
    pub duration: bool,
}

pub fn numeric(f: &Field) -> Option<Numeric> {
    let scale = f.def.options.scale;
    match f.def.type_id.as_str() {
        "core.integer" | "core.duration" => Some(Numeric {
            scale: 0,
            money: false,
            duration: f.def.type_id == "core.duration",
        }),
        "core.decimal" => Some(Numeric {
            scale: scale.unwrap_or(2),
            money: false,
            duration: false,
        }),
        "core.money" => Some(Numeric {
            scale: scale.unwrap_or(2),
            money: true,
            duration: false,
        }),
        _ => None,
    }
}

/// How a date is stored: a day as text, or a moment in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateKind {
    Day,
    Moment,
}

pub fn date_kind(fields: &Fields, id: &str) -> Option<DateKind> {
    if COMMON_DATES.contains(&id) {
        return Some(DateKind::Moment);
    }
    match fields.get(id)?.def.type_id.as_str() {
        "core.date" => Some(DateKind::Day),
        "core.datetime" => Some(DateKind::Moment),
        _ => None,
    }
}

/// Fields a metric is split by besides dates: options of a choice, records a reference
/// points to.
fn splits(fields: &Fields, id: &str) -> bool {
    fields
        .get(id)
        .is_some_and(|f| matches!(f.def.type_id.as_str(), "core.choice" | "core.ref"))
}

fn op_name(op: Agg) -> String {
    serde_json::to_value(op)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// What is wrong with a metric over these fields; empty: nothing.
pub fn problems(m: &MetricDef, fields: &Fields) -> Vec<String> {
    let mut out = Vec::new();
    let op = m.value.op;
    match (&m.value.field, op.needs_field()) {
        (None, true) => out.push(format!("value: `{op:?}` needs a field").to_lowercase()),
        (Some(_), false) => out.push("value: count and streak take no field".into()),
        (Some(id), true) => match fields.get(id) {
            None => out.push(format!("value: no field `{id}`")),
            Some(f) if numeric(f).is_none() => {
                out.push(format!("value: `{id}` is not a number or money field"))
            }
            Some(_) => {}
        },
        (None, false) => {}
    }
    match &m.by {
        Some(by) => match (date_kind(fields, &by.field), by.period, by.part) {
            (_, Some(_), Some(_)) => out.push("by: a period or a part, not both".into()),
            (Some(DateKind::Day), None, Some(Part::Hour)) => out.push(format!(
                "by: `{}` is a date without time: no hours",
                by.field
            )),
            (Some(_), None, None) => out.push(format!(
                "by: `{}` is a date; add a period or a part",
                by.field
            )),
            (None, Some(_), _) | (None, _, Some(_)) => {
                out.push(format!("by: `{}` is not a date field", by.field))
            }
            (None, None, None) if !splits(fields, &by.field) => out.push(format!(
                "by: `{}` is not a date, choice or reference field",
                by.field
            )),
            _ => {}
        },
        None if op == Agg::Streak => out.push("streak: give `by` with a date field".into()),
        None => {}
    }
    if op == Agg::Streak && m.by.as_ref().is_some_and(|b| b.period.is_none()) {
        out.push("streak: `by` must be a date with a period".into());
    }
    if let Some(split) = &m.split {
        if !splits(fields, &split.field) {
            out.push(format!(
                "split: `{}` is not a choice or reference field",
                split.field
            ));
        }
        if m.by.as_ref().is_some_and(|b| b.field == split.field) {
            out.push("split: the same field as `by`".into());
        }
        if op == Agg::Streak {
            out.push("split: not for a streak".into());
        }
    }
    if let Some(d) = &m.date {
        if date_kind(fields, d).is_none() {
            out.push(format!("date: `{d}` is not a date field"));
        }
    }
    if op.by_days() {
        if m.range_field().is_none() {
            out.push(format!("{}: give a date (`by` or `date`)", op_name(op)));
        }
        if m.by.as_ref().is_some_and(|b| b.period.is_none()) {
            out.push(format!(
                "{}: `by` may only be periods of a date",
                op_name(op)
            ));
        }
    }
    if let Some(sign) = &m.sign {
        if op != Agg::Sum {
            out.push("sign: only for `sum`".into());
        }
        match fields.get(&sign.field) {
            Some(f) if f.def.type_id == "core.choice" => {
                let known = f.def.options.options.as_deref().unwrap_or_default();
                for o in &sign.minus {
                    if !known.iter().any(|x| &x.id == o) {
                        out.push(format!("sign: `{}` has no option `{o}`", sign.field));
                    }
                }
            }
            _ => out.push(format!("sign: `{}` is not a choice field", sign.field)),
        }
    }
    if let Some(w) = &m.within {
        if date_kind(fields, &w.field).is_none() {
            out.push(format!("within: `{}` is not a date field", w.field));
        }
        if m.period().is_some() {
            out.push("within: a series in time has its own range".into());
        }
    }
    if let Err(e) = fields.check_filters(&m.filters) {
        out.push(format!("where: {e}"));
    }
    out
}
