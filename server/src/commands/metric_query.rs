//! A metric as one query (docs/023): its value column, its groups (periods of a date in
//! the member's zone, or options), its range and conditions, then the answer's shape.

use chrono::{Days, NaiveDate};
use chrono_tz::Tz;
use rusqlite::types::Value as Sql;
use rusqlite::Connection;
use serde_json::json;

use super::step_checks::conditions;
use super::values::Target;
use super::widget_blocks::parse_day;
use crate::db::metrics::{self as sql, Key, MetricSql};
use crate::error::ApiError;
use crate::metrics::buckets::{self, day_start_ms};
use crate::metrics::def::{Agg, MetricDef, Period};
use crate::metrics::fields::{date_kind, numeric, DateKind};
use crate::metrics::result::{shape, Counted, Groups, Point, Series, Shape};

/// Days a streak looks back at most.
const STREAK_DAYS: usize = 2000;

#[allow(clippy::too_many_arguments)]
pub(super) fn run(
    conn: &Connection,
    t: &Target,
    fields: &crate::views::Fields,
    def: &MetricDef,
    tz: Tz,
    today: NaiveDate,
    range: Option<(NaiveDate, NaiveDate)>,
    owners: Option<&str>,
) -> Result<Counted, ApiError> {
    let column = |id: &str| -> String {
        fields
            .get(id)
            .map_or_else(|| id.to_string(), |f| f.column_names().remove(0))
    };
    let num = def
        .value
        .field
        .as_deref()
        .and_then(|f| fields.get(f))
        .and_then(numeric);
    let scale = if def.value.op == Agg::Count {
        0
    } else {
        num.map_or(0, |n| n.scale)
    };
    // Bounds of a date field from `from` to the day before `end`: dates as they are,
    // date-times from the start of a day in the member's zone.
    let bounds = |field: &str, from: NaiveDate, end: NaiveDate| {
        let col = column(field);
        match date_kind(fields, field) {
            Some(DateKind::Day) => (col, Sql::Text(from.to_string()), Sql::Text(end.to_string())),
            _ => (
                col,
                Sql::Integer(day_start_ms(from, tz)),
                Sql::Integer(day_start_ms(end, tz)),
            ),
        }
    };
    let mut groups = Groups::One;
    let mut sql_range = def.within.as_ref().map(|w| {
        let (from, to) = buckets::current(w.period, today);
        bounds(&w.field, from, to + Days::new(1))
    });
    let key = match (&def.by, range) {
        (Some(by), Some((from, to))) => {
            let period = by.period.unwrap_or(Period::Day);
            let days = buckets::list(from, to, period)
                .map_err(|m| ApiError::bad_request("invalid_range", m))?;
            sql_range = Some(bounds(&by.field, days[0], to + Days::new(1)));
            groups = Groups::Time(days);
            Key::Bucket {
                column: column(&by.field),
                period,
                tz: tz.name().to_string(),
            }
        }
        (Some(by), None) => {
            let field = fields.get(&by.field);
            groups = if field.is_some_and(|f| f.def.type_id == "core.ref") {
                Groups::Records
            } else {
                let options = field.and_then(|f| f.def.options.options.clone());
                Groups::Options(
                    options
                        .unwrap_or_default()
                        .into_iter()
                        .map(|o| o.id)
                        .collect(),
                )
            };
            Key::Column(column(&by.field))
        }
        (None, _) => Key::None,
    };
    let m = MetricSql {
        schema: &t.schema,
        collection_id: &t.coll.id,
        owners,
        filters: conditions(t, &def.filters)?,
        agg: def.value.op,
        value: def.value.field.as_deref().map(column),
        currency: num
            .filter(|n| n.money)
            .and(def.value.field.as_deref())
            .map(|f| format!("{}__currency", column(f))),
        sign: def
            .sign
            .as_ref()
            .map(|s| (column(&s.field), json!(s.minus).to_string())),
        key,
        range: sql_range,
        order: def
            .by
            .as_ref()
            .filter(|b| b.period.is_some())
            .map_or_else(|| "created_at".to_string(), |b| column(&b.field)),
    };
    let unit = match (def.value.op, num) {
        (Agg::Count, _) => "count",
        (Agg::Streak, _) => "days",
        (_, Some(n)) if n.money => "money",
        (_, Some(n)) if n.duration => "duration",
        _ => "number",
    };
    let series = if def.value.op == Agg::Streak {
        // The streak is of days, whatever period the metric shows.
        let daily = MetricSql {
            key: match m.key {
                Key::Bucket { column, tz, .. } => Key::Bucket {
                    column,
                    period: Period::Day,
                    tz,
                },
                other => other,
            },
            range: None,
            ..m
        };
        let days: Vec<NaiveDate> = sql::days(conn, &daily, STREAK_DAYS)?
            .iter()
            .filter_map(|d| parse_day(d))
            .collect();
        let n = buckets::streak(&days, today);
        vec![Series {
            currency: None,
            points: vec![Point {
                x: None,
                v: Some(n.to_string()),
            }],
        }]
    } else {
        let rows = sql::aggregate(conn, &m)?;
        shape(
            &rows,
            &Shape {
                agg: def.value.op,
                scale,
                groups,
            },
        )
    };
    Ok(Counted {
        metric: def.id.clone(),
        unit,
        scale,
        period: def.period(),
        from: range.map(|r| r.0.to_string()),
        to: range.map(|r| r.1.to_string()),
        series,
    })
}
