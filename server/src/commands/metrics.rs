//! Counting a metric over a collection (docs/023): the right to read its records and
//! every field the metric reads, only the records the member sees, periods in the
//! member's time zone. An answer is kept until the collection changes.

use chrono::{Days, NaiveDate};
use chrono_tz::Tz;
use rusqlite::Connection;
use serde_json::{json, Value as Json};

use super::access::{self, Access, Need};
use super::metric_query::Question;
use super::values;
use super::widget_blocks::parse_day;
use super::{Caller, Env};
use crate::access::atoms::RECORDS_READ;
use crate::access::Scope;
use crate::db::metrics as sql;
use crate::error::ApiError;
use crate::metrics::buckets;
use crate::metrics::def::{MetricDef, Period, Transform};
use crate::metrics::fields::{date_kind, problems, DateKind, COMMON_DATES};
use crate::metrics::result::Previous;

/// Days a day's average and the best day look at when no range is asked.
const DEFAULT_DAYS: u64 = 30;

/// What a caller asks besides the metric: an own period and range of dates, all the time
/// there are records for, the range before to compare with, a running total or average.
#[derive(Default, Clone)]
pub struct Ask {
    pub period: Option<Period>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub all: bool,
    pub compare: bool,
    pub transform: Option<Transform>,
}

/// Parameters of a metric's question: `period`, `from`, `to`, `range=all`, `compare=1`,
/// `transform`. Others are left to the caller.
pub fn ask_param(ask: &mut Ask, k: &str, v: &str) -> Result<bool, ApiError> {
    let bad = |m: &str| ApiError::bad_request("invalid_parameter", m.to_string()).field(k);
    let day = |v: &str| parse_day(v).ok_or_else(|| bad("a date like 2026-12-31"));
    match k {
        "period" => {
            ask.period = Some(
                buckets::parse_period(v).ok_or_else(|| bad("day, week, month, quarter or year"))?,
            )
        }
        "from" => ask.from = Some(day(v)?),
        "to" => ask.to = Some(day(v)?),
        "range" if v == "all" => ask.all = true,
        "range" => return Err(bad("all")),
        "compare" => ask.compare = v == "1" || v == "true",
        "transform" => {
            ask.transform = Some(match v {
                "cumulative" => Transform::Cumulative,
                "avg7" => Transform::Avg7,
                _ => return Err(bad("cumulative or avg7")),
            })
        }
        _ => return Ok(false),
    }
    Ok(true)
}

pub fn tz_of(caller: &Caller) -> Tz {
    caller.user.timezone.parse().unwrap_or(chrono_tz::UTC)
}

fn today(tz: Tz) -> NaiveDate {
    chrono::Utc::now().with_timezone(&tz).date_naive()
}

/// `GET /collections/{id}/metrics/{metric}?from&to&period`.
pub fn of_collection(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    coll_id: &str,
    metric: &str,
    params: &[(String, String)],
) -> Result<Json, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    let def = env
        .reg
        .metrics
        .get(metric)
        .ok_or_else(|| ApiError::not_found("metric"))?;
    let mut ask = Ask::default();
    for (k, v) in params {
        if !ask_param(&mut ask, k, v)? {
            return Err(
                ApiError::bad_request("unknown_parameter", "unknown query parameter").field(k),
            );
        }
    }
    count(conn, env, &a, tz_of(caller), coll_id, def, &ask)
}

fn no_field(id: &str) -> ApiError {
    ApiError::forbidden(
        "no_permission",
        format!("no right to read the field `{id}`"),
    )
    .field(id)
}

/// The fields the metric reads, each of which the member must be able to read.
fn read_fields(def: &MetricDef) -> Vec<&str> {
    let mut out: Vec<&str> = def.filters.iter().map(|f| f.field.as_str()).collect();
    out.extend(def.value.field.as_deref());
    out.extend(def.by.as_ref().map(|b| b.field.as_str()));
    out.extend(def.sign.as_ref().map(|s| s.field.as_str()));
    out.extend(def.split.as_ref().map(|s| s.field.as_str()));
    out.extend(def.date.as_deref());
    out.retain(|f| !COMMON_DATES.contains(f));
    out
}

/// Count `def` over a collection for the member of `a`.
pub fn count(
    conn: &Connection,
    env: &Env,
    a: &Access,
    tz: Tz,
    coll_id: &str,
    def: &MetricDef,
    ask: &Ask,
) -> Result<Json, ApiError> {
    a.find_collection(coll_id)?;
    a.require(RECORDS_READ, &Scope::Collection(coll_id.to_string()))?;
    let t = values::load(conn, &env.reg, &a.ws.id, coll_id)?;
    if !env.reg.fits_collection(&t.coll, &def.requires) {
        return Err(ApiError::invalid(
            "metric_does_not_fit",
            format!(
                "`{}` needs `{}`; the table is `{}`",
                def.id, def.requires, t.coll.schema_id
            ),
        ));
    }
    let hidden = a.hidden(coll_id, &t.schema, &t.coll.fields);
    if let Some(f) = read_fields(def).into_iter().find(|f| hidden.hides(f)) {
        return Err(no_field(f));
    }
    let mut def = def.clone();
    if let (Some(by), Some(p)) = (def.by.as_mut(), ask.period) {
        if by.period.is_some() {
            by.period = Some(p);
        }
    }
    // The table's schema fields, a package's or an own table's (docs/056).
    let fields = crate::views::Fields {
        list: t
            .schema
            .fields
            .iter()
            .filter_map(|f| crate::fields::Field::new(f.def.clone()).ok())
            .collect(),
        exact: true,
    };
    if let Some(e) = problems(&def, &fields).into_iter().next() {
        return Err(ApiError::invalid("invalid_metric", e));
    }
    let today = today(tz);
    let range = range_of(conn, &t, &fields, &def, ask, tz, today)?;
    // A long range by short periods is shown by longer ones: all the time by days would
    // be more points than an answer holds.
    if let (Some(by), Some((from, to))) = (def.by.as_mut(), range) {
        if let Some(mut p) = by.period {
            while buckets::list(from, to, p).is_err() {
                match buckets::coarser(p) {
                    Some(next) => p = next,
                    None => break,
                }
            }
            by.period = Some(p);
        }
    }
    let owners = a.owners_filter();
    let key = json!([
        a.ws.id,
        coll_id,
        def,
        owners,
        range.map(|r| (r.0.to_string(), r.1.to_string())),
        ask.compare,
        ask.transform,
        tz.name(),
        today.to_string()
    ])
    .to_string();
    let version = sql::version(conn, coll_id)?;
    if let Some(hit) = env.metrics.get(&key, version) {
        return Ok(hit);
    }
    let mut q = Question {
        tz,
        today,
        range,
        owners,
        transform: ask.transform,
    };
    let mut counted = super::metric_query::run(conn, &t, &fields, &def, &q)?;
    // Compared: one value or groups over a range, with the same over the range before.
    if let (true, None, Some((from, to))) = (ask.compare, def.period(), range) {
        let before = buckets::previous(from, to);
        q.range = Some(before);
        let prev = super::metric_query::run(conn, &t, &fields, &def, &q)?;
        counted.previous = Some(Previous {
            from: before.0.to_string(),
            to: before.1.to_string(),
            series: prev.series,
        });
    }
    let counted = serde_json::to_value(counted)?;
    env.metrics.put(key, version, counted.clone());
    Ok(counted)
}

/// The days a metric counts over: a series in time always has a range (the asked one or
/// its default); another metric with a date only when one is asked; a day's average or
/// the best day the last 30 days by default. All the time starts at the first record.
fn range_of(
    conn: &Connection,
    t: &values::Target,
    fields: &crate::views::Fields,
    def: &MetricDef,
    ask: &Ask,
    tz: Tz,
    today: NaiveDate,
) -> Result<Option<(NaiveDate, NaiveDate)>, ApiError> {
    let Some(date) = def.range_field() else {
        return Ok(None);
    };
    let first = if ask.all {
        let column = fields
            .get(date)
            .map_or_else(|| date.to_string(), |f| f.column_names().remove(0));
        let found = sql::earliest(conn, &t.schema.table, &t.coll.id, &column)?;
        let day = match (date_kind(fields, date), found) {
            (Some(DateKind::Day), Some(sql::Earliest::Text(d))) => parse_day(&d),
            (_, Some(sql::Earliest::Ms(ms))) => buckets::local_day(ms, tz),
            _ => None,
        };
        Some(day.unwrap_or(today))
    } else {
        ask.from
    };
    let to = ask.to.unwrap_or(today);
    Ok(match (def.period(), first) {
        (Some(p), first) => {
            let (from, to_default) = buckets::default_range(p, today);
            Some((first.unwrap_or(from), ask.to.unwrap_or(to_default)))
        }
        (None, Some(from)) => Some((from, to)),
        (None, None) if ask.to.is_some() => Some((to - Days::new(DEFAULT_DAYS - 1), to)),
        (None, None) if def.value.op.by_days() => {
            Some((today - Days::new(DEFAULT_DAYS - 1), today))
        }
        (None, None) => None,
    })
}

/// A metric counted for a widget, or why the member may not see it.
pub fn or_reason(r: Result<Json, ApiError>) -> Result<Json, ApiError> {
    match r {
        Ok(c) => Ok(json!({ "result": c })),
        Err(e) if e.status.is_client_error() => Ok(json!({ "error": e.code })),
        Err(e) => Err(e),
    }
}

/// A question of the report builder (docs/027, 036): what to count in a table, chosen on
/// screen, with the period and range of a metric.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QueryInput {
    pub op: crate::metrics::def::Agg,
    #[serde(default)]
    pub field: Option<String>,
    pub date: String,
    #[serde(default)]
    pub by: Option<String>,
    #[serde(default)]
    pub part: Option<crate::metrics::def::Part>,
    #[serde(default)]
    pub split: Option<String>,
    #[serde(rename = "where", default)]
    pub filters: Vec<crate::views::Filter>,
    #[serde(default)]
    pub period: Option<Period>,
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub to: Option<String>,
    #[serde(default)]
    pub all: bool,
    #[serde(default)]
    pub compare: bool,
    #[serde(default)]
    pub transform: Option<Transform>,
}

/// `POST /collections/{id}/query`: the field series counted as a metric is.
pub fn query(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    coll_id: &str,
    input: QueryInput,
) -> Result<Json, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    query_as(conn, env, caller, &a, coll_id, input).map(|(_, counted)| counted)
}

/// The metric a question makes, and its answer.
pub fn query_as(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    a: &Access,
    coll_id: &str,
    input: QueryInput,
) -> Result<(MetricDef, Json), ApiError> {
    let day = |v: &Option<String>, k: &str| {
        v.as_deref()
            .map(|s| {
                parse_day(s).ok_or_else(|| {
                    ApiError::invalid("invalid_parameter", "a date like 2026-12-31").field(k)
                })
            })
            .transpose()
    };
    let series = crate::metrics::def::FieldSeries {
        field: input.field,
        date: input.date,
        op: input.op,
        by: input.by,
        part: input.part,
        split: input.split,
        filters: input.filters,
    };
    let def = MetricDef::field_series(&series, input.period.unwrap_or(Period::Day));
    let ask = Ask {
        period: input.period,
        from: day(&input.from, "from")?,
        to: day(&input.to, "to")?,
        all: input.all,
        compare: input.compare,
        transform: input.transform,
    };
    let counted = count(conn, env, a, tz_of(caller), coll_id, &def, &ask)?;
    Ok((def, counted))
}
