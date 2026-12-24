//! A metric's groups as the answer shows them: one series per group of the second
//! breakdown and per currency (one for other values), a point for every period of the
//! range, every option or part, decimals as exact strings. Periods without records are 0
//! for counts and sums and empty otherwise. Split by a reference, a point is a record
//! pointed to: those with the most first. Values stay whole numbers of the smallest unit
//! until they are written, so what is added up later stays exact.

use chrono::NaiveDate;
use serde::Serialize;

use super::def::{Agg, Period, Transform};
use crate::db::metrics::Row;
use crate::fields::format_decimal;

/// Which points a series has.
pub enum Groups {
    One,
    Time(Vec<NaiveDate>),
    /// Options of a choice (and values of its own, after them) or parts of a date.
    Options(Vec<String>),
    /// The records a reference field points to, as many as `MAX_RECORDS`.
    Records,
}

/// Which series the second breakdown makes.
pub enum Splits {
    None,
    Options(Vec<String>),
    /// The records a reference points to, as many as `MAX_GROUPS`.
    Records,
}

/// Records a metric split by a reference shows, the largest groups.
pub const MAX_RECORDS: usize = 30;
/// Series of a second breakdown at most.
pub const MAX_GROUPS: usize = 12;

pub struct Shape {
    pub agg: Agg,
    pub groups: Groups,
    pub splits: Splits,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Point {
    /// The period's first day, the option or the part; none for a single value.
    pub x: Option<String>,
    pub v: Option<String>,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Series {
    /// The option or record of the second breakdown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    pub points: Vec<Point>,
}

/// A series before it is written: values in the smallest unit.
#[derive(Debug, Clone, PartialEq)]
pub struct Raw {
    pub group: Option<String>,
    pub currency: Option<String>,
    pub values: Vec<Option<i64>>,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transform: Option<Transform>,
    pub series: Vec<Series>,
    /// The same over the range before, to compare with.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous: Option<Previous>,
}

#[derive(Serialize, Debug)]
pub struct Previous {
    pub from: String,
    pub to: String,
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

fn value(agg: Agg, row: &Row) -> Option<i64> {
    match agg {
        Agg::Count | Agg::Streak => Some(row.n),
        Agg::Avg => row.value.map(|v| average(v, row.n)),
        _ => row.value,
    }
}

fn empty(agg: Agg) -> Option<i64> {
    match agg {
        Agg::Count | Agg::Sum | Agg::PerDay => Some(0),
        _ => None,
    }
}

/// Size of a group, for the largest first: records for a count, the value otherwise.
fn size(agg: Agg, r: &Row) -> i128 {
    match agg {
        Agg::Count => i128::from(r.n),
        _ => i128::from(r.value.unwrap_or(0)).abs(),
    }
}

/// Keys of the largest groups, not counting those that are none, all currencies together.
fn largest<'a>(keys: impl Iterator<Item = (Option<&'a str>, i128)>, max: usize) -> Vec<String> {
    let mut sizes: Vec<(&str, i128)> = Vec::new();
    for (k, n) in keys {
        let Some(k) = k else { continue };
        match sizes.iter_mut().find(|(x, _)| *x == k) {
            Some((_, m)) => *m += n,
            None => sizes.push((k, n)),
        }
    }
    sizes.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    sizes.truncate(max);
    sizes.into_iter().map(|(k, _)| k.to_string()).collect()
}

/// Known keys in their order, then those found besides them (own values of a choice).
fn known_then_found<'a>(
    known: &[String],
    found: impl Iterator<Item = Option<&'a str>>,
) -> Vec<String> {
    let mut extra: Vec<String> = found
        .flatten()
        .filter(|k| !known.iter().any(|x| x == k))
        .map(str::to_string)
        .collect();
    extra.sort();
    extra.dedup();
    known.iter().cloned().chain(extra).collect()
}

/// The points of the answer and its series with values in the smallest unit.
pub fn shape_raw(rows: &[Row], s: &Shape) -> (Vec<Option<String>>, Vec<Raw>) {
    let xs: Vec<Option<String>> = match &s.groups {
        Groups::One => vec![None],
        Groups::Time(days) => days.iter().map(|d| Some(d.to_string())).collect(),
        Groups::Options(list) => known_then_found(list, rows.iter().map(|r| r.key.as_deref()))
            .into_iter()
            .map(Some)
            .collect(),
        Groups::Records => largest(
            rows.iter().map(|r| (r.key.as_deref(), size(s.agg, r))),
            MAX_RECORDS,
        )
        .into_iter()
        .map(Some)
        .collect(),
    };
    let groups: Vec<Option<String>> = match &s.splits {
        Splits::None => vec![None],
        Splits::Options(list) => {
            // Only the options with records: an empty one is no series.
            let all = known_then_found(list, rows.iter().map(|r| r.group.as_deref()));
            all.into_iter()
                .filter(|g| rows.iter().any(|r| r.group.as_deref() == Some(g)))
                .map(Some)
                .collect()
        }
        Splits::Records => largest(
            rows.iter().map(|r| (r.group.as_deref(), size(s.agg, r))),
            MAX_GROUPS,
        )
        .into_iter()
        .map(Some)
        .collect(),
    };
    let mut currencies: Vec<Option<String>> = rows.iter().map(|r| r.currency.clone()).collect();
    currencies.sort();
    currencies.dedup();
    if currencies.is_empty() {
        currencies.push(None);
    }
    let mut out = Vec::new();
    for group in if groups.is_empty() {
        vec![None]
    } else {
        groups
    } {
        for currency in &currencies {
            let values = xs
                .iter()
                .map(|x| {
                    rows.iter()
                        .find(|r| &r.currency == currency && &r.key == x && r.group == group)
                        .map_or_else(|| empty(s.agg), |r| value(s.agg, r))
                })
                .collect();
            out.push(Raw {
                group: group.clone(),
                currency: currency.clone(),
                values,
            });
        }
    }
    (xs, out)
}

/// Series as the answer writes them.
pub fn written(xs: &[Option<String>], raws: Vec<Raw>, scale: u32) -> Vec<Series> {
    raws.into_iter()
        .map(|r| Series {
            group: r.group,
            currency: r.currency,
            points: xs
                .iter()
                .zip(r.values)
                .map(|(x, v)| Point {
                    x: x.clone(),
                    v: v.map(|v| format_decimal(v, scale)),
                })
                .collect(),
        })
        .collect()
}

#[cfg(test)]
fn shape(rows: &[Row], s: &Shape, scale: u32) -> Vec<Series> {
    let (xs, raws) = shape_raw(rows, s);
    written(&xs, raws, scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(key: Option<&str>, currency: Option<&str>, value: Option<i64>, n: i64) -> Row {
        Row {
            key: key.map(str::to_string),
            group: None,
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
                groups: Groups::Time(days),
                splits: Splits::None,
            },
            2,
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
                groups,
                splits: Splits::None,
            },
            0,
        );
        let vs: Vec<_> = out[0].points.iter().map(|p| p.v.clone().unwrap()).collect();
        assert_eq!(vs, ["0", "3"]);
        let out = shape(
            &[],
            &Shape {
                agg: Agg::Max,
                groups: Groups::One,
                splits: Splits::None,
            },
            0,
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
            groups: Groups::Records,
            splits: Splits::None,
        };
        let xs: Vec<_> = shape(&rows, &by, 2)[0]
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
            groups: Groups::Records,
            splits: Splits::None,
        };
        let out = shape(&rows, &by, 0);
        let xs: Vec<_> = out[0]
            .points
            .iter()
            .map(|p| (p.x.as_deref().unwrap(), p.v.as_deref().unwrap()))
            .collect();
        assert_eq!(xs, [("a", "5"), ("b", "2"), ("c", "2")]);
    }

    #[test]
    fn a_second_breakdown_is_a_series_per_option_with_records() {
        let mut rows = vec![
            row(Some("2026-12-14"), None, Some(3600), 1),
            row(Some("2026-12-21"), None, Some(1800), 1),
            row(Some("2026-12-21"), None, Some(600), 1),
            row(Some("2026-12-21"), None, Some(60), 1),
        ];
        rows[0].group = Some("ielts".into());
        rows[1].group = Some("ort".into());
        rows[2].group = Some("ielts".into());
        rows[3].group = Some("chess".into());
        let days = ["2026-12-14", "2026-12-21"]
            .map(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").unwrap())
            .to_vec();
        let out = shape(
            &rows,
            &Shape {
                agg: Agg::Sum,
                groups: Groups::Time(days),
                splits: Splits::Options(vec!["ort".into(), "ielts".into(), "sat".into()]),
            },
            0,
        );
        let got: Vec<(Option<&str>, Vec<&str>)> = out
            .iter()
            .map(|s| {
                (
                    s.group.as_deref(),
                    s.points.iter().map(|p| p.v.as_deref().unwrap()).collect(),
                )
            })
            .collect();
        // No series for SAT; an own value after the options.
        assert_eq!(
            got,
            [
                (Some("ort"), vec!["0", "1800"]),
                (Some("ielts"), vec!["3600", "600"]),
                (Some("chess"), vec!["0", "60"]),
            ]
        );
    }

    #[test]
    fn own_values_of_a_choice_follow_its_options() {
        let rows = [
            row(Some("Бишкек"), None, None, 2),
            row(Some("online"), None, None, 1),
        ];
        let out = shape(
            &rows,
            &Shape {
                agg: Agg::Count,
                groups: Groups::Options(vec!["online".into(), "school".into()]),
                splits: Splits::None,
            },
            0,
        );
        let xs: Vec<_> = out[0].points.iter().map(|p| p.x.clone().unwrap()).collect();
        assert_eq!(xs, ["online", "school", "Бишкек"]);
    }
}
