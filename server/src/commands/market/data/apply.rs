//! The answers applied to a package's records, without the database (docs/079, parts 2
//! and 4): records left out, tracks skipped, slots scaled to the hours, topics laid anew,
//! weeks and dates moved, values written. What comes out is what installing writes and
//! what the preview tells.

use std::collections::HashSet;

use chrono::NaiveDate;
use serde::Serialize;
use serde_json::{json, Value as Json};

use super::answers::{parse_date, Answers};
use super::layout::scale;
use super::moves::{move_dates, move_weeks};
use super::tracks::{lay_topics, skip};
use super::weeks::Weeks;
use super::{Action, Kind, Pack, Plan, Rec, Table};
use crate::error::ApiError;

pub const TRACK_ITEM: &str = "core.track_item";
pub const SLOT: &str = "core.slot";
pub(super) const RESERVE: &str = "reserve";

/// A table of the package after the answers.
pub struct Out {
    pub key: String,
    pub records: Vec<Rec>,
}

/// What the plan comes to, for the preview.
#[derive(Serialize, Default, Debug)]
pub struct Summary {
    pub start: String,
    pub end: String,
    pub weeks: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exam: Option<String>,
    /// Weeks of the part «from the start», and how many more its topics need.
    pub first_part: i64,
    pub over_weeks: i64,
    pub reserved: usize,
    pub reserved_hours: f64,
    /// Minutes a study day, by parts of the plan.
    pub days: Vec<Json>,
    pub records: usize,
    pub tables: Vec<Json>,
}

pub struct Applied {
    pub tables: Vec<Out>,
    pub weeks: Weeks,
    pub summary: Summary,
}

pub(super) fn s(r: &Rec, f: &str) -> Option<String> {
    r.fields.get(f)?.as_str().map(str::to_string)
}

pub(super) fn int(r: &Rec, f: &str) -> Option<i64> {
    r.fields.get(f)?.as_i64()
}

pub(super) fn hours(r: &Rec, f: &str) -> f64 {
    match r.fields.get(f) {
        Some(Json::String(x)) => x.parse().unwrap_or(0.0),
        Some(Json::Number(n)) => n.as_f64().unwrap_or(0.0),
        _ => 0.0,
    }
}

/// The plan's weeks from the answers, the workspace's numbering added.
pub fn weeks(plan: &Plan, a: &Answers, offset: i64) -> Result<Weeks, ApiError> {
    let base = parse_date(&plan.start).ok_or_else(|| anyhow::anyhow!("plan start"))?;
    let mut start = base;
    let (mut sample_exam, mut exam) = (None, None);
    for q in &plan.form {
        match q.action {
            Action::Start => start = a.date(&q.id).unwrap_or(base),
            Action::Deadline { .. } => {
                sample_exam = q
                    .default
                    .as_ref()
                    .and_then(Json::as_str)
                    .and_then(parse_date);
                exam = a.date(&q.id);
            }
            _ => {}
        }
    }
    let mut w = Weeks::new(base, &plan.segments, sample_exam, start, exam).map_err(|e| {
        ApiError::invalid(
            "too_short",
            format!(
                "{} more weeks are needed between the start and the exam",
                e.missing
            ),
        )
        .field("answers")
    })?;
    w.offset = offset;
    Ok(w)
}

pub fn apply(pack: &Pack, plan: &Plan, a: &Answers, offset: i64) -> Result<Applied, ApiError> {
    let weeks = weeks(plan, a, offset)?;
    let mut tables: Vec<(&Table, Vec<Rec>)> =
        pack.tables.iter().map(|t| (t, t.records.clone())).collect();
    let mut sum = Summary::default();
    include(plan, a, &mut tables);
    let skipped = skip(plan, a, &mut tables, &mut sum);
    let factor = plan.form.iter().find_map(|q| match q.action {
        Action::Hours { base } => a.number(&q.id).map(|n| n / base),
        _ => None,
    });
    for (t, recs) in tables.iter_mut() {
        if let (Some(f), Some(m)) = (factor, t.role(SLOT, "minutes")) {
            for r in recs.iter_mut() {
                if let Some(v) = int(r, m) {
                    r.fields.insert(m.into(), json!(scale(v, f)));
                }
            }
        }
    }
    let laid = lay_topics(plan, &weeks, &mut tables, &skipped, &mut sum);
    let mut last = weeks.exam_week.map_or(0, |n| n - 1);
    for (t, recs) in tables.iter_mut() {
        last = last.max(move_weeks(plan, &weeks, t, recs, &laid));
        move_dates(plan, &weeks, t, recs);
    }
    write_answers(plan, a, &mut tables);
    sum.start = weeks.start.to_string();
    sum.weeks = last.max(1);
    sum.end = (weeks.monday_of(sum.weeks) + chrono::Duration::days(6)).to_string();
    sum.exam = weeks
        .exam_week
        .and_then(|_| exam_date(plan, a))
        .map(|d| d.to_string());
    sum.first_part = weeks.new_len;
    sum.days = days(&weeks, plan, &tables);
    sum.records = tables.iter().map(|(_, r)| r.len()).sum();
    sum.tables = tables
        .iter()
        .map(|(t, r)| json!({ "key": t.key, "name": t.name, "records": r.len() }))
        .collect();
    let tables = tables
        .into_iter()
        .map(|(t, records)| Out {
            key: t.key.clone(),
            records,
        })
        .collect();
    Ok(Applied {
        tables,
        weeks,
        summary: sum,
    })
}

fn exam_date(plan: &Plan, a: &Answers) -> Option<NaiveDate> {
    plan.form.iter().find_map(|q| match q.action {
        Action::Deadline { .. } => a.date(&q.id),
        _ => None,
    })
}

/// Records whose value is not chosen are left out.
fn include(plan: &Plan, a: &Answers, tables: &mut [(&Table, Vec<Rec>)]) {
    for q in &plan.form {
        let Action::Include {
            tables: on,
            values,
            records,
        } = &q.action
        else {
            continue;
        };
        let chosen = a.chosen(&q.id);
        let allowed: Vec<&String> = if q.kind == Kind::Bool {
            if chosen.is_empty() {
                Vec::new()
            } else {
                values.iter().collect()
            }
        } else {
            values.iter().filter(|v| chosen.contains(v)).collect()
        };
        for (t, recs) in tables.iter_mut() {
            for tf in on.iter().filter(|tf| tf.table == t.key) {
                recs.retain(|r| match s(r, &tf.field) {
                    Some(v) if values.contains(&v) => allowed.contains(&&v),
                    _ => true,
                });
            }
            if chosen.is_empty() {
                recs.retain(|r| !records.contains(&r.id));
            }
        }
    }
}

fn put(
    tables: &mut [(&Table, Vec<Rec>)],
    table: &str,
    record: Option<&str>,
    field: &str,
    v: &Json,
) {
    for (t, recs) in tables.iter_mut().filter(|(t, _)| t.key == table) {
        let v = match (t.type_of(field), v) {
            (Some("core.decimal"), Json::Number(n)) => json!(n.to_string()),
            (Some("core.decimal"), Json::String(x)) => json!(x),
            _ => v.clone(),
        };
        for r in recs
            .iter_mut()
            .filter(|r| record.is_none_or(|id| r.id == id))
        {
            r.fields.insert(field.into(), v.clone());
        }
    }
}

/// The exam date and the values of «set» written where the plan says.
fn write_answers(plan: &Plan, a: &Answers, tables: &mut [(&Table, Vec<Rec>)]) {
    for q in &plan.form {
        match &q.action {
            Action::Deadline { sets } => {
                let Some(d) = a.date(&q.id) else { continue };
                for t in sets {
                    put(
                        tables,
                        &t.table,
                        t.record.as_deref(),
                        &t.field,
                        &json!(d.to_string()),
                    );
                }
            }
            Action::Set { target, map } => {
                let Some(v) = a.get(&q.id) else { continue };
                let key = v
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| v.to_string());
                let v = map.get(&key).unwrap_or(v);
                put(
                    tables,
                    &target.table,
                    target.record.as_deref(),
                    &target.field,
                    v,
                );
            }
            _ => {}
        }
    }
}

/// Minutes of a study day for each part of the plan: the slots of its weeks over the
/// days they take.
fn days(w: &Weeks, plan: &Plan, tables: &[(&Table, Vec<Rec>)]) -> Vec<Json> {
    let mut out = Vec::new();
    for seg in &plan.segments {
        let (from, to) = (w.week(seg.from), w.week(seg.to));
        let (mut minutes, mut days) = (0, HashSet::new());
        for (t, recs) in tables {
            let (Some(m), Some(f), Some(d)) = (
                t.role(SLOT, "minutes"),
                t.role(SLOT, "from_week"),
                t.role(SLOT, "days"),
            ) else {
                continue;
            };
            for r in recs
                .iter()
                .filter(|r| int(r, f).is_some_and(|x| (from..=to).contains(&x)))
            {
                let list = r
                    .fields
                    .get(d)
                    .and_then(Json::as_array)
                    .cloned()
                    .unwrap_or_default();
                minutes += int(r, m).unwrap_or(0) * list.len() as i64;
                days.extend(list.iter().filter_map(|x| x.as_str().map(str::to_string)));
            }
        }
        let per_day = if days.is_empty() {
            0
        } else {
            minutes / days.len() as i64
        };
        out.push(json!({ "from": from, "to": to, "minutes": per_day }));
    }
    out
}
