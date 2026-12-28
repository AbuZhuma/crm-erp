//! One group of «День» (docs/060, 083): what one section — a direction of study — has on
//! the day: its lessons, those not done in time, its tests and mistakes to review; and the
//! seconds planned and done.

use serde::Serialize;

use super::course_read::{id_of, int, text, Rec, Tables};
use super::course_time::{SessionRef, Time};
use super::course_topics::{done, hours_secs, late, of_day};

const DONE: &str = "done";

/// A lesson: its topic, whether it is done, the time spent on it on the day.
#[derive(Serialize)]
pub struct Lesson {
    #[serde(flatten)]
    pub topic: Rec,
    pub closed: bool,
    pub planned: i64,
    pub done: i64,
    pub sessions: Vec<SessionRef>,
}

/// What one section has on the day.
#[derive(Serialize)]
pub struct Group {
    pub section: String,
    pub lessons: Vec<Lesson>,
    /// Lessons of days before not done, on today only.
    pub late: Vec<Lesson>,
    pub tests: Vec<Rec>,
    pub reviews: Vec<Rec>,
    /// The table the stopwatch writes a session of this section to.
    pub sessions: Option<String>,
    /// Seconds planned on the day (lessons and tests) and done of them.
    pub planned: i64,
    pub done: i64,
}

/// Everything of the day, read once and then split by section.
pub(super) struct Read {
    pub weeks: Vec<Rec>,
    pub topics: Vec<Rec>,
    pub tests: Vec<Rec>,
    pub reviews: Vec<Rec>,
    pub time: Time,
}

pub(super) fn week_of<'a>(mut weeks: impl Iterator<Item = &'a Rec>, d: &str) -> Option<Rec> {
    weeks
        .find(|w| {
            text(&w.record, "start").is_some_and(|s| s <= d)
                && text(&w.record, "end").is_some_and(|e| e >= d)
        })
        .cloned()
}

/// Sections with anything of the plan, in the order of their tables.
pub(super) fn sections(t: &Tables, rd: &Read) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for r in rd.topics.iter().chain(&rd.tests).chain(&rd.reviews) {
        let s = t.section(r);
        if !out.iter().any(|x| x == s) {
            out.push(s.to_string());
        }
    }
    out
}

fn lesson(t: &Tables, topic: Rec, time: &Time) -> Lesson {
    let spent = time
        .by_topic
        .get(id_of(&topic.record))
        .cloned()
        .unwrap_or_default();
    Lesson {
        closed: done(t, &topic),
        planned: hours_secs(&topic),
        done: spent.secs,
        sessions: spent.sessions,
        topic,
    }
}

/// The group of section `sec` on day `d`; `today` adds the lessons not done in time.
pub(super) fn group(t: &Tables, rd: &Read, sec: &str, d: &str, today: bool) -> Group {
    let mine = |list: &[Rec]| {
        list.iter()
            .filter(|r| t.section(r) == sec)
            .cloned()
            .collect::<Vec<_>>()
    };
    let topics = mine(&rd.topics);
    let lessons: Vec<Lesson> = of_day(t, &topics, d)
        .into_iter()
        .map(|tp| lesson(t, tp, &rd.time))
        .collect();
    let late = if today {
        late(t, &topics, d)
            .into_iter()
            .map(|tp| lesson(t, tp, &rd.time))
            .collect()
    } else {
        Vec::new()
    };
    let mut g = Group {
        section: sec.to_string(),
        lessons,
        late,
        tests: mine(&rd.tests),
        reviews: mine(&rd.reviews),
        sessions: t
            .sessions_in
            .get(sec)
            .cloned()
            .or_else(|| t.sessions.clone()),
        planned: 0,
        done: 0,
    };
    for l in &g.lessons {
        g.planned += l.planned;
        g.done += if l.closed {
            l.planned
        } else {
            l.done.min(l.planned)
        };
    }
    // A test counts in the day's time only where its table says when it is done.
    for tst in g
        .tests
        .iter()
        .filter(|x| x.record["fields"].get("status").is_some())
    {
        let planned = int(&tst.record, "minutes").unwrap_or(0) * 60;
        g.planned += planned;
        if text(&tst.record, "status") == Some(DONE) {
            g.done += planned;
        }
    }
    g
}
