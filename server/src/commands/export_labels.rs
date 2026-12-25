//! Names an export writes (docs/027): the points of a metric and its series named as the
//! screen names them — options by their titles, records a reference points to by their
//! title field, parts of a date by weekday or hour — and dates in the member's language.

use std::collections::HashMap;

use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::Value as Json;

use super::access::Access;
use super::export_table::Cell;
use super::{values, Env};
use crate::db::records;
use crate::error::ApiError;
use crate::fields::Field;
use crate::i18n::Strings;
use crate::metrics::def::{MetricDef, Part, Period};

/// What the points of a metric are.
pub enum Axis {
    /// One value.
    None,
    Period(Period),
    Part(Part),
    /// Options of a choice field (titles by ID) or records of a reference.
    Field {
        title: String,
        options: HashMap<String, String>,
        refs: bool,
    },
}

/// The fields of the table a metric counts, read once per table.
pub struct Fields {
    t: values::Target,
}

impl Fields {
    pub fn load(conn: &Connection, env: &Env, ws: &str, coll: &str) -> Result<Self, ApiError> {
        Ok(Fields {
            t: values::load(conn, &env.reg, ws, coll)?,
        })
    }

    fn get(&self, id: &str) -> Option<&Field> {
        let mut all = self.t.schema.fields.iter().chain(self.t.user_fields.iter());
        all.find(|f| f.id() == id)
    }

    pub fn is_ref(&self, id: &str) -> bool {
        self.get(id).is_some_and(|f| f.def.type_id == "core.ref")
    }

    /// Options of a choice field by ID, in the member's language.
    pub fn options(&self, id: &str, lang: &str) -> HashMap<String, String> {
        let list = self
            .get(id)
            .and_then(|f| f.def.options.options.as_deref())
            .unwrap_or_default();
        list.iter()
            .map(|o| (o.id.clone(), o.title.get(lang).to_string()))
            .collect()
    }

    pub fn title(&self, id: &str, lang: &str) -> String {
        self.get(id)
            .map_or_else(|| id.to_string(), |f| f.def.title.get(lang).to_string())
    }

    pub fn axis(&self, def: &MetricDef, lang: &str) -> Axis {
        let Some(by) = &def.by else {
            return Axis::None;
        };
        if let Some(p) = by.period {
            return Axis::Period(p);
        }
        if let Some(part) = by.part {
            return Axis::Part(part);
        }
        Axis::Field {
            title: self.title(&by.field, lang),
            options: self.options(&by.field, lang),
            refs: self.is_ref(&by.field),
        }
    }
}

/// The last day of the period starting on `start`.
pub fn period_end(start: NaiveDate, p: Period) -> NaiveDate {
    crate::metrics::buckets::next(start, p)
        .pred_opt()
        .unwrap_or(start)
}

/// A weekday (1 is Monday) or an hour (0 to 23) as the screen names them.
pub fn part_name(x: &str, part: Part, s: &Strings) -> String {
    let n: usize = x.parse().unwrap_or(0);
    match part {
        Part::Weekday => s
            .weekdays
            .get(n.wrapping_sub(1))
            .map_or_else(|| x.to_string(), |d| (*d).to_string()),
        Part::Hour => format!("{:02}:00–{:02}:00", n % 24, (n + 1) % 24),
    }
}

/// A day as people of the language write it: 24.12.2026 or 2026-12-24.
pub fn day_text(d: NaiveDate, s: &Strings) -> String {
    if s.day_first {
        d.format("%d.%m.%Y").to_string()
    } else {
        d.format("%Y-%m-%d").to_string()
    }
}

pub fn range_text(from: &str, to: &str, s: &Strings) -> String {
    let day = |v: &str| {
        NaiveDate::parse_from_str(v, "%Y-%m-%d").map_or_else(|_| v.to_string(), |d| day_text(d, s))
    };
    format!("{} – {}", day(from), day(to))
}

/// Titles of records by ID: the first required text field, else the first text field,
/// as the screen shows a reference; a record the member may not see is named so. One
/// query per table the records are in.
pub fn record_titles(
    conn: &Connection,
    env: &Env,
    a: &Access,
    ids: &[String],
    s: &Strings,
) -> Result<HashMap<String, String>, ApiError> {
    let mut out = HashMap::new();
    if ids.is_empty() {
        return Ok(out);
    }
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let mut by_coll: HashMap<String, Vec<&str>> = HashMap::new();
    let located = records::locate_many(conn, &a.ws.id, &refs)?;
    for (id, coll) in &located {
        by_coll.entry(coll.clone()).or_default().push(id.as_str());
    }
    for (coll, list) in by_coll {
        if a.find_collection(&coll).is_err() {
            continue;
        }
        let t = values::load(conn, &env.reg, &a.ws.id, &coll)?;
        let hidden = a.hidden(&coll, &t.schema, &t.coll.fields);
        // (field, whether it is a user field of the table)
        let texts: Vec<(&str, bool, bool)> = t
            .schema
            .fields
            .iter()
            .map(|f| (f, false))
            .chain(t.user_fields.iter().map(|f| (f, true)))
            .filter(|(f, _)| f.def.type_id == "core.text" && !hidden.hides(f.id()))
            .map(|(f, extra)| (f.id(), f.def.required, extra))
            .collect();
        let field = texts
            .iter()
            .find(|(_, required, _)| *required)
            .or(texts.first())
            .copied();
        for rec in records::by_ids(conn, &t.schema, &list)? {
            if rec.deleted_at.is_some() || !a.sees_record(&coll, &rec.owner) {
                continue;
            }
            let value = field.and_then(|(id, _, extra)| {
                let map = if extra { &rec.extra } else { &rec.fields };
                map.get(id).and_then(Json::as_str).map(str::to_string)
            });
            let short: String = rec.id.chars().take(8).collect();
            out.insert(rec.id.clone(), value.unwrap_or(short));
        }
    }
    for id in ids {
        out.entry(id.clone())
            .or_insert_with(|| s.export_hidden.to_string());
    }
    Ok(out)
}

/// The titles of the columns that name a row.
pub fn label_head(axis: &Axis, s: &Strings) -> Vec<String> {
    match axis {
        Axis::Period(_) => vec![s.export_from.into(), s.export_to.into()],
        Axis::Part(crate::metrics::def::Part::Weekday) => vec![s.export_weekday.into()],
        Axis::Part(_) => vec![s.export_hour.into()],
        Axis::Field { title, .. } => vec![title.clone()],
        Axis::None => vec![s.export_item.into()],
    }
}

/// The cells that name a row: a period by its first and last day.
pub fn label_cells(
    axis: &Axis,
    x: Option<&str>,
    s: &Strings,
    records: &HashMap<String, String>,
) -> Vec<Cell> {
    let Some(x) = x else {
        return vec![Cell::Text("—".into())];
    };
    match axis {
        Axis::Period(p) => {
            let start = NaiveDate::parse_from_str(x, "%Y-%m-%d").ok();
            match start {
                Some(d) => vec![Cell::Day(d), Cell::Day(period_end(d, *p))],
                None => vec![Cell::Text(x.into()), Cell::Empty],
            }
        }
        Axis::Part(part) => vec![Cell::Text(part_name(x, *part, s))],
        Axis::Field { options, refs, .. } => {
            let names = if *refs { records } else { options };
            vec![Cell::Text(names.get(x).cloned().unwrap_or(x.into()))]
        }
        Axis::None => vec![Cell::Text(x.into())],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn period_days(start: &str, p: Period) -> (NaiveDate, NaiveDate) {
        let d = NaiveDate::parse_from_str(start, "%Y-%m-%d").unwrap();
        (d, period_end(d, p))
    }

    #[test]
    fn periods_end_on_their_last_day() {
        let day = |s| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        assert_eq!(period_days("2026-12-21", Period::Week).1, day("2026-12-27"));
        assert_eq!(
            period_days("2024-02-01", Period::Month).1,
            day("2024-02-29")
        );
        assert_eq!(
            period_days("2026-10-01", Period::Quarter).1,
            day("2026-12-31")
        );
    }
}
