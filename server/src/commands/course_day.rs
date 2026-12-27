//! «День» (docs/029, 060): the plan of one day from the tables of the workspace that
//! implement the interfaces of the package `course`, in one group per section — a
//! section is a direction of study with its own topics, day template, tests, sessions
//! and mistakes. Weeks are shared unless a section has its own. It writes nothing.

use std::collections::HashMap;

use chrono::Datelike;
use rusqlite::Connection;
use serde::Serialize;

use super::course_group::{group, sections, week_of, Group, Read};
use super::course_read::{all, id_of, rows, tables, text, Rec, Tables};
use super::course_read::{MISTAKE, PRACTICE, SLOT, TEST, TOPIC, WEEK};
use super::course_time;
use super::course_topics::{count, Counts, Spent};
use super::metrics::tz_of;
use super::today::{bad_day, now_in};
use super::widget_blocks::parse_day;
use super::{Caller, Env};
use crate::error::ApiError;

pub(super) const WEEKDAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
const ALL: &str = "500";
const MAX_REVIEWS: usize = 30;
/// Pages of sessions read at most.
const MAX_PAGES: usize = 20;
/// Exams and other dates ahead shown on top.
const MAX_DATES: usize = 3;

#[derive(Serialize)]
pub struct DayPlan {
    pub day: String,
    pub today: String,
    pub weekday: &'static str,
    /// The shared week of the day.
    pub week: Option<Rec>,
    /// The first day of the plan, when the day is before it.
    pub starts: Option<String>,
    pub groups: Vec<Group>,
    pub counts: Counts,
    /// Seconds spent by topic ID, for the topics shown.
    pub spent: HashMap<String, Spent>,
    pub planned: i64,
    pub done: i64,
    /// The nearest exams and other dates from the day on, tests of the plan left out.
    pub dates: Vec<Rec>,
}

/// What one request reads with: the caller, the workspace and its course tables.
struct Ctx<'a> {
    conn: &'a Connection,
    env: &'a Env,
    caller: &'a Caller,
    ws: &'a str,
    t: Tables,
}

impl Ctx<'_> {
    fn all(
        &self,
        iface: &str,
        params: &[(&str, String)],
        pages: usize,
    ) -> Result<Vec<Rec>, ApiError> {
        all(
            self.conn,
            self.env,
            self.caller,
            self.ws,
            &self.t,
            iface,
            params,
            pages,
        )
    }
}

fn limit() -> (&'static str, String) {
    ("limit", ALL.to_string())
}

/// `GET /course/day?day=YYYY-MM-DD`; without `day`, the member's today.
pub fn day(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    params: &[(String, String)],
) -> Result<DayPlan, ApiError> {
    let today = now_in(caller).date_naive();
    let day = match params.iter().find(|(k, _)| k == "day") {
        Some((_, v)) => parse_day(v).ok_or_else(bad_day)?,
        None => today,
    };
    if let Some((k, _)) = params.iter().find(|(k, _)| k != "day") {
        return Err(ApiError::bad_request("unknown_parameter", "unknown query parameter").field(k));
    }
    let t = tables(conn, env, caller, ws)?;
    let cx = Ctx {
        conn,
        env,
        caller,
        ws,
        t,
    };
    let d = day.to_string();
    let mut weeks = cx.all(WEEK, &[limit()], 1)?;
    weeks.sort_by(|a, b| text(&a.record, "start").cmp(&text(&b.record, "start")));
    let sessions = cx.all(
        PRACTICE,
        &[("fields", course_time::FIELDS.into()), limit()],
        MAX_PAGES,
    )?;
    let mut rd = Read {
        topics: cx.all(TOPIC, &[limit()], 1)?,
        slots: cx.all(SLOT, &[limit()], 1)?,
        tests: cx.all(TEST, &[("f.date", format!("eq:{d}")), limit()], 1)?,
        reviews: reviews(&cx, &d)?,
        time: course_time::count(&sessions, day, tz_of(caller)),
        weeks,
    };
    let starts = rd
        .weeks
        .first()
        .and_then(|w| text(&w.record, "start"))
        .filter(|s| *s > d.as_str())
        .map(str::to_string);
    let week = week_of(rd.weeks.iter(), &d);
    let weekday = WEEKDAYS[day.weekday().num_days_from_monday() as usize];

    let mut out = DayPlan {
        day: d.clone(),
        today: today.to_string(),
        weekday,
        week: week.clone(),
        starts,
        groups: Vec::new(),
        counts: count(&rd.topics),
        spent: HashMap::new(),
        planned: 0,
        done: 0,
        dates: dates(&cx, &d)?,
    };
    for sec in sections(&cx.t, &rd) {
        let g = group(&cx.t, &mut rd, &sec, week.as_ref(), &d, weekday);
        if g.slots.is_empty()
            && g.tests.is_empty()
            && g.reviews.is_empty()
            && g.over.is_empty()
            && g.behind.is_empty()
        {
            continue;
        }
        out.planned += g.planned;
        out.done += g.done;
        out.groups.push(g);
    }
    let shown = out
        .groups
        .iter()
        .flat_map(|g| {
            g.slots
                .iter()
                .flat_map(|s| [&s.topic, &s.next])
                .flatten()
                .chain(&g.over)
                .chain(&g.behind)
        })
        .map(|tp| id_of(&tp.record).to_string())
        .collect::<Vec<_>>();
    for id in shown {
        let s = rd.time.spent.get(&id).copied().unwrap_or_default();
        out.spent.insert(id, s);
    }
    Ok(out)
}

fn dates(cx: &Ctx, d: &str) -> Result<Vec<Rec>, ApiError> {
    let params = [
        ("f.date", format!("gte:{d}")),
        ("sort", "date".into()),
        ("limit", MAX_DATES.to_string()),
    ];
    let mut out = Vec::new();
    for coll in &cx.t.dates {
        let found = rows(cx.conn, cx.env, cx.caller, cx.ws, coll, &params, 1)?;
        out.extend(found.into_iter().map(|record| Rec {
            collection: coll.clone(),
            record,
        }));
    }
    out.sort_by(|a, b| text(&a.record, "date").cmp(&text(&b.record, "date")));
    out.truncate(MAX_DATES);
    Ok(out)
}

/// Mistakes due on the day or before, not closed; a mistake never reviewed is due the
/// day after it was made. Closed ones are left out by the query, so they take no place
/// under the limit.
fn reviews(cx: &Ctx, d: &str) -> Result<Vec<Rec>, ApiError> {
    let open = ("f.fixed", "ne:true".to_string());
    let max = ("limit", MAX_REVIEWS.to_string());
    let mut due = cx.all(
        MISTAKE,
        &[
            ("f.next_review", format!("lte:{d}")),
            ("sort", "next_review".into()),
            open.clone(),
            max.clone(),
        ],
        1,
    )?;
    let fresh = cx.all(
        MISTAKE,
        &[
            ("f.next_review", "empty".into()),
            ("f.day", format!("lt:{d}")),
            ("sort", "day".into()),
            open,
            max,
        ],
        1,
    )?;
    due.extend(fresh);
    due.truncate(MAX_REVIEWS);
    Ok(due)
}
