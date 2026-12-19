//! Schedules of rules (docs/021): "every weekday at 09:00" and the like, in a time zone.
//! Times are wall-clock times there: 09:00 stays 09:00 across daylight saving changes.
//! Plain functions without the database or the clock, so they are tested alone.

use chrono::{Datelike, Duration, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, TimeZone};
use chrono::{Utc, Weekday};
use chrono_tz::Tz;
use serde::Serialize;

/// The longest interval: once in a year at most.
const MAX_INTERVAL: u32 = 12;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase", tag = "every")]
pub enum Every {
    Day,
    /// Monday to Friday.
    Weekday,
    Week {
        days: Vec<String>,
    },
    /// The day of the month; past the month's end, its last day.
    Month {
        day: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Schedule {
    #[serde(flatten)]
    pub every: Every,
    /// "HH:MM" in the rule's time zone.
    pub at: String,
    /// Every n-th day, week or month, counted from the day the rule was turned on.
    pub interval: u32,
    #[serde(skip)]
    time: NaiveTime,
    #[serde(skip)]
    weekdays: Vec<Weekday>,
}

fn weekday(s: &str) -> Option<Weekday> {
    Some(match s {
        "mon" => Weekday::Mon,
        "tue" => Weekday::Tue,
        "wed" => Weekday::Wed,
        "thu" => Weekday::Thu,
        "fri" => Weekday::Fri,
        "sat" => Weekday::Sat,
        "sun" => Weekday::Sun,
        _ => return None,
    })
}

impl Schedule {
    /// From the file's `schedule = { every, at, days?, day?, interval? }`.
    pub fn parse(
        every: &str,
        at: &str,
        days: &[String],
        day: Option<u32>,
        interval: Option<u32>,
    ) -> Result<Self, String> {
        let time = NaiveTime::parse_from_str(at, "%H:%M")
            .ok()
            .filter(|_| at.len() == 5)
            .ok_or_else(|| format!("at: `{at}` is not a time like 09:00"))?;
        let interval = interval.unwrap_or(1);
        if !(1..=MAX_INTERVAL).contains(&interval) {
            return Err(format!("interval: 1 to {MAX_INTERVAL}"));
        }
        let unused = |what: &str, given: bool| {
            if given {
                Err(format!("`{what}` is not used with every = \"{every}\""))
            } else {
                Ok(())
            }
        };
        let mut weekdays = Vec::new();
        let every = match every {
            "day" | "weekday" => {
                unused("days", !days.is_empty())?;
                unused("day", day.is_some())?;
                if every == "weekday" {
                    unused("interval", interval != 1)?;
                    Every::Weekday
                } else {
                    Every::Day
                }
            }
            "week" => {
                unused("day", day.is_some())?;
                if days.is_empty() {
                    return Err("every = \"week\" needs `days`, like [\"mon\", \"thu\"]".into());
                }
                for d in days {
                    let w = weekday(d).ok_or_else(|| format!("days: unknown day `{d}`"))?;
                    if weekdays.contains(&w) {
                        return Err(format!("days: `{d}` is listed twice"));
                    }
                    weekdays.push(w);
                }
                Every::Week {
                    days: days.to_vec(),
                }
            }
            "month" => {
                unused("days", !days.is_empty())?;
                let day = day.ok_or("every = \"month\" needs `day`, 1 to 31")?;
                if !(1..=31).contains(&day) {
                    return Err("day: 1 to 31".into());
                }
                Every::Month { day }
            }
            other => {
                return Err(format!(
                    "every: `{other}` is not one of day, weekday, week, month"
                ))
            }
        };
        Ok(Schedule {
            every,
            at: at.to_string(),
            interval,
            time,
            weekdays,
        })
    }

    /// Does the rule run on this date? `anchor`: the date it was turned on.
    fn runs_on(&self, date: NaiveDate, anchor: NaiveDate) -> bool {
        let n = i64::from(self.interval);
        match &self.every {
            Every::Day => (date - anchor).num_days().rem_euclid(n) == 0,
            Every::Weekday => date.weekday().num_days_from_monday() < 5,
            Every::Week { .. } => {
                let weeks = (monday(date) - monday(anchor)).num_days() / 7;
                self.weekdays.contains(&date.weekday()) && weeks.rem_euclid(n) == 0
            }
            Every::Month { day } => {
                let months = i64::from(date.year() * 12 + date.month0() as i32)
                    - i64::from(anchor.year() * 12 + anchor.month0() as i32);
                date.day() == (*day).min(last_day(date)) && months.rem_euclid(n) == 0
            }
        }
    }

    /// The first run strictly after `after` (ms since the epoch, UTC). A run the server
    /// missed is not made up for: counting from now gives one run, not a batch.
    pub fn next_after(&self, after: i64, tz: Tz, anchor: i64) -> Option<i64> {
        let local = |ms: i64| {
            Utc.timestamp_millis_opt(ms)
                .single()
                .map(|t| t.with_timezone(&tz).date_naive())
        };
        let (start, anchor) = (local(after)?, local(anchor)?);
        // A year of days is enough for any schedule here; a little more for the interval.
        let horizon = 400 * i64::from(self.interval);
        (0..horizon)
            .map(|i| start + Duration::days(i))
            .filter(|d| self.runs_on(*d, anchor))
            .filter_map(|d| instant(tz, d.and_time(self.time)))
            .find(|t| *t > after)
    }
}

fn monday(d: NaiveDate) -> NaiveDate {
    d - Duration::days(i64::from(d.weekday().num_days_from_monday()))
}

fn last_day(d: NaiveDate) -> u32 {
    (28..=31)
        .rev()
        .find(|day| NaiveDate::from_ymd_opt(d.year(), d.month(), *day).is_some())
        .unwrap_or(28)
}

/// A wall-clock time in the zone as an instant. When the clock goes back the time comes
/// twice: the first counts. When it jumps forward over the time: the first minute after.
pub fn instant(tz: Tz, local: NaiveDateTime) -> Option<i64> {
    match tz.from_local_datetime(&local) {
        LocalResult::Single(t) | LocalResult::Ambiguous(t, _) => Some(t.timestamp_millis()),
        LocalResult::None => (1..=180).find_map(|m| {
            tz.from_local_datetime(&(local + Duration::minutes(m)))
                .earliest()
                .map(|t| t.timestamp_millis())
        }),
    }
}
