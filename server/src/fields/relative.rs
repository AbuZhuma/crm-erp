//! Words a list filter may hold instead of a fixed value (docs/056): a day counted from
//! today, and `me`. They are put in when a list is read, for the one who reads it and in
//! their time zone, so a page "Today" shows each person their own today. Views and page
//! blocks keep the word. Offline clients count the same (`web/js/core/ranges.js`); both
//! sides are checked against `web/tests/query-cases.json`.

use std::borrow::Cow;

use chrono::{Datelike, Duration, NaiveDate};

use super::{Field, ME};

/// Days a filter on a date may name; weeks start on Monday.
pub const DAYS: &[&str] = &[
    "today",
    "yesterday",
    "tomorrow",
    "week_start",
    "month_start",
];

/// Who reads the list, and their today.
pub struct Now<'a> {
    pub member: &'a str,
    pub today: NaiveDate,
}

/// The day a word stands for, counted from `today`.
pub fn day(word: &str, today: NaiveDate) -> Option<NaiveDate> {
    match word {
        "today" => Some(today),
        "yesterday" => Some(today - Duration::days(1)),
        "tomorrow" => Some(today + Duration::days(1)),
        "week_start" => {
            Some(today - Duration::days(i64::from(today.weekday().num_days_from_monday())))
        }
        "month_start" => today.with_day(1),
        _ => None,
    }
}

/// Does `raw` stand for a value of this field, to be put in when the list is read?
pub fn is_word(field: &Field, raw: &str) -> bool {
    (field.ty.is_member() && raw == ME) || (field.def.type_id == "core.date" && DAYS.contains(&raw))
}

/// The value `raw` stands for: a word resolved for `now`, anything else as written.
pub fn resolve<'r>(field: &Field, raw: &'r str, now: &Now) -> Cow<'r, str> {
    if field.ty.is_member() && raw == ME {
        return Cow::Owned(now.member.to_string());
    }
    if field.def.type_id == "core.date" {
        if let Some(d) = day(raw, now.today) {
            return Cow::Owned(d.format("%Y-%m-%d").to_string());
        }
    }
    Cow::Borrowed(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_counted_from_today() {
        let thu = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        let at = |w| day(w, thu).unwrap().format("%Y-%m-%d").to_string();
        assert_eq!(at("today"), "2026-01-01");
        assert_eq!(at("yesterday"), "2025-12-31");
        assert_eq!(at("tomorrow"), "2026-01-02");
        assert_eq!(at("week_start"), "2025-12-29");
        assert_eq!(at("month_start"), "2026-01-01");
        assert!(day("someday", thu).is_none());
    }
}
