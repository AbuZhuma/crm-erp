//! Plan and fact of duties (docs/027): over a range of days, each day a task of «Сегодня»
//! repeats on is one duty; it is done when its report of that day says so. Days before
//! the task was made and days after today are no plan; today's duties not done yet are
//! no misses. Read through the list API, so rights hold as everywhere.

use std::collections::{BTreeMap, HashSet};

use chrono::{DateTime, Days, NaiveDate};
use rusqlite::Connection;
use serde::Serialize;
use serde_json::Value as Json;

use super::list;
use super::read::readable_collections;
use super::today::{bad_day, now_in, REPORT, TASK};
use super::widget_blocks::parse_day;
use super::{Caller, Env};
use crate::error::ApiError;
use crate::fields::Repeat;
use crate::metrics::buckets::MAX_POINTS;

/// Misses listed at most, the latest first.
const MAX_MISSED: usize = 50;
/// Pages of reports read at most from one table.
const MAX_PAGES: usize = 40;

#[derive(Serialize, Default, Clone, Copy)]
pub struct Count {
    pub planned: u32,
    pub done: u32,
}

#[derive(Serialize)]
pub struct Group {
    /// The value of the task's field `by` (a direction), none for tasks without one.
    pub key: Option<String>,
    /// A table of tasks with that field, to name the option.
    pub collection: String,
    #[serde(flatten)]
    pub count: Count,
}

#[derive(Serialize)]
pub struct DayCount {
    pub day: String,
    #[serde(flatten)]
    pub count: Count,
}

#[derive(Serialize)]
pub struct Missed {
    pub collection: String,
    pub task: String,
    pub title: String,
    pub day: String,
}

#[derive(Serialize)]
pub struct Plan {
    pub from: String,
    pub to: String,
    pub today: String,
    #[serde(flatten)]
    pub total: Count,
    /// Duties of the past not done.
    pub missed_count: u32,
    /// Today's duties not done yet.
    pub pending: u32,
    pub by: String,
    pub groups: Vec<Group>,
    pub days: Vec<DayCount>,
    pub missed: Vec<Missed>,
}

struct Task {
    collection: String,
    id: String,
    title: String,
    key: Option<String>,
    repeat: Repeat,
    since: NaiveDate,
}

fn page_params(extra: &[(&str, String)]) -> Vec<(String, String)> {
    extra
        .iter()
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect()
}

/// Every record of a table the filter finds, page after page; none when the member may
/// not read a field it filters by.
fn all_rows(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    coll: &str,
    filter: &[(&str, String)],
) -> Result<Vec<Json>, ApiError> {
    let mut out = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let mut p = page_params(filter);
        p.push(("limit".into(), list::PAGE_MAX.to_string()));
        if let Some(c) = &cursor {
            p.push(("cursor".into(), c.clone()));
        }
        let page = match list::records(conn, env, caller, ws, coll, &p) {
            Ok(page) => page,
            Err(e) if e.code == "unknown_field" || e.code == "no_permission" => break,
            Err(e) => return Err(e),
        };
        out.extend(page.items);
        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    Ok(out)
}

/// `GET /today/plan?from&to&by`: by default this week and the field `direction`.
pub fn plan(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    params: &[(String, String)],
) -> Result<Plan, ApiError> {
    let now = now_in(caller);
    let today = now.date_naive();
    let tz = now.timezone();
    let (mut from, mut to) =
        crate::metrics::buckets::current(crate::metrics::def::Period::Week, today);
    let mut by = "direction".to_string();
    for (k, v) in params {
        match k.as_str() {
            "from" => from = parse_day(v).ok_or_else(|| bad_day().field("from"))?,
            "to" => to = parse_day(v).ok_or_else(|| bad_day().field("to"))?,
            "by" => by = v.clone(),
            _ => {
                return Err(
                    ApiError::bad_request("unknown_parameter", "unknown query parameter").field(k),
                )
            }
        }
    }
    let span = (to - from).num_days();
    if span < 0 || span >= i64::try_from(MAX_POINTS).unwrap_or(400) {
        return Err(ApiError::bad_request(
            "invalid_range",
            format!("from before to, at most {MAX_POINTS} days"),
        ));
    }
    let mut tasks = Vec::new();
    let mut done: HashSet<(String, String)> = HashSet::new();
    let last = to.min(today);
    for reach in readable_collections(conn, env, caller, ws)? {
        let c = &reach.coll;
        if c.archived_at.is_some() {
            continue;
        }
        if env.reg.fits_collection(c, TASK) {
            for r in all_rows(
                conn,
                env,
                caller,
                ws,
                &c.id,
                &[("f.repeat", "notempty".into())],
            )? {
                let f = &r["fields"];
                let Some(repeat) = f["repeat"].as_str().and_then(Repeat::parse) else {
                    continue;
                };
                let since = r["created_at"]
                    .as_str()
                    .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                    .map_or(from, |t| t.with_timezone(&tz).date_naive());
                tasks.push(Task {
                    collection: c.id.clone(),
                    id: r["id"].as_str().unwrap_or_default().to_string(),
                    title: f["title"].as_str().unwrap_or_default().to_string(),
                    key: f[by.as_str()].as_str().map(str::to_string),
                    repeat,
                    since,
                });
            }
        }
        if env.reg.fits_collection(c, REPORT) && from <= last {
            let filter = [
                ("f.day", format!("gte:{from}")),
                ("f.day", format!("lte:{last}")),
                ("f.done", "eq:true".into()),
            ];
            for r in all_rows(conn, env, caller, ws, &c.id, &filter)? {
                let f = &r["fields"];
                if let (Some(task), Some(day)) = (f["task"].as_str(), f["day"].as_str()) {
                    done.insert((task.to_string(), day.to_string()));
                }
            }
        }
    }
    Ok(count(&tasks, &done, from, to, today, by))
}

fn count(
    tasks: &[Task],
    done: &HashSet<(String, String)>,
    from: NaiveDate,
    to: NaiveDate,
    today: NaiveDate,
    by: String,
) -> Plan {
    let mut total = Count::default();
    let mut groups: BTreeMap<Option<String>, (String, Count)> = BTreeMap::new();
    let mut days: Vec<DayCount> = Vec::new();
    let mut missed = Vec::new();
    let (mut missed_count, mut pending) = (0, 0);
    let mut day = from;
    while day <= to {
        let d = day.to_string();
        let mut here = Count::default();
        for t in tasks
            .iter()
            .filter(|t| day >= t.since && day <= today && t.repeat.occurs(day))
        {
            let is_done = done.contains(&(t.id.clone(), d.clone()));
            here.planned += 1;
            here.done += u32::from(is_done);
            let g = groups
                .entry(t.key.clone())
                .or_insert_with(|| (t.collection.clone(), Count::default()));
            g.1.planned += 1;
            g.1.done += u32::from(is_done);
            match (is_done, day < today) {
                (true, _) => {}
                (false, true) => {
                    missed_count += 1;
                    missed.push(Missed {
                        collection: t.collection.clone(),
                        task: t.id.clone(),
                        title: t.title.clone(),
                        day: d.clone(),
                    });
                }
                (false, false) => pending += 1,
            }
        }
        total.planned += here.planned;
        total.done += here.done;
        days.push(DayCount {
            day: d,
            count: here,
        });
        day = day + Days::new(1);
    }
    missed.sort_by(|a, b| b.day.cmp(&a.day).then(a.title.cmp(&b.title)));
    missed.truncate(MAX_MISSED);
    Plan {
        from: from.to_string(),
        to: to.to_string(),
        today: today.to_string(),
        total,
        missed_count,
        pending,
        by,
        groups: groups
            .into_iter()
            .map(|(key, (collection, count))| Group {
                key,
                collection,
                count,
            })
            .collect(),
        days,
        missed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn task(id: &str, repeat: &str, since: &str, key: &str) -> Task {
        Task {
            collection: "c".into(),
            id: id.into(),
            title: id.to_uppercase(),
            key: Some(key.into()),
            repeat: Repeat::parse(repeat).unwrap(),
            since: d(since),
        }
    }

    #[test]
    fn duties_across_a_year_count_from_the_tasks_birth_up_to_today() {
        // A daily task made on 30.12 and a Sunday one made long before; today is 2.1.
        let tasks = [
            task("daily", "day", "2026-12-30", "ort"),
            task("mock", "week:7", "2026-01-01", "ort"),
        ];
        let done: HashSet<(String, String)> = [("daily", "2026-12-30"), ("mock", "2026-12-27")]
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        let p = count(
            &tasks,
            &done,
            d("2026-12-26"),
            d("2027-01-08"),
            d("2027-01-02"),
            "direction".into(),
        );
        // daily: 30, 31, 1, 2 (4); mock: Sunday 27.12 (1). Days after today are no plan.
        assert_eq!((p.total.planned, p.total.done), (5, 2));
        assert_eq!(p.pending, 1);
        assert_eq!(p.missed_count, 2);
        assert_eq!(p.missed[0].day, "2027-01-01");
        assert_eq!(p.missed[1].day, "2026-12-31");
        assert_eq!(p.days.len(), 14);
        assert_eq!(p.groups[0].count.planned, 5);
    }
}
