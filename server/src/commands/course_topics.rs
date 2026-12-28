//! Lessons of a day and those not done in time (docs/029, 083): a track item is a lesson
//! on its date and done once it has the date it was done on.

use serde::Serialize;

use super::course_read::{text, Rec, Tables, CLOSED, CLOSED_ON, DATE, RESERVE};

const MAX_LATE: usize = 20;

/// Time spent on a topic, in seconds.
#[derive(Serialize, Default, Clone, Copy)]
pub struct Spent {
    pub total: i64,
    pub video: i64,
}

#[derive(Serialize, Default)]
pub struct Counts {
    /// Topics of the plan, reserve left out.
    pub all: u32,
    pub closed: u32,
}

/// Hours of a decimal field ("2.5") in seconds.
pub fn hours_secs(r: &Rec) -> i64 {
    text(&r.record, "hours")
        .and_then(|h| h.parse::<f64>().ok())
        .map_or(0, |h| (h * 3600.0).round() as i64)
}

/// Done: it has the date it was done on; a table without that date says so by status.
pub(super) fn done(t: &Tables, r: &Rec) -> bool {
    t.text(r, CLOSED_ON).is_some() || text(&r.record, "status") == Some(CLOSED)
}

/// In reserve: no date, or the status says so.
fn reserve(t: &Tables, r: &Rec) -> bool {
    text(&r.record, "status") == Some(RESERVE) || (t.text(r, DATE).is_none() && !done(t, r))
}

pub(super) fn count(t: &Tables, topics: &[Rec]) -> Counts {
    let mut c = Counts::default();
    for tp in topics.iter().filter(|tp| !reserve(t, tp)) {
        c.all += 1;
        if done(t, tp) {
            c.closed += 1;
        }
    }
    c
}

/// The lessons of day `d`: those dated on it and those done on it, by order.
pub(super) fn of_day(t: &Tables, topics: &[Rec], d: &str) -> Vec<Rec> {
    let mut out: Vec<Rec> = topics
        .iter()
        .filter(|tp| t.text(tp, DATE) == Some(d) || t.text(tp, CLOSED_ON) == Some(d))
        .cloned()
        .collect();
    out.sort_by_key(|tp| order(t, tp));
    out
}

/// Lessons not done whose date is before `d`, the earliest first.
pub(super) fn late(t: &Tables, topics: &[Rec], d: &str) -> Vec<Rec> {
    let mut out: Vec<Rec> = topics
        .iter()
        .filter(|tp| !done(t, tp) && t.text(tp, DATE).is_some_and(|x| x < d))
        .cloned()
        .collect();
    out.sort_by_key(|tp| order(t, tp));
    out.truncate(MAX_LATE);
    out
}

fn order(t: &Tables, r: &Rec) -> (String, String, i64) {
    (
        t.text(r, DATE).unwrap_or_default().to_string(),
        text(&r.record, "track").unwrap_or_default().to_string(),
        r.record["fields"]["order"].as_i64().unwrap_or(i64::MAX),
    )
}
