//! What is counted from a metric's groups besides them: a running total, the average of
//! the last seven points, a day's average and the best day out of the sums of single
//! days, and a goal scaled to the period shown (docs/027). All in whole numbers of the
//! smallest unit.

use chrono::NaiveDate;

use super::buckets::{self, sixteenths};
use super::def::{Agg, Period, Transform};
use super::result::{average, Raw};
use crate::db::metrics::Row;

/// Points the moving average takes: the point and the six before.
const WINDOW: usize = 7;

pub fn apply(raws: &mut [Raw], t: Transform) {
    for r in raws {
        r.values = match t {
            Transform::Cumulative => cumulative(&r.values),
            Transform::Avg7 => moving_average(&r.values),
        };
    }
}

/// A running total; nothing before the first value stays nothing.
fn cumulative(values: &[Option<i64>]) -> Vec<Option<i64>> {
    let mut total: Option<i64> = None;
    values
        .iter()
        .map(|v| {
            if let Some(v) = v {
                total = Some(total.unwrap_or(0).saturating_add(*v));
            }
            total
        })
        .collect()
}

/// The average of the values among each point and the six before it.
fn moving_average(values: &[Option<i64>]) -> Vec<Option<i64>> {
    (0..values.len())
        .map(|i| {
            let window = &values[i.saturating_sub(WINDOW - 1)..=i];
            let present: Vec<i64> = window.iter().flatten().copied().collect();
            if present.is_empty() {
                return None;
            }
            let sum = present.iter().fold(0i64, |a, b| a.saturating_add(*b));
            Some(average(sum, i64::try_from(present.len()).unwrap_or(1)))
        })
        .collect()
}

/// Days of a group that count for a day's average: those of the range, up to today.
fn days_in(
    first: NaiveDate,
    outer: Option<Period>,
    from: NaiveDate,
    to: NaiveDate,
    today: NaiveDate,
) -> i64 {
    let last = match outer {
        Some(p) => buckets::current(p, first).1,
        None => to,
    };
    let a = first.max(from);
    let b = last.min(to).min(today);
    (b - a).num_days().max(0) + 1
}

/// Sums of single days (`rows` keyed by the day) folded into the groups shown: periods of
/// `outer`, or one value; `per_day` divides by the days, `best` takes the largest day.
pub fn by_days(
    rows: Vec<Row>,
    agg: Agg,
    outer: Option<Period>,
    (from, to): (NaiveDate, NaiveDate),
    today: NaiveDate,
) -> Vec<Row> {
    let mut out: Vec<Row> = Vec::new();
    for r in rows {
        let Some(day) = r
            .key
            .as_deref()
            .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
        else {
            continue;
        };
        let key = outer.map(|p| buckets::start(day, p).to_string());
        let v = r.value.unwrap_or(0);
        let found = out
            .iter_mut()
            .find(|o| o.key == key && o.group == r.group && o.currency == r.currency);
        match found {
            Some(o) if agg == Agg::Best => o.value = o.value.max(Some(v)),
            Some(o) => o.value = Some(o.value.unwrap_or(0).saturating_add(v)),
            None => out.push(Row {
                key,
                group: r.group,
                currency: r.currency,
                value: Some(v),
                n: 1,
            }),
        }
    }
    if agg == Agg::PerDay {
        for o in &mut out {
            let first = o
                .key
                .as_deref()
                .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
                .unwrap_or(from);
            let days = days_in(first, outer, from, to, today);
            o.value = o.value.map(|v| average(v, days));
        }
    }
    out
}

/// What is shown: a series by periods, or one value over a range of days.
#[derive(Clone, Copy, Debug)]
pub enum Shown {
    Periods(Period),
    Range(NaiveDate, NaiveDate),
}

/// A goal (`value` for `per`, in the smallest unit) for what is shown. A sum or a count
/// grows with the days, a day's average is the goal's share of one day, anything else (a
/// score) is the goal as it is.
pub fn scaled_goal(value: i64, per: Option<Period>, agg: Agg, shown: Shown) -> i64 {
    let Some(per) = per else { return value };
    let goal_len = sixteenths(per);
    let shown_len = match (agg, shown) {
        (Agg::PerDay, _) => 16,
        (_, Shown::Periods(p)) if p == per => return value,
        (_, Shown::Periods(p)) => sixteenths(p),
        (_, Shown::Range(from, to)) if buckets::whole(from, to) == Some(per) => return value,
        (_, Shown::Range(from, to)) => 16 * i128::from((to - from).num_days() + 1),
    };
    if !agg.adds_up() && agg != Agg::PerDay {
        return value;
    }
    let v = i128::from(value) * shown_len;
    let half = goal_len / 2;
    i64::try_from((v + if v < 0 { -half } else { half }) / goal_len).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn day_row(day: &str, v: i64) -> Row {
        Row {
            key: Some(day.into()),
            group: None,
            currency: None,
            value: Some(v),
            n: 1,
        }
    }

    #[test]
    fn running_totals_and_averages_of_seven() {
        let v = [None, Some(2), None, Some(4), Some(6)];
        assert_eq!(cumulative(&v), [None, Some(2), Some(2), Some(6), Some(12)]);
        let week: Vec<Option<i64>> = (1..=9).map(Some).collect();
        let avg = moving_average(&week);
        assert_eq!(avg[0], Some(1));
        assert_eq!(avg[6], Some(4));
        // 3..=9 → 42 / 7.
        assert_eq!(avg[8], Some(6));
        assert_eq!(moving_average(&[None, None]), [None, None]);
    }

    #[test]
    fn a_days_average_counts_days_up_to_today() {
        let rows = vec![day_row("2026-12-21", 3600), day_row("2026-12-22", 7200)];
        let range = (d("2026-12-21"), d("2026-12-27"));
        // Wednesday: three days so far.
        let out = by_days(rows.clone(), Agg::PerDay, None, range, d("2026-12-23"));
        assert_eq!(out[0].value, Some(3600));
        let best = by_days(rows, Agg::Best, Some(Period::Week), range, d("2026-12-23"));
        assert_eq!(best[0].key.as_deref(), Some("2026-12-21"));
        assert_eq!(best[0].value, Some(7200));
    }

    #[test]
    fn goals_scale_to_what_is_shown() {
        let ten_hours = 36_000;
        let week = Some(Period::Week);
        assert_eq!(
            scaled_goal(ten_hours, week, Agg::Sum, Shown::Periods(Period::Week)),
            ten_hours
        );
        // A day of a weekly goal.
        assert_eq!(
            scaled_goal(ten_hours, week, Agg::Sum, Shown::Periods(Period::Day)),
            5143
        );
        // This week, whole: the goal itself; any 14 days: twice.
        let whole = Shown::Range(d("2026-12-21"), d("2026-12-27"));
        assert_eq!(scaled_goal(ten_hours, week, Agg::Sum, whole), ten_hours);
        let two = Shown::Range(d("2026-12-10"), d("2026-12-23"));
        assert_eq!(scaled_goal(ten_hours, week, Agg::Sum, two), 2 * ten_hours);
        assert_eq!(scaled_goal(ten_hours, week, Agg::PerDay, whole), 5143);
        // A score is a score.
        assert_eq!(
            scaled_goal(235, None, Agg::Last, Shown::Periods(Period::Week)),
            235
        );
        assert_eq!(
            scaled_goal(235, week, Agg::Last, Shown::Periods(Period::Month)),
            235
        );
    }
}
