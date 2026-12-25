//! «План дня» (docs/029): the plan of one day from the tables of the workspace that
//! implement the interfaces of the package `course`. The week of the day picks the slots
//! of the day template; each slot gets the next topic of its track. It writes nothing.

use std::collections::HashMap;

use chrono::{DateTime, Datelike, NaiveDate};
use chrono_tz::Tz;
use rusqlite::Connection;
use serde::Serialize;

use super::course_read::{all, id_of, int, tables, text, Rec, Tables};
use super::course_read::{MISTAKE, PRACTICE, SLOT, TEST, TOPIC, WEEK};
use super::course_topics::{count, debts, pick, pick_codes, Counts, Spent};
use super::metrics::tz_of;
use super::today::{bad_day, now_in};
use super::widget_blocks::parse_day;
use super::{Caller, Env};
use crate::error::ApiError;

const WEEKDAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
const ALL: &str = "500";
const MAX_REVIEWS: usize = 30;
/// Pages of sessions read at most.
const MAX_PAGES: usize = 20;

/// Seconds spent on the day by topic ID.
type TodayBy = HashMap<String, i64>;

#[derive(Serialize)]
pub struct Slot {
    #[serde(flatten)]
    pub slot: Rec,
    pub topic: Option<Rec>,
    /// The topic after it in the track, or the first one of a later week.
    pub next: Option<Rec>,
    /// Seconds spent today on the slot's topic.
    pub done_today: i64,
}

#[derive(Serialize)]
pub struct DayPlan {
    pub day: String,
    pub today: String,
    pub weekday: &'static str,
    pub week: Option<Rec>,
    /// The first day of the plan, when the day is before it.
    pub starts: Option<String>,
    pub slots: Vec<Slot>,
    pub tests: Vec<Rec>,
    pub reviews: Vec<Rec>,
    /// Topics not closed whose hours are spent.
    pub over: Vec<Rec>,
    /// Topics not closed whose last week has passed.
    pub behind: Vec<Rec>,
    pub counts: Counts,
    /// Seconds spent by topic ID, for the topics shown.
    pub spent: HashMap<String, Spent>,
    /// The table a stopwatch on a topic writes its session to.
    pub sessions: Option<String>,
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
    let week = weeks
        .iter()
        .find(|w| {
            text(&w.record, "start").is_some_and(|s| s <= d.as_str())
                && text(&w.record, "end").is_some_and(|e| e >= d.as_str())
        })
        .cloned();
    let starts = weeks
        .first()
        .and_then(|w| text(&w.record, "start"))
        .filter(|s| *s > d.as_str())
        .map(str::to_string);
    let number = week.as_ref().and_then(|w| int(&w.record, "number"));
    let weekday = WEEKDAYS[day.weekday().num_days_from_monday() as usize];

    let topics = cx.all(TOPIC, &[limit()], 1)?;
    let (spent, today_by) = time_spent(&cx, day, tz_of(caller))?;

    let mut out = DayPlan {
        day: d.clone(),
        today: today.to_string(),
        weekday,
        week,
        starts,
        slots: Vec::new(),
        tests: Vec::new(),
        reviews: Vec::new(),
        over: Vec::new(),
        behind: Vec::new(),
        counts: count(&topics),
        spent: HashMap::new(),
        sessions: cx.t.sessions.clone(),
    };
    if let Some(n) = number {
        out.slots = slots(&cx, &topics, &today_by, n, weekday)?;
        let late = debts(&topics, &spent, n);
        out.over = late.over;
        out.behind = late.behind;
    }
    out.tests = cx.all(TEST, &[("f.date", format!("eq:{d}")), limit()], 1)?;
    out.reviews = reviews(&cx, &d)?;

    let shown = out
        .slots
        .iter()
        .flat_map(|s| [&s.topic, &s.next])
        .flatten()
        .chain(&out.over)
        .chain(&out.behind)
        .map(|tp| id_of(&tp.record).to_string())
        .collect::<Vec<_>>();
    for id in shown {
        let s = spent.get(&id).copied().unwrap_or_default();
        out.spent.insert(id, s);
    }
    Ok(out)
}

/// Seconds by topic: in all, and on the day only.
fn time_spent(
    cx: &Ctx,
    day: NaiveDate,
    tz: Tz,
) -> Result<(HashMap<String, Spent>, TodayBy), ApiError> {
    let params = [
        ("f.topic_ref", "notempty".into()),
        ("fields", "topic_ref,kind,start,duration".into()),
        limit(),
    ];
    let mut spent: HashMap<String, Spent> = HashMap::new();
    let mut today_by = TodayBy::new();
    for s in cx.all(PRACTICE, &params, MAX_PAGES)? {
        let r = &s.record;
        let (Some(topic), Some(secs)) = (text(r, "topic_ref"), int(r, "duration")) else {
            continue;
        };
        let e = spent.entry(topic.to_string()).or_default();
        e.total += secs;
        if text(r, "kind") == Some("video") {
            e.video += secs;
        }
        if text(r, "start").and_then(|st| day_of(st, tz)) == Some(day) {
            *today_by.entry(topic.to_string()).or_default() += secs;
        }
    }
    Ok((spent, today_by))
}

fn day_of(start: &str, tz: Tz) -> Option<NaiveDate> {
    DateTime::parse_from_rfc3339(start)
        .ok()
        .map(|t| t.with_timezone(&tz).date_naive())
}

/// Slots of week `n` on `weekday`, in order, each with its topic.
fn slots(
    cx: &Ctx,
    topics: &[Rec],
    today_by: &TodayBy,
    n: i64,
    weekday: &str,
) -> Result<Vec<Slot>, ApiError> {
    let mut found = cx.all(SLOT, &[limit()], 1)?;
    found.retain(|s| {
        let r = &s.record;
        int(r, "from_week").is_some_and(|f| f <= n)
            && int(r, "to_week").is_some_and(|to| to >= n)
            && r["fields"]["days"]
                .as_array()
                .is_some_and(|ds| ds.iter().any(|x| x.as_str() == Some(weekday)))
    });
    found.sort_by_key(|s| int(&s.record, "order").unwrap_or(i64::MAX));
    Ok(found
        .into_iter()
        .map(|s| {
            let codes: Vec<&str> = text(&s.record, "codes")
                .map(|c| {
                    c.split(',')
                        .map(str::trim)
                        .filter(|x| !x.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            let (topic, next) = if codes.is_empty() {
                pick(topics, text(&s.record, "track"), n)
            } else {
                pick_codes(topics, &codes)
            };
            let done_today = topic
                .as_ref()
                .and_then(|tp| today_by.get(id_of(&tp.record)))
                .copied()
                .unwrap_or(0);
            Slot {
                slot: s,
                topic,
                next,
                done_today,
            }
        })
        .collect())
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
