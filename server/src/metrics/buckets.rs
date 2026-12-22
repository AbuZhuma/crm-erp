//! Periods of a series in time: where each starts, which ones a range holds, and the
//! streak of days. Dates are local to the member's time zone; a date field has no zone,
//! a date-time is turned into the member's day.

use chrono::{DateTime, Datelike, Days, Months, NaiveDate};
use chrono_tz::Tz;

use super::def::Period;

/// At most this many points in one answer.
pub const MAX_POINTS: usize = 400;

/// The first day of the period `day` is in; weeks start on Monday.
pub fn start(day: NaiveDate, p: Period) -> NaiveDate {
    match p {
        Period::Day => day,
        Period::Week => day - Days::new(u64::from(day.weekday().num_days_from_monday())),
        Period::Month => day.with_day(1).unwrap_or(day),
    }
}

fn next(day: NaiveDate, p: Period) -> NaiveDate {
    match p {
        Period::Day => day + Days::new(1),
        Period::Week => day + Days::new(7),
        Period::Month => day + Months::new(1),
    }
}

/// The first and the last day of the period `today` is in.
pub fn current(p: Period, today: NaiveDate) -> (NaiveDate, NaiveDate) {
    let first = start(today, p);
    (first, next(first, p) - Days::new(1))
}

/// The range shown when none is asked: the last 30 days, 12 weeks or 12 months.
pub fn default_range(p: Period, today: NaiveDate) -> (NaiveDate, NaiveDate) {
    let last = start(today, p);
    let first = match p {
        Period::Day => last - Days::new(29),
        Period::Week => last - Days::new(7 * 11),
        Period::Month => last - Months::new(11),
    };
    (first, today)
}

/// Starts of the periods from `from` to `to`, both included.
pub fn list(from: NaiveDate, to: NaiveDate, p: Period) -> Result<Vec<NaiveDate>, String> {
    if from > to {
        return Err("`from` is after `to`".into());
    }
    let mut out = Vec::new();
    let mut at = start(from, p);
    while at <= to {
        if out.len() == MAX_POINTS {
            return Err(format!("at most {MAX_POINTS} points; take a shorter range"));
        }
        out.push(at);
        at = next(at, p);
    }
    Ok(out)
}

/// The member's day of a moment in milliseconds.
pub fn local_day(ms: i64, tz: Tz) -> Option<NaiveDate> {
    DateTime::from_timestamp_millis(ms).map(|t| t.with_timezone(&tz).date_naive())
}

/// The first moment of a day in the zone, in milliseconds (the earliest one at a shift).
pub fn day_start_ms(day: NaiveDate, tz: Tz) -> i64 {
    let midnight = day.and_hms_opt(0, 0, 0).unwrap_or_default();
    midnight.and_local_timezone(tz).earliest().map_or_else(
        || midnight.and_utc().timestamp_millis(),
        |t| t.timestamp_millis(),
    )
}

pub fn parse_period(s: &str) -> Option<Period> {
    match s {
        "day" => Some(Period::Day),
        "week" => Some(Period::Week),
        "month" => Some(Period::Month),
        _ => None,
    }
}

/// `crm_bucket(value, period, tz)` in SQL: the start of the period of a date
/// (`YYYY-MM-DD`) or of a moment (milliseconds, in the zone `tz`).
pub fn sql_bucket(date: Option<&str>, ms: Option<i64>, period: &str, tz: &str) -> Option<String> {
    let p = parse_period(period)?;
    let day = match (date, ms) {
        (Some(d), _) => NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()?,
        (None, Some(ms)) => local_day(ms, tz.parse().ok()?)?,
        _ => return None,
    };
    Some(start(day, p).to_string())
}

/// Days in a row with records, ending today, or yesterday while today has none yet.
/// `days`: the days with records, newest first, each once.
pub fn streak(days: &[NaiveDate], today: NaiveDate) -> i64 {
    let mut expect = match days.first() {
        Some(d) if *d == today => today,
        Some(d) if Some(*d) == today.pred_opt() => *d,
        _ => return 0,
    };
    let mut n = 0;
    for d in days {
        if *d != expect {
            break;
        }
        n += 1;
        expect = match expect.pred_opt() {
            Some(p) => p,
            None => break,
        };
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn periods_start_on_monday_and_the_first() {
        assert_eq!(start(d("2026-12-19"), Period::Week), d("2026-12-14"));
        assert_eq!(start(d("2026-12-14"), Period::Week), d("2026-12-14"));
        assert_eq!(start(d("2024-02-29"), Period::Month), d("2024-02-01"));
        let months = list(d("2026-01-31"), d("2026-04-01"), Period::Month).unwrap();
        assert_eq!(
            months,
            vec![
                d("2026-01-01"),
                d("2026-02-01"),
                d("2026-03-01"),
                d("2026-04-01")
            ]
        );
        assert_eq!(
            default_range(Period::Week, d("2026-12-19")).0,
            d("2026-09-28")
        );
        assert!(list(d("2020-01-01"), d("2026-01-01"), Period::Day).is_err());
    }

    #[test]
    fn a_moment_falls_on_the_members_day() {
        // 2026-12-18 20:30 UTC is already the 19th in Bishkek (UTC+6).
        let ms = 1_797_625_800_000;
        assert_eq!(
            sql_bucket(None, Some(ms), "day", "UTC").as_deref(),
            Some("2026-12-18")
        );
        assert_eq!(
            sql_bucket(None, Some(ms), "day", "Asia/Bishkek").as_deref(),
            Some("2026-12-19")
        );
        assert_eq!(
            sql_bucket(Some("2026-12-19"), None, "month", "UTC").as_deref(),
            Some("2026-12-01")
        );
        assert_eq!(
            day_start_ms(d("2026-12-19"), chrono_tz::Asia::Bishkek),
            1_797_616_800_000
        );
    }

    #[test]
    fn a_streak_counts_days_in_a_row() {
        let today = d("2026-12-19");
        assert_eq!(
            streak(&[d("2026-12-19"), d("2026-12-18"), d("2026-12-16")], today),
            2
        );
        assert_eq!(streak(&[d("2026-12-18"), d("2026-12-17")], today), 2);
        assert_eq!(streak(&[d("2026-12-17")], today), 0);
        assert_eq!(streak(&[], today), 0);
    }
}
