//! `core.repeat`: on which days something happens (docs/023), as one short text:
//!
//! | Value | Days |
//! |---|---|
//! | `once:2026-12-25` | that one day |
//! | `day` | every day |
//! | `weekdays` | Monday to Friday |
//! | `week:1,3,5` | these days of the week, 1 is Monday, 7 is Sunday |
//! | `week/2:6@2026-12-19` | every second week on Saturday, weeks counted from the week of that date |
//! | `month:15` | that day of each month; in a shorter month, its last day |
//!
//! The client has the same rules (`web/js/core/repeat.js`); `web/tests/repeat-cases.json`
//! holds for both.

use chrono::{Datelike, NaiveDate};
use rusqlite::types::Value as Sql;
use serde_json::{json, Value as Json};

use super::{Column, FieldError, FieldType, Op, Options, TEXT_COLUMN};

const REPEAT_OPS: &[Op] = &[Op::Empty, Op::NotEmpty];
const MAX_WEEKS: u32 = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)] // `occurs` is read by «Сегодня» (docs/023, part 6.3)
pub enum Repeat {
    Once(NaiveDate),
    Day,
    Weekdays,
    /// Days of the week, 1 (Monday) to 7, every `every` weeks from the week of `from`.
    Week {
        days: Vec<u32>,
        every: u32,
        from: Option<NaiveDate>,
    },
    Month(u32),
}

fn date(s: &str) -> Option<NaiveDate> {
    (s.len() == 10).then(|| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())?
}

fn days(s: &str) -> Option<Vec<u32>> {
    let mut out = Vec::new();
    for part in s.split(',') {
        let d: u32 = part.parse().ok().filter(|d| (1..=7).contains(d))?;
        if part.len() != 1 || out.contains(&d) {
            return None;
        }
        out.push(d);
    }
    out.sort_unstable();
    Some(out)
}

#[allow(dead_code)]
impl Repeat {
    pub fn parse(s: &str) -> Option<Repeat> {
        match s {
            "day" => return Some(Repeat::Day),
            "weekdays" => return Some(Repeat::Weekdays),
            _ => {}
        }
        let (kind, rest) = s.split_once(':')?;
        match kind {
            "once" => date(rest).map(Repeat::Once),
            "month" => {
                let d: u32 = rest.parse().ok().filter(|d| (1..=31).contains(d))?;
                (rest == d.to_string()).then_some(Repeat::Month(d))
            }
            "week" => Some(Repeat::Week {
                days: days(rest)?,
                every: 1,
                from: None,
            }),
            _ => {
                let n = kind.strip_prefix("week/")?;
                let every: u32 = n.parse().ok().filter(|n| (2..=MAX_WEEKS).contains(n))?;
                let (list, from) = rest.split_once('@')?;
                (n == every.to_string()).then_some(())?;
                Some(Repeat::Week {
                    days: days(list)?,
                    every,
                    from: Some(date(from)?),
                })
            }
        }
    }

    /// The one way to write it; `parse(text())` gives the same rule.
    pub fn text(&self) -> String {
        match self {
            Repeat::Once(d) => format!("once:{d}"),
            Repeat::Day => "day".into(),
            Repeat::Weekdays => "weekdays".into(),
            Repeat::Week { days, every, from } => {
                let list: Vec<String> = days.iter().map(u32::to_string).collect();
                match from {
                    Some(f) if *every > 1 => format!("week/{every}:{}@{f}", list.join(",")),
                    _ => format!("week:{}", list.join(",")),
                }
            }
            Repeat::Month(d) => format!("month:{d}"),
        }
    }

    /// Does it happen on `day`?
    pub fn occurs(&self, day: NaiveDate) -> bool {
        let weekday = day.weekday().number_from_monday();
        match self {
            Repeat::Once(d) => *d == day,
            Repeat::Day => true,
            Repeat::Weekdays => weekday <= 5,
            Repeat::Week { days, every, from } => {
                if !days.contains(&weekday) {
                    return false;
                }
                let Some(from) = from else { return true };
                let monday =
                    |d: NaiveDate| d.num_days_from_ce() - d.weekday().num_days_from_monday() as i32;
                let weeks = (monday(day) - monday(*from)) / 7;
                weeks >= 0 && (weeks as u32).is_multiple_of(*every)
            }
            Repeat::Month(d) => {
                let last = last_day(day.year(), day.month());
                day.day() == (*d).min(last)
            }
        }
    }
}

#[allow(dead_code)]
fn last_day(year: i32, month: u32) -> u32 {
    let (y, m) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    NaiveDate::from_ymd_opt(y, m, 1)
        .and_then(|d| d.pred_opt())
        .map_or(28, |d| d.day())
}

struct RepeatType;

pub fn repeat(o: &Options) -> Result<Box<dyn FieldType>, String> {
    o.allow(&[])?;
    Ok(Box::new(RepeatType))
}

impl FieldType for RepeatType {
    fn columns(&self) -> &'static [Column] {
        TEXT_COLUMN
    }

    fn write(&self, value: &Json) -> Result<Vec<Sql>, FieldError> {
        let bad = || {
            FieldError::invalid("expected a repeat like day, weekdays, week:1,3,5, week/2:6@2026-12-19, month:15 or once:2026-12-25")
        };
        let Json::String(s) = value else {
            return Err(bad());
        };
        let r = Repeat::parse(s).ok_or_else(bad)?;
        Ok(vec![Sql::Text(r.text())])
    }

    fn read(&self, columns: &[Sql]) -> Json {
        match &columns[0] {
            Sql::Text(s) => Json::String(s.clone()),
            _ => Json::Null,
        }
    }

    fn schema(&self) -> Json {
        json!({
            "type": "string",
            "description": "day | weekdays | week:<days 1-7> | week/<2-8>:<days>@<first week date> | month:<1-31> | once:<date>",
            "example": "week:1,3,5",
        })
    }

    fn ops(&self) -> &'static [Op] {
        REPEAT_OPS
    }

    fn filter(&self, _raw: &str) -> Result<Sql, FieldError> {
        Err(FieldError::invalid("only empty and notempty"))
    }
}

#[cfg(test)]
mod tests {
    use super::Repeat;
    use chrono::NaiveDate;
    use serde_json::Value as Json;

    fn day(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").expect("date")
    }

    #[test]
    fn same_cases_as_the_client() {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../web/tests/repeat-cases.json"
        ))
        .expect("repeat-cases.json");
        let cases: Json = serde_json::from_str(&text).expect("json");
        for bad in cases["invalid"].as_array().expect("invalid") {
            let bad = bad.as_str().expect("text");
            assert_eq!(Repeat::parse(bad), None, "{bad:?} must be refused");
        }
        for c in cases["cases"].as_array().expect("cases") {
            let rule = c["rule"].as_str().expect("rule");
            let r = Repeat::parse(rule).unwrap_or_else(|| panic!("{rule} must parse"));
            assert_eq!(r.text(), c["text"].as_str().expect("text"), "{rule}");
            assert_eq!(
                Repeat::parse(&r.text()),
                Some(r.clone()),
                "{rule}: text parses back"
            );
            for d in c["yes"].as_array().expect("yes") {
                assert!(r.occurs(day(d.as_str().expect("day"))), "{rule} on {d}");
            }
            for d in c["no"].as_array().expect("no") {
                assert!(
                    !r.occurs(day(d.as_str().expect("day"))),
                    "{rule} not on {d}"
                );
            }
        }
    }
}
