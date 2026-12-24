//! A metric as one query (docs/023, 027): its value column, its groups (periods or parts
//! of a date in the member's zone, or options), the second breakdown, its range and
//! conditions, then the answer's shape. A day's average and the best day are counted
//! from sums of single days.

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
use crate::metrics::def::{Agg, MetricDef, Period, Transform};
use crate::metrics::fields::{date_kind, numeric, DateKind};
use crate::metrics::result::{shape_raw, written, Counted, Groups, Point, Series, Shape, Splits};
use crate::metrics::transform;
use crate::views::Fields;

/// Days a streak looks back at most.
const STREAK_DAYS: usize = 2000;

/// What one count is asked: the range of days and what to show besides the values.
pub(super) struct Question {
    pub tz: Tz,
    pub today: NaiveDate,
    pub range: Option<(NaiveDate, NaiveDate)>,
    pub owners: Option<String>,
    pub transform: Option<Transform>,
}

fn is_ref(fields: &Fields, id: &str) -> bool {
    fields.get(id).is_some_and(|f| f.def.type_id == "core.ref")
}

fn options(fields: &Fields, id: &str) -> Vec<String> {
    fields
        .get(id)
        .and_then(|f| f.def.options.options.clone())
        .unwrap_or_default()
        .into_iter()
        .map(|o| o.id)
        .collect()
}

pub(super) fn run(
    conn: &Connection,
    t: &Target,
    fields: &Fields,
    def: &MetricDef,
    q: &Question,
) -> Result<Counted, ApiError> {
    let tz = q.tz;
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
    let mut sql_range = match (def.range_field(), q.range) {
        (Some(field), Some((from, to))) => Some(bounds(field, from, to + Days::new(1))),
        _ => def.within.as_ref().map(|w| {
            let (from, to) = buckets::current(w.period, q.today);
            bounds(&w.field, from, to + Days::new(1))
        }),
    };
    let zone = tz.name().to_string();
    let mut groups = Groups::One;
    let key = match &def.by {
        Some(by) if by.period.is_some() => {
            let period = by.period.unwrap_or(Period::Day);
            let (from, to) = q
                .range
                .unwrap_or_else(|| buckets::default_range(period, q.today));
            let days = buckets::list(from, to, period)
                .map_err(|m| ApiError::bad_request("invalid_range", m))?;
            // The first period is whole, though the range starts inside it.
            sql_range = Some(bounds(&by.field, days[0], to + Days::new(1)));
            groups = Groups::Time(days);
            Key::Bucket {
                column: column(&by.field),
                period,
                tz: zone.clone(),
            }
        }
        Some(by) => match by.part {
            Some(part) => {
                groups = Groups::Options(part.keys());
                Key::Part {
                    column: column(&by.field),
                    part,
                    tz: zone.clone(),
                }
            }
            None => {
                groups = if is_ref(fields, &by.field) {
                    Groups::Records
                } else {
                    Groups::Options(options(fields, &by.field))
                };
                Key::Column(column(&by.field))
            }
        },
        None => Key::None,
    };
    let splits = match &def.split {
        Some(s) if is_ref(fields, &s.field) => Splits::Records,
        Some(s) => Splits::Options(options(fields, &s.field)),
        None => Splits::None,
    };
    let op = def.value.op;
    let mut m = MetricSql {
        schema: &t.schema,
        collection_id: &t.coll.id,
        owners: q.owners.as_deref(),
        filters: conditions(t, &def.filters)?,
        agg: op,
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
        split: def.split.as_ref().map(|s| column(&s.field)),
        range: sql_range,
        order: def
            .by
            .as_ref()
            .filter(|b| b.period.is_some())
            .map_or_else(|| "created_at".to_string(), |b| column(&b.field)),
    };
    let unit = match (op, num) {
        (Agg::Count, _) => "count",
        (Agg::Streak, _) => "days",
        (_, Some(n)) if n.money => "money",
        (_, Some(n)) if n.duration => "duration",
        _ => "number",
    };
    let series = if op == Agg::Streak {
        streak(conn, m, q.today)?
    } else {
        let rows = if op.by_days() {
            // Sums of single days of the range's date, then folded into the groups.
            let date = def.range_field().unwrap_or("created_at");
            let range = q.range.unwrap_or((q.today, q.today));
            m.key = Key::Bucket {
                column: column(date),
                period: Period::Day,
                tz: zone,
            };
            let days = sql::aggregate(conn, &m)?;
            transform::by_days(days, op, def.period(), range, q.today)
        } else {
            sql::aggregate(conn, &m)?
        };
        let in_time = matches!(groups, Groups::Time(_));
        let (xs, mut raws) = shape_raw(
            &rows,
            &Shape {
                agg: op,
                groups,
                splits,
            },
        );
        if let (Some(tr), true) = (q.transform, in_time) {
            transform::apply(&mut raws, tr);
        }
        written(&xs, raws, scale)
    };
    Ok(Counted {
        metric: def.id.clone(),
        unit,
        scale,
        period: def.period(),
        from: q.range.map(|r| r.0.to_string()),
        to: q.range.map(|r| r.1.to_string()),
        transform: q.transform.filter(|_| def.period().is_some()),
        series,
        previous: None,
    })
}

/// The streak is of days, whatever period the metric shows.
fn streak(conn: &Connection, m: MetricSql, today: NaiveDate) -> Result<Vec<Series>, ApiError> {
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
    Ok(vec![Series {
        group: None,
        currency: None,
        points: vec![Point {
            x: None,
            v: Some(n.to_string()),
        }],
    }])
}
