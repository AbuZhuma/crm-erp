//! «Календарь плана» (docs/060, 083): one month of the plan as a calendar — the weeks
//! that touch it, the lessons on their dates, the tests of the plan, deadlines and
//! countdowns of the workspace, each record once — and the hours of each direction on
//! each day: its lessons and tests. What it shows comes from its sources, the tables
//! with a date of these interfaces, listed in the answer; the block may turn some off.
//! Read through the list API, so rights hold as everywhere.

use chrono::{Datelike, Duration, NaiveDate};
use rusqlite::Connection;
use serde::Serialize;

use super::course_read::WEEK;
use super::course_read::{code_in, id_of, int, rows, tables, Rec, Tables, DATE, TEST, TOPIC};
use super::course_topics::hours_secs;
use super::read::readable_collections;
use super::today::{now_in, COUNTDOWN, DEADLINE};
use super::{Caller, Env};
use crate::error::ApiError;
use crate::fields::I18n;

const ALL: &str = "500";

/// A table the calendar takes dates from, and the field it reads.
#[derive(Serialize)]
pub struct Source {
    pub collection: String,
    pub name: String,
    pub section: String,
    pub field: String,
    pub field_title: I18n,
    pub kind: &'static str,
    /// Turned off by the block.
    pub off: bool,
}

#[derive(Serialize)]
pub struct Event {
    /// `lesson`, `test`, `deadline` or `countdown`.
    pub kind: &'static str,
    pub date: String,
    #[serde(flatten)]
    pub item: Rec,
}

/// Seconds one section plans on a day: its lessons and its tests.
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
    pub sources: Vec<Source>,
}

fn bad_month() -> ApiError {
    ApiError::bad_request("invalid_month", "a month like 2027-01").field("month")
}

/// `GET /course/calendar?month=YYYY-MM&off=ID,ID`; without `month`, the member's current
/// one; `off`: tables whose dates are not shown.
pub fn month(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    params: &[(String, String)],
) -> Result<Month, ApiError> {
    let today = now_in(caller).date_naive();
    if let Some((k, _)) = params.iter().find(|(k, _)| k != "month" && k != "off") {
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

    let off: Vec<&str> = params
        .iter()
        .filter(|(k, _)| k == "off")
        .flat_map(|(_, v)| v.split(','))
        .collect();
    // Lessons and tests first: a test is also a countdown, and shows once, as a test.
    let kinds = [
        (TOPIC, DATE, "lesson"),
        (TEST, "date", "test"),
        (DEADLINE, "due", "deadline"),
        (COUNTDOWN, "date", "countdown"),
    ];
    let mut weeks = Vec::new();
    let mut events: Vec<Event> = Vec::new();
    let mut sources = Vec::new();
    for reach in readable_collections(conn, env, caller, ws)? {
        let c = &reach.coll;
        if c.archived_at.is_some() {
            continue;
        }
        let read = |params: &[(&str, String)]| rows(conn, env, caller, ws, &c.id, params, 1);
        if env.reg.fits_collection(c, WEEK) {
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
        for (iface, need, kind) in kinds {
            if !env.reg.fits_collection(c, iface) {
                continue;
            }
            let field = code_in(env, c, need);
            let shown = !off.contains(&c.id.as_str());
            if !sources.iter().any(|x: &Source| x.collection == c.id) {
                sources.push(source(env, c, &field, kind, !shown));
            }
            if !shown {
                break;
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
                let date = record["fields"][&field]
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
    let days = plan(&tabs, &events, from, to);
    Ok(Month {
        month: first.format("%Y-%m").to_string(),
        from: f,
        to: t,
        today: today.to_string(),
        weeks,
        events,
        days,
        sources,
    })
}

fn source(
    env: &Env,
    c: &crate::db::collections::Collection,
    field: &str,
    kind: &'static str,
    off: bool,
) -> Source {
    let title = crate::packages::own::schema_of(&env.reg, c)
        .and_then(|s| s.field(field).map(|f| f.def.title.clone()));
    let field_title = I18n {
        ru: title.as_ref().map_or(field, |t| t.get("ru")).to_string(),
        en: title.as_ref().map_or(field, |t| t.get("en")).to_string(),
    };
    Source {
        collection: c.id.clone(),
        name: c.name.clone(),
        section: c.section_id.clone(),
        field: field.to_string(),
        field_title,
        kind,
        off,
    }
}

/// The hours of each section on each day from `from` to `to`: its lessons and tests.
fn plan(t: &Tables, events: &[Event], from: NaiveDate, to: NaiveDate) -> Vec<Day> {
    let mut out: Vec<Day> = Vec::new();
    let mut d = from;
    while d <= to {
        let date = d.to_string();
        let mut plan: Vec<Hours> = Vec::new();
        for e in events.iter().filter(|e| e.date == date) {
            let secs = match e.kind {
                "lesson" => hours_secs(&e.item),
                "test" => int(&e.item.record, "minutes").unwrap_or(0) * 60,
                _ => continue,
            };
            let sec = t.section(&e.item);
            match plan.iter_mut().find(|h| h.section == sec) {
                Some(h) => h.secs += secs,
                None => plan.push(Hours {
                    section: sec.to_string(),
                    secs,
                }),
            }
        }
        plan.retain(|h| h.secs > 0);
        if !plan.is_empty() {
            out.push(Day { date, plan });
        }
        d += Duration::days(1);
    }
    out
}
