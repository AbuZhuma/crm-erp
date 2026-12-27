//! Goals of metrics (docs/027): records of tables that implement `core.goal`, read
//! through the list API, so rights hold as everywhere. A widget draws a goal as a line on
//! a chart and as a share in a number, scaled to the period shown.

use std::collections::HashMap;

use rusqlite::Connection;
use serde_json::Value as Json;

use super::list;
use super::read::readable_collections;
use super::{Caller, Env};
use crate::error::ApiError;
use crate::fields::{format_decimal, parse_decimal};
use crate::metrics::buckets::parse_period;
use crate::metrics::def::{Agg, Period};
use crate::metrics::transform::{scaled_goal, Shown};

pub const GOAL: &str = "core.goal";

/// The metric an option of a goal's `metric` names: a metric of the goal schema's own
/// package by its name, `time_total` in `study.goal` is `study.time_total`.
pub fn metric_of_option(schema: &str, option: &str) -> String {
    let package = schema.split('.').next().unwrap_or_default();
    format!("{package}.{option}")
}
/// Goals read from one table at most.
const MAX_GOALS: &str = "200";
/// Digits after the point a goal may have.
const GOAL_SCALE: u32 = 4;
/// Digits a scaled goal has beyond its metric's: 6 a month is 1.38 a week, not 1.
const EXTRA: u32 = 2;
const SECONDS_IN_HOUR: i128 = 3600;

/// A goal as its record keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct Goal {
    pub value: String,
    pub period: Option<Period>,
}

/// The goals of these metrics: of each the one changed last.
pub fn of_metrics(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    metrics: &[&str],
) -> Result<HashMap<String, Goal>, ApiError> {
    let mut out: HashMap<String, (String, Goal)> = HashMap::new();
    if metrics.is_empty() {
        return Ok(HashMap::new());
    }
    for reach in readable_collections(conn, env, caller, ws)? {
        let c = &reach.coll;
        if c.archived_at.is_some() || !env.reg.fits_collection(c, GOAL) {
            continue;
        }
        let params = [("limit".to_string(), MAX_GOALS.to_string())];
        let items = match list::records(conn, env, caller, ws, &c.id, &params) {
            Ok(page) => page.items,
            Err(e) if e.status.is_client_error() => continue,
            Err(e) => return Err(e),
        };
        for r in items {
            let f = &r["fields"];
            let (Some(option), Some(value)) = (f["metric"].as_str(), f["value"].as_str()) else {
                continue;
            };
            let metric = metric_of_option(&c.schema_id, option);
            if !metrics.contains(&metric.as_str()) {
                continue;
            }
            let changed = r["updated_at"].as_str().unwrap_or_default().to_string();
            let goal = Goal {
                value: value.to_string(),
                period: f["period"].as_str().and_then(parse_period),
            };
            match out.get(&metric) {
                Some((at, _)) if *at >= changed => {}
                _ => {
                    out.insert(metric, (changed, goal));
                }
            }
        }
    }
    Ok(out.into_iter().map(|(k, (_, g))| (k, g)).collect())
}

/// A goal in the units of a counted metric, scaled to what it shows; none when it cannot
/// be read or a sum has no range to scale to.
pub fn for_counted(goal: &Goal, counted: &Json, agg: Agg) -> Option<String> {
    let scale = u32::try_from(counted["scale"].as_u64()?).ok()? + EXTRA;
    let units = parse_decimal(&goal.value, GOAL_SCALE).ok()?;
    let mut v = i128::from(units);
    if counted["unit"] == "duration" {
        v *= SECONDS_IN_HOUR;
    }
    let v = i64::try_from(v * 10i128.pow(scale) / 10i128.pow(GOAL_SCALE)).ok()?;
    let day = |k: &str| {
        counted[k]
            .as_str()
            .and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
    };
    let shown = match (
        counted["period"].as_str().and_then(parse_period),
        day("from"),
        day("to"),
    ) {
        (Some(p), ..) => Shown::Periods(p),
        (None, Some(from), Some(to)) => Shown::Range(from, to),
        // A sum over all the time has no period to hold a goal of one.
        _ if goal.period.is_some() && (agg.adds_up() || agg == Agg::PerDay) => return None,
        _ => return Some(trimmed(format_decimal(v, scale))),
    };
    Some(trimmed(format_decimal(
        scaled_goal(v, goal.period, agg, shown),
        scale,
    )))
}

/// "1.3800" → "1.38", "36000.00" → "36000".
fn trimmed(s: String) -> String {
    if !s.contains('.') {
        return s;
    }
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_goal_of_hours_is_in_seconds_and_scaled() {
        let goal = Goal {
            value: "10".into(),
            period: Some(Period::Week),
        };
        let weekly = json!({ "unit": "duration", "scale": 0, "period": "week" });
        assert_eq!(
            for_counted(&goal, &weekly, Agg::Sum).as_deref(),
            Some("36000")
        );
        let month =
            json!({ "unit": "duration", "scale": 0, "from": "2026-12-01", "to": "2026-12-31" });
        // 31 days of a weekly goal of 10 hours: 44 h 17 min.
        assert_eq!(
            for_counted(&goal, &month, Agg::Sum).as_deref(),
            Some("159428.57")
        );
        // Six mocks a month over one whole week: 1.38, not a rounded 1.
        let six = Goal {
            value: "6".into(),
            period: Some(Period::Month),
        };
        let week = json!({ "unit": "count", "scale": 0, "from": "2026-12-21", "to": "2026-12-27" });
        assert_eq!(
            for_counted(&six, &week, Agg::Count).as_deref(),
            Some("1.38")
        );
        let score = Goal {
            value: "235".into(),
            period: None,
        };
        let mocks = json!({ "unit": "number", "scale": 0, "period": "week" });
        assert_eq!(
            for_counted(&score, &mocks, Agg::Last).as_deref(),
            Some("235")
        );
        let all_time = json!({ "unit": "duration", "scale": 0 });
        assert_eq!(for_counted(&goal, &all_time, Agg::Sum), None);
    }
}
