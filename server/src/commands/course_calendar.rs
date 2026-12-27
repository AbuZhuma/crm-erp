//! «Календарь плана» (docs/060): one month of the plan as a calendar — the weeks that
//! touch it, the tests of the plan, deadlines and countdowns of the workspace, each
//! record once — and the hours of each direction on each day, counted as «День» counts
//! them. Read through the list API, so rights hold as everywhere.

use chrono::{Datelike, Duration, NaiveDate};
use rusqlite::Connection;
use serde::Serialize;

use super::course_day::WEEKDAYS;
use super::course_group::{applies, week_of};
use super::course_read::{all, id_of, int, rows, tables, Rec, Tables, SLOT, TEST, WEEK};
use super::read::readable_collections;
use super::today::{now_in, COUNTDOWN, DEADLINE};
use super::{Caller, Env};
use crate::error::ApiError;

const ALL: &str = "500";

#[derive(Serialize)]
pub struct Event {
    /// `test`, `deadline` or `countdown`.
    pub kind: &'static str,
    pub date: String,
    #[serde(flatten)]
    pub item: Rec,
}

/// Seconds one section plans on a day: its slots of the day and its tests.
#[derive(Serialize)]
pub struct Hours {
    pub section: String,
    pub secs: i64,
}

#[derive(Serialize)]
pub struct Day {
    pub date: String,
    pub plan: Vec<Hours>,
}

#[derive(Serialize)]
pub struct Month {
    pub month: String,
    /// The days the grid shows: Monday before the first to Sunday after the last.
    pub from: String,
    pub to: String,
    pub today: String,
    pub weeks: Vec<Rec>,
    pub events: Vec<Event>,
    /// Days of the grid with anything planned.
    pub days: Vec<Day>,
}

fn bad_month() -> ApiError {
    ApiError::bad_request("invalid_month", "a month like 2027-01").field("month")
}

/// `GET /course/calendar?month=YYYY-MM`; without `month`, the member's current one.
pub fn month(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    params: &[(String, String)],
) -> Result<Month, ApiError> {
    let today = now_in(caller).date_naive();
    if let Some((k, _)) = params.iter().find(|(k, _)| k != "month") {
        return Err(ApiError::bad_request("unknown_parameter", "unknown query parameter").field(k));
    }
    let first = match params.iter().find(|(k, _)| k == "month") {
        Some((_, v)) => {
            NaiveDate::parse_from_str(&format!("{v}-01"), "%Y-%m-%d").map_err(|_| bad_month())?
        }
        None => today.with_day(1).unwrap_or(today),
    };
    let next = first
        .checked_add_months(chrono::Months::new(1))
        .ok_or_else(bad_month)?;
    let from = first - Duration::days(first.weekday().num_days_from_monday() as i64);
    let last = next - Duration::days(1);
    let to = last + Duration::days(6 - last.weekday().num_days_from_monday() as i64);
    let (f, t) = (from.to_string(), to.to_string());

    // Tests first: a test is also a countdown, and shows once, as a test.
    let sources = [
        (TEST, "date", "test"),
        (DEADLINE, "due", "deadline"),
        (COUNTDOWN, "date", "countdown"),
    ];
    let mut weeks = Vec::new();
    let mut events: Vec<Event> = Vec::new();
    for reach in readable_collections(conn, env, caller, ws)? {
        let c = &reach.coll;
        if c.archived_at.is_some() {
            continue;
        }
        let read = |params: &[(&str, String)]| rows(conn, env, caller, ws, &c.id, params, 1);
        if env.reg.fits(&c.schema_id, WEEK) {
            let found = read(&[
                ("f.start", format!("lte:{t}")),
                ("f.end", format!("gte:{f}")),
                ("limit", ALL.into()),
            ])?;
            weeks.extend(found.into_iter().map(|record| Rec {
                collection: c.id.clone(),
                record,
            }));
        }
        for (iface, field, kind) in sources {
            if !env.reg.fits(&c.schema_id, iface) {
                continue;
            }
            let found = read(&[
                (&format!("f.{field}"), format!("gte:{f}")),
                (&format!("f.{field}"), format!("lte:{t}")),
                ("limit", ALL.into()),
            ])?;
            for record in found {
                if events
                    .iter()
                    .any(|e| id_of(&e.item.record) == id_of(&record))
                {
                    continue;
                }
                let date = record["fields"][field]
                    .as_str()
                    .unwrap_or_default()
                    .to_string();
                events.push(Event {
                    kind,
                    date,
                    item: Rec {
                        collection: c.id.clone(),
                        record,
                    },
                });
            }
        }
    }
    weeks.sort_by(|a, b| {
        a.record["fields"]["start"]
            .as_str()
            .cmp(&b.record["fields"]["start"].as_str())
    });
    events.sort_by(|a, b| a.date.cmp(&b.date));
    let tabs = tables(conn, env, caller, ws)?;
    let limit = [("limit", ALL.to_string())];
    let slots = all(conn, env, caller, ws, &tabs, SLOT, &limit, 1)?;
    let days = plan(&tabs, &weeks, &slots, &events, from, to);
    Ok(Month {
        month: first.format("%Y-%m").to_string(),
        from: f,
        to: t,
        today: today.to_string(),
        weeks,
        events,
        days,
    })
}

/// The hours of each section on each day from `from` to `to`, as «День» counts them: a
/// section's own week if it has weeks, else the shared one.
fn plan(
    t: &Tables,
    weeks: &[Rec],
    slots: &[Rec],
    events: &[Event],
    from: NaiveDate,
    to: NaiveDate,
) -> Vec<Day> {
    let mut sections: Vec<&str> = Vec::new();
    let tests = events.iter().filter(|e| e.kind == "test");
    for s in slots.iter().chain(tests.map(|e| &e.item)) {
        let sec = t.section(s);
        if !sections.contains(&sec) {
            sections.push(sec);
        }
    }
    let mut out = Vec::new();
    let mut d = from;
    while d <= to {
        let date = d.to_string();
        let weekday = WEEKDAYS[d.weekday().num_days_from_monday() as usize];
        let shared = week_of(weeks.iter(), &date);
        let mut plan = Vec::new();
        for &sec in &sections {
            let own = t
                .has_in(WEEK, sec)
                .then(|| week_of(weeks.iter().filter(|w| t.section(w) == sec), &date))
                .flatten();
            let n = own
                .as_ref()
                .or(shared.as_ref())
                .and_then(|w| int(&w.record, "number"));
            let minutes = |r: &Rec| int(&r.record, "minutes").unwrap_or(0) * 60;
            let in_slots: i64 = slots
                .iter()
                .filter(|s| t.section(s) == sec && applies(&s.record, n, weekday))
                .map(minutes)
                .sum();
            let in_tests: i64 = events
                .iter()
                .filter(|e| e.kind == "test" && e.date == date && t.section(&e.item) == sec)
                .map(|e| minutes(&e.item))
                .sum();
            if in_slots + in_tests > 0 {
                plan.push(Hours {
                    section: sec.to_string(),
                    secs: in_slots + in_tests,
                });
            }
        }
        if !plan.is_empty() {
            out.push(Day { date, plan });
        }
        d += Duration::days(1);
    }
    out
}
