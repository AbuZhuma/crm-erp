use chrono::{NaiveDate, TimeZone};
use chrono_tz::Tz;
use serde_json::json;

use super::schedule::Schedule;
use super::values::{Context, Piece, Value};

fn ms(tz: Tz, y: i32, m: u32, d: u32, h: u32, min: u32) -> i64 {
    tz.with_ymd_and_hms(y, m, d, h, min, 0)
        .earliest()
        .expect("a time")
        .timestamp_millis()
}

fn local(tz: Tz, t: i64) -> String {
    chrono::Utc
        .timestamp_millis_opt(t)
        .single()
        .expect("a time")
        .with_timezone(&tz)
        .format("%Y-%m-%d %a %H:%M")
        .to_string()
}

fn sched(
    every: &str,
    at: &str,
    days: &[&str],
    day: Option<u32>,
    interval: Option<u32>,
) -> Schedule {
    let days: Vec<String> = days.iter().map(|s| s.to_string()).collect();
    Schedule::parse(every, at, &days, day, interval).expect("a schedule")
}

/// The next `n` runs after `from`, as local times.
fn runs(s: &Schedule, tz: Tz, from: i64, anchor: i64, n: usize) -> Vec<String> {
    let mut at = from;
    (0..n)
        .map(|_| {
            at = s.next_after(at, tz, anchor).expect("a next run");
            local(tz, at)
        })
        .collect()
}

#[test]
fn every_kind_of_schedule_finds_its_next_run() {
    let tz: Tz = "Asia/Bishkek".parse().expect("tz");
    // Friday 2026-12-18, 10:00.
    let now = ms(tz, 2026, 12, 18, 10, 0);
    let day = sched("day", "09:00", &[], None, None);
    assert_eq!(
        runs(&day, tz, now, now, 2),
        ["2026-12-19 Sat 09:00", "2026-12-20 Sun 09:00"]
    );
    let before_nine = ms(tz, 2026, 12, 18, 8, 59);
    assert_eq!(
        runs(&day, tz, before_nine, now, 1),
        ["2026-12-18 Fri 09:00"]
    );
    let weekday = sched("weekday", "09:00", &[], None, None);
    assert_eq!(
        runs(&weekday, tz, now, now, 2),
        ["2026-12-21 Mon 09:00", "2026-12-22 Tue 09:00"]
    );
    let week = sched("week", "18:30", &["mon", "thu"], None, None);
    assert_eq!(
        runs(&week, tz, now, now, 3),
        [
            "2026-12-21 Mon 18:30",
            "2026-12-24 Thu 18:30",
            "2026-12-28 Mon 18:30"
        ]
    );
    let fortnight = sched("week", "09:00", &["mon"], None, Some(2));
    assert_eq!(
        runs(&fortnight, tz, now, now, 2),
        ["2026-12-28 Mon 09:00", "2027-01-11 Mon 09:00"]
    );
    let month_end = sched("month", "09:00", &[], Some(31), None);
    assert_eq!(
        runs(&month_end, tz, now, now, 3),
        [
            "2026-12-31 Thu 09:00",
            "2027-01-31 Sun 09:00",
            "2027-02-28 Sun 09:00"
        ]
    );
    let quarter = sched("month", "09:00", &[], Some(1), Some(3));
    assert_eq!(
        runs(&quarter, tz, now, now, 2),
        ["2027-03-01 Mon 09:00", "2027-06-01 Tue 09:00"]
    );
}

#[test]
fn nine_stays_nine_across_daylight_saving() {
    let tz: Tz = "Europe/Berlin".parse().expect("tz");
    // Clocks go forward on 2027-03-28 and back on 2027-10-31.
    let day = sched("day", "09:00", &[], None, None);
    let from = ms(tz, 2027, 3, 27, 10, 0);
    assert_eq!(
        runs(&day, tz, from, from, 2),
        ["2027-03-28 Sun 09:00", "2027-03-29 Mon 09:00"]
    );
    let from = ms(tz, 2027, 10, 30, 10, 0);
    assert_eq!(
        runs(&day, tz, from, from, 2),
        ["2027-10-31 Sun 09:00", "2027-11-01 Mon 09:00"]
    );
    // 02:30 does not exist on the day clocks go forward: the first minute after the gap.
    let night = sched("day", "02:30", &[], None, None);
    let from = ms(tz, 2027, 3, 27, 10, 0);
    assert_eq!(
        runs(&night, tz, from, from, 2),
        ["2027-03-28 Sun 03:00", "2027-03-29 Mon 02:30"]
    );
    // 02:30 comes twice on the day clocks go back: once only.
    let from = ms(tz, 2027, 10, 30, 10, 0);
    assert_eq!(
        runs(&night, tz, from, from, 2),
        ["2027-10-31 Sun 02:30", "2027-11-01 Mon 02:30"]
    );
}

#[test]
fn missed_runs_make_one_run() {
    let tz: Tz = "Asia/Bishkek".parse().expect("tz");
    let day = sched("day", "09:00", &[], None, None);
    let enabled = ms(tz, 2026, 12, 1, 12, 0);
    // The server was down for a week: the next run counts from now, so there is one.
    let back = ms(tz, 2026, 12, 8, 12, 0);
    assert_eq!(runs(&day, tz, back, enabled, 1), ["2026-12-09 Wed 09:00"]);
}

#[test]
fn schedule_files_are_checked() {
    let bad = |every: &str, at: &str, days: &[&str], day: Option<u32>, interval: Option<u32>| {
        let days: Vec<String> = days.iter().map(|s| s.to_string()).collect();
        Schedule::parse(every, at, &days, day, interval).expect_err("refused")
    };
    assert!(bad("hour", "09:00", &[], None, None).contains("every"));
    assert!(bad("day", "9:00", &[], None, None).contains("at"));
    assert!(bad("day", "25:00", &[], None, None).contains("at"));
    assert!(bad("week", "09:00", &[], None, None).contains("days"));
    assert!(bad("week", "09:00", &["mon", "mon"], None, None).contains("twice"));
    assert!(bad("week", "09:00", &["monday"], None, None).contains("unknown day"));
    assert!(bad("month", "09:00", &[], None, None).contains("day"));
    assert!(bad("month", "09:00", &[], Some(32), None).contains("1 to 31"));
    assert!(bad("weekday", "09:00", &[], None, Some(2)).contains("interval"));
    assert!(bad("day", "09:00", &[], None, Some(0)).contains("interval"));
    assert!(bad("day", "09:00", &["mon"], None, None).contains("days"));
}

#[test]
fn values_take_the_time_and_the_record() {
    let tz: Tz = "Asia/Bishkek".parse().expect("tz");
    // 23:30 UTC is already the next day in Bishkek (UTC+6).
    let now = chrono::Utc
        .with_ymd_and_hms(2026, 12, 18, 23, 30, 0)
        .single()
        .expect("a time")
        .timestamp_millis();
    let record = json!({ "title": "Chairs", "amount": { "amount": "12.50", "currency": "KGS" } });
    let input = json!({ "note": "by hand", "to": "0193d2a4-7c1e-7b3a-9f00-3c2d1e0f4a5b" });
    let cx = Context {
        now,
        tz,
        record_id: Some("r1"),
        record: record.as_object(),
        input: input.as_object(),
        me: Some("m1"),
        members: None,
    };
    let v = |s: serde_json::Value| Value::parse(&s).expect("a value").resolve(&cx);
    assert_eq!(v(json!("@me")), json!("m1"));
    assert_eq!(v(json!("@input.to")), input["to"]);
    assert_eq!(
        v(json!("{record.title}: {input.note}")),
        json!("Chairs: by hand")
    );
    assert!(Value::parse(&json!("@input.")).is_err());
    assert_eq!(
        v(json!("@today")),
        json!(NaiveDate::from_ymd_opt(2026, 12, 19)
            .expect("date")
            .to_string())
    );
    assert_eq!(v(json!("@now")), json!("2026-12-18T23:30:00.000Z"));
    assert_eq!(v(json!("@record.id")), json!("r1"));
    assert_eq!(
        v(json!("@record.amount")),
        json!({ "amount": "12.50", "currency": "KGS" })
    );
    assert_eq!(v(json!("@record.nothing")), json!(null));
    assert_eq!(
        v(json!("Paid: {record.title}, {record.amount} on {today}")),
        json!("Paid: Chairs, 12.50 KGS on 2026-12-19")
    );
    assert_eq!(v(json!("{{not a field}}")), json!("{not a field}"));
    assert_eq!(v(json!(42)), json!(42));
    assert_eq!(v(json!("plain")), json!("plain"));
    assert_eq!(
        Value::parse(&json!("{record.title}!")).expect("a value"),
        Value::Text(vec![Piece::Field("title".into()), Piece::Lit("!".into())])
    );
    for bad in [
        "@yesterday",
        "@record.",
        "{title}",
        "{record.title",
        "a } b",
    ] {
        assert!(Value::parse(&json!(bad)).is_err(), "{bad} is refused");
    }
}
