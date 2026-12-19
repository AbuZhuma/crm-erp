//! Counting a metric over a collection (docs/023): the right to read its records and
//! every field the metric reads, only the records the member sees, periods in the
//! member's time zone. An answer is kept until the collection changes.

use chrono::NaiveDate;
use chrono_tz::Tz;
use rusqlite::Connection;
use serde_json::{json, Value as Json};

use super::access::{self, Access, Need};
use super::values;
use super::widget_blocks::parse_day;
use super::{Caller, Env};
use crate::access::atoms::RECORDS_READ;
use crate::access::Scope;
use crate::db::metrics as sql;
use crate::error::ApiError;
use crate::metrics::buckets;
use crate::metrics::def::{MetricDef, Period};
use crate::metrics::fields::{problems, COMMON_DATES};

/// What a caller asks besides the metric: an own period and range of dates.
#[derive(Default, Clone)]
pub struct Ask {
    pub period: Option<Period>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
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
        let bad = |m: &str| ApiError::bad_request("invalid_parameter", m.to_string()).field(k);
        match k.as_str() {
            "period" => {
                ask.period =
                    Some(buckets::parse_period(v).ok_or_else(|| bad("day, week or month"))?)
            }
            "from" => ask.from = Some(parse_day(v).ok_or_else(|| bad("a date like 2026-12-31"))?),
            "to" => ask.to = Some(parse_day(v).ok_or_else(|| bad("a date like 2026-12-31"))?),
            _ => {
                return Err(
                    ApiError::bad_request("unknown_parameter", "unknown query parameter").field(k),
                )
            }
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
    if !env.reg.fits(&t.coll.schema_id, &def.requires) {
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
    let fields = env
        .reg
        .fields_of(&t.coll.schema_id)
        .ok_or_else(|| anyhow::anyhow!("unknown schema {}", t.coll.schema_id))?;
    if let Some(e) = problems(&def, &fields).into_iter().next() {
        return Err(ApiError::invalid("invalid_metric", e));
    }
    let today = today(tz);
    let range = match def.period() {
        Some(p) => {
            let (from, to) = buckets::default_range(p, today);
            Some((ask.from.unwrap_or(from), ask.to.unwrap_or(to)))
        }
        None => None,
    };
    let owners = a.owners_filter();
    let key = json!([
        a.ws.id,
        coll_id,
        def,
        owners,
        range.map(|r| (r.0.to_string(), r.1.to_string())),
        tz.name(),
        today.to_string()
    ])
    .to_string();
    let version = sql::version(conn, coll_id)?;
    if let Some(hit) = env.metrics.get(&key, version) {
        return Ok(hit);
    }
    let counted = serde_json::to_value(super::metric_query::run(
        conn,
        &t,
        &fields,
        &def,
        tz,
        today,
        range,
        owners.as_deref(),
    )?)?;
    env.metrics.put(key, version, counted.clone());
    Ok(counted)
}

/// A metric counted for a widget, or why the member may not see it.
pub fn or_reason(r: Result<Json, ApiError>) -> Result<Json, ApiError> {
    match r {
        Ok(c) => Ok(json!({ "result": c })),
        Err(e) if e.status.is_client_error() => Ok(json!({ "error": e.code })),
        Err(e) => Err(e),
    }
}
