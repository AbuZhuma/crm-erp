//! Periods of a series in time: where each starts, which ones a range holds, and the
//! streak of days. Dates are local to the member's time zone; a date field has no zone,
//! a date-time is turned into the member's day.

use chrono::{DateTime, Datelike, Days, Months, NaiveDate, Timelike};
use chrono_tz::Tz;

use super::def::{Part, Period};

/// At most this many points in one answer.
pub const MAX_POINTS: usize = 400;

/// The first day of the period `day` is in; weeks start on Monday.
pub fn start(day: NaiveDate, p: Period) -> NaiveDate {
    match p {
        Period::Day => day,
        Period::Week => day - Days::new(u64::from(day.weekday().num_days_from_monday())),
        Period::Month => day.with_day(1).unwrap_or(day),
        Period::Quarter => {
            let month = (day.month0() / 3) * 3 + 1;
            NaiveDate::from_ymd_opt(day.year(), month, 1).unwrap_or(day)
        }
        Period::Year => NaiveDate::from_ymd_opt(day.year(), 1, 1).unwrap_or(day),
    }
}

pub fn next(day: NaiveDate, p: Period) -> NaiveDate {
    match p {
        Period::Day => day + Days::new(1),
        Period::Week => day + Days::new(7),
        Period::Month => day + Months::new(1),
        Period::Quarter => day + Months::new(3),
        Period::Year => day + Months::new(12),
    }
}

fn back(day: NaiveDate, p: Period, n: u32) -> NaiveDate {
    match p {
        Period::Day => day - Days::new(u64::from(n)),
        Period::Week => day - Days::new(7 * u64::from(n)),
        Period::Month => day - Months::new(n),
        Period::Quarter => day - Months::new(3 * n),
        Period::Year => day - Months::new(12 * n),
    }
}

/// Length of a period in sixteenths of a day, the average one for months and longer:
/// a goal of a week is a seventh a day, of a month 16/487.
pub fn sixteenths(p: Period) -> i128 {
    match p {
        Period::Day => 16,
        Period::Week => 112,
        Period::Month => 487,
        Period::Quarter => 1461,
        Period::Year => 5844,
    }
}

/// The calendar period `from`..=`to` is exactly, if it is one: a whole week, month,
/// quarter or year.
pub fn whole(from: NaiveDate, to: NaiveDate) -> Option<Period> {
    Period::ALL
        .into_iter()
        .find(|p| start(from, *p) == from && next(from, *p) - Days::new(1) == to)
}

/// The range a range is compared with: the same days of the period before when it starts
/// a calendar period ("this week so far" and the same days of the last), else as many
/// days just before it.
pub fn previous(from: NaiveDate, to: NaiveDate) -> (NaiveDate, NaiveDate) {
    let len = to - from;
    for p in [Period::Week, Period::Month, Period::Quarter, Period::Year] {
        if start(from, p) == from && to < next(from, p) {
            let first = back(from, p, 1);
            let whole = next(from, p) - Days::new(1) == to;
            let last = if whole {
                from - Days::new(1)
            } else {
                (first + len).min(from - Days::new(1))
            };
            return (first, last);
        }
    }
    let days = u64::try_from(len.num_days()).unwrap_or(0) + 1;
    (from - Days::new(days), from - Days::new(1))
}

/// The next longer period, if there is one.
pub fn coarser(p: Period) -> Option<Period> {
    match p {
        Period::Day => Some(Period::Week),
        Period::Week => Some(Period::Month),
        Period::Month => Some(Period::Quarter),
        Period::Quarter => Some(Period::Year),
        Period::Year => None,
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
        Period::Quarter => last - Months::new(21),
        Period::Year => last - Months::new(48),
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
    Period::ALL.into_iter().find(|p| p.name() == s)
}

fn parse_part(s: &str) -> Option<Part> {
    [Part::Weekday, Part::Hour]
        .into_iter()
        .find(|p| p.name() == s)
}

/// `crm_part(value, part, tz)` in SQL: the weekday (1 is Monday) of a date or a moment,
/// or the hour of a moment, in the zone `tz`.
pub fn sql_part(date: Option<&str>, ms: Option<i64>, part: &str, tz: &str) -> Option<String> {
    let part = parse_part(part)?;
    match (date, ms, part) {
        (Some(d), _, Part::Weekday) => {
            let day = NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()?;
            Some(day.weekday().number_from_monday().to_string())
        }
        (None, Some(ms), _) => {
            let tz: Tz = tz.parse().ok()?;
            let t = DateTime::from_timestamp_millis(ms)?.with_timezone(&tz);
            Some(match part {
                Part::Weekday => t.weekday().number_from_monday().to_string(),
                Part::Hour => t.hour().to_string(),
            })
        }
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
        assert_eq!(start(d("2026-12-19"), Period::Quarter), d("2026-10-01"));
        assert_eq!(start(d("2026-03-31"), Period::Quarter), d("2026-01-01"));
        assert_eq!(start(d("2026-12-19"), Period::Year), d("2026-01-01"));
        let quarters = list(d("2025-11-15"), d("2026-04-01"), Period::Quarter).unwrap();
        assert_eq!(
            quarters,
            vec![d("2025-10-01"), d("2026-01-01"), d("2026-04-01")]
        );
    }

    #[test]
    fn a_range_is_compared_with_the_same_days_before() {
        // This week so far (Mon–Wed) and the same days of the last.
        assert_eq!(
            previous(d("2026-12-21"), d("2026-12-23")),
            (d("2026-12-14"), d("2026-12-16"))
        );
        // A whole month with the whole month before, shorter as it is.
        assert_eq!(
            previous(d("2026-03-01"), d("2026-03-31")),
            (d("2026-02-01"), d("2026-02-28"))
        );
        // A whole quarter with the whole one before, across a year.
        assert_eq!(
            previous(d("2026-01-01"), d("2026-03-31")),
            (d("2025-10-01"), d("2025-12-31"))
        );
        // Any other days: as many just before.
        assert_eq!(
            previous(d("2026-12-17"), d("2026-12-23")),
            (d("2026-12-10"), d("2026-12-16"))
        );
        assert_eq!(whole(d("2026-12-21"), d("2026-12-27")), Some(Period::Week));
        assert_eq!(
            whole(d("2026-10-01"), d("2026-12-31")),
            Some(Period::Quarter)
        );
        assert_eq!(whole(d("2026-12-21"), d("2026-12-23")), None);
    }

    #[test]
    fn parts_of_a_moment_are_in_the_members_zone() {
        // 2026-12-18 20:30 UTC: a Friday at 20 in UTC, Saturday at 2 in Bishkek.
        let ms = 1_797_625_800_000;
        assert_eq!(
            sql_part(None, Some(ms), "weekday", "UTC").as_deref(),
            Some("5")
        );
        assert_eq!(
            sql_part(None, Some(ms), "hour", "UTC").as_deref(),
            Some("20")
        );
        assert_eq!(
            sql_part(None, Some(ms), "weekday", "Asia/Bishkek").as_deref(),
            Some("6")
        );
        assert_eq!(
            sql_part(None, Some(ms), "hour", "Asia/Bishkek").as_deref(),
            Some("2")
        );
        assert_eq!(
            sql_part(Some("2026-12-20"), None, "weekday", "UTC").as_deref(),
            Some("7")
        );
        assert_eq!(sql_part(Some("2026-12-20"), None, "hour", "UTC"), None);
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
