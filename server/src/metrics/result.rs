//! A metric's groups as the answer shows them: one series per currency (one for other
//! values), a point for every period of the range or every option, decimals as exact
//! strings. Periods without records are 0 for counts and sums and empty otherwise. Split
//! by a reference, a point is a record pointed to: those with the most first.

use chrono::NaiveDate;
use serde::Serialize;

use super::def::{Agg, Period};
use crate::db::metrics::Row;
use crate::fields::format_decimal;

/// Which points a series has.
pub enum Groups {
    One,
    Time(Vec<NaiveDate>),
    Options(Vec<String>),
    /// The records a reference field points to, as many as `MAX_RECORDS`.
    Records,
}

/// Records a metric split by a reference shows, the largest groups.
pub const MAX_RECORDS: usize = 30;

pub struct Shape {
    pub agg: Agg,
    pub scale: u32,
    pub groups: Groups,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Point {
    /// The period's first day or the option; none for a single value.
    pub x: Option<String>,
    pub v: Option<String>,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Series {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    pub points: Vec<Point>,
}

#[derive(Serialize, Debug)]
pub struct Counted {
    pub metric: String,
    /// `count`, `number`, `money`, `days` or `duration` (seconds).
    pub unit: &'static str,
    pub scale: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub period: Option<Period>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    pub series: Vec<Series>,
}

/// `sum / n` rounded half away from zero, in the same minimal units.
pub fn average(sum: i64, n: i64) -> i64 {
    if n == 0 {
        return 0;
    }
    let (s, n) = (i128::from(sum), i128::from(n));
    let half = if s < 0 { -n } else { n };
    i64::try_from((2 * s + half) / (2 * n)).unwrap_or(i64::MAX)
}

fn value(agg: Agg, row: &Row, scale: u32) -> Option<String> {
    match agg {
        Agg::Count | Agg::Streak => Some(row.n.to_string()),
        Agg::Avg => row.value.map(|v| format_decimal(average(v, row.n), scale)),
        _ => row.value.map(|v| format_decimal(v, scale)),
    }
}

fn empty(agg: Agg, scale: u32) -> Option<String> {
    match agg {
        Agg::Count => Some("0".to_string()),
        Agg::Sum => Some(format_decimal(0, scale)),
        _ => None,
    }
}

/// Keys of the largest groups, not counting records that point nowhere: by the number
/// of records for a count, by the value (all currencies together) otherwise.
fn largest(rows: &[Row], agg: Agg) -> Vec<Option<String>> {
    let mut sizes: Vec<(&str, i128)> = Vec::new();
    for r in rows {
        let Some(k) = r.key.as_deref() else { continue };
        let size = match agg {
            Agg::Count => i128::from(r.n),
            _ => i128::from(r.value.unwrap_or(0)).abs(),
        };
        match sizes.iter_mut().find(|(x, _)| *x == k) {
            Some((_, n)) => *n += size,
            None => sizes.push((k, size)),
        }
    }
    sizes.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    sizes.truncate(MAX_RECORDS);
    sizes
        .into_iter()
        .map(|(k, _)| Some(k.to_string()))
        .collect()
}

pub fn shape(rows: &[Row], s: &Shape) -> Vec<Series> {
    let mut currencies: Vec<Option<String>> = rows.iter().map(|r| r.currency.clone()).collect();
    currencies.sort();
    currencies.dedup();
    if currencies.is_empty() {
        currencies.push(None);
    }
    let xs: Vec<Option<String>> = match &s.groups {
        Groups::One => vec![None],
        Groups::Time(days) => days.iter().map(|d| Some(d.to_string())).collect(),
        Groups::Options(list) => list.iter().cloned().map(Some).collect(),
        Groups::Records => largest(rows, s.agg),
    };
    currencies
        .into_iter()
        .map(|currency| {
            let points = xs
                .iter()
                .map(|x| {
                    let row = rows.iter().find(|r| r.currency == currency && &r.key == x);
                    let v = match row {
                        Some(r) => value(s.agg, r, s.scale),
                        None => empty(s.agg, s.scale),
                    };
                    Point { x: x.clone(), v }
                })
                .collect();
            Series { currency, points }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(key: Option<&str>, currency: Option<&str>, value: Option<i64>, n: i64) -> Row {
        Row {
            key: key.map(str::to_string),
            currency: currency.map(str::to_string),
            value,
            n,
        }
    }

    #[test]
    fn averages_round_half_away_from_zero() {
        assert_eq!(average(5, 2), 3);
        assert_eq!(average(-5, 2), -3);
        assert_eq!(average(4, 3), 1);
        assert_eq!(average(0, 0), 0);
    }

    #[test]
    fn money_is_one_series_per_currency_with_every_period() {
        let days = vec![
            NaiveDate::from_ymd_opt(2026, 11, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
        ];
        let rows = [
            row(Some("2026-12-01"), Some("KGS"), Some(150_050), 2),
            row(Some("2026-11-01"), Some("USD"), Some(1_000), 1),
        ];
        let out = shape(
            &rows,
            &Shape {
                agg: Agg::Sum,
                scale: 2,
                groups: Groups::Time(days),
            },
        );
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].currency.as_deref(), Some("KGS"));
        assert_eq!(out[0].points[0].v.as_deref(), Some("0.00"));
        assert_eq!(out[0].points[1].v.as_deref(), Some("1500.50"));
        assert_eq!(out[1].points[0].v.as_deref(), Some("10.00"));
    }

    #[test]
    fn options_keep_their_order_and_empty_ones() {
        let rows = [row(Some("paid"), None, None, 3)];
        let groups = Groups::Options(vec!["draft".into(), "paid".into()]);
        let out = shape(
            &rows,
            &Shape {
                agg: Agg::Count,
                scale: 0,
                groups,
            },
        );
        let vs: Vec<_> = out[0].points.iter().map(|p| p.v.clone().unwrap()).collect();
        assert_eq!(vs, ["0", "3"]);
        let out = shape(
            &[],
            &Shape {
                agg: Agg::Max,
                scale: 0,
                groups: Groups::One,
            },
        );
        assert_eq!(out[0].points[0].v, None);
    }

    #[test]
    fn sums_go_from_the_largest_value() {
        let rows = [
            row(Some("food"), Some("KGS"), Some(12_050), 5),
            row(Some("rent"), Some("KGS"), Some(3_000_000), 1),
        ];
        let by = Shape {
            agg: Agg::Sum,
            scale: 2,
            groups: Groups::Records,
        };
        let xs: Vec<_> = shape(&rows, &by)[0]
            .points
            .iter()
            .map(|p| p.x.clone().unwrap())
            .collect();
        assert_eq!(xs, ["rent", "food"]);
    }

    #[test]
    fn records_go_from_the_largest_group() {
        let rows = [
            row(Some("b"), None, None, 2),
            row(None, None, None, 9),
            row(Some("a"), None, None, 5),
            row(Some("c"), None, None, 2),
        ];
        let by = Shape {
            agg: Agg::Count,
            scale: 0,
            groups: Groups::Records,
        };
        let out = shape(&rows, &by);
        let xs: Vec<_> = out[0]
            .points
            .iter()
            .map(|p| (p.x.as_deref().unwrap(), p.v.as_deref().unwrap()))
            .collect();
        assert_eq!(xs, [("a", "5"), ("b", "2"), ("c", "2")]);
    }
}
