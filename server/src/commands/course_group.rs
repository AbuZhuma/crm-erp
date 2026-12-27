//! One group of «День» (docs/060): what one section — a direction of study — has on the
//! day: its slots with the next topic of its own tracks, the time spent on each, its
//! tests, mistakes to review and debts; and planned and done seconds.

use serde::Serialize;
use serde_json::Value as Json;

use super::course_read::{id_of, int, text, Rec, Tables};
use super::course_read::{TOPIC, WEEK};
use super::course_time::{SessionRef, Time};
use super::course_topics::{debts, pick, pick_codes};

const DONE: &str = "done";

#[derive(Serialize)]
pub struct Slot {
    #[serde(flatten)]
    pub slot: Rec,
    pub topic: Option<Rec>,
    /// The topic after it in the track, or the first one of a later week.
    pub next: Option<Rec>,
    /// Seconds spent on the day on the slot, and the sessions counted.
    pub done: i64,
    pub sessions: Vec<SessionRef>,
}

/// What one section has on the day.
#[derive(Serialize)]
pub struct Group {
    pub section: String,
    /// The section's own week, when it has weeks of its own.
    pub week: Option<Rec>,
    pub slots: Vec<Slot>,
    pub tests: Vec<Rec>,
    pub reviews: Vec<Rec>,
    /// Topics not closed whose hours are spent, and those whose last week has passed.
    pub over: Vec<Rec>,
    pub behind: Vec<Rec>,
    /// The table a mark or the stopwatch writes a session of this section to.
    pub sessions: Option<String>,
    /// Seconds planned on the day (slots and tests) and done of them.
    pub planned: i64,
    pub done: i64,
}

/// Everything of the day, read once and then split by section.
pub(super) struct Read {
    pub weeks: Vec<Rec>,
    pub topics: Vec<Rec>,
    pub slots: Vec<Rec>,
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
    for r in rd
        .slots
        .iter()
        .chain(&rd.tests)
        .chain(&rd.reviews)
        .chain(&rd.topics)
    {
        let s = t.section(r);
        if !out.iter().any(|x| x == s) {
            out.push(s.to_string());
        }
    }
    out
}

pub(super) fn group(
    t: &Tables,
    rd: &mut Read,
    sec: &str,
    shared: Option<&Rec>,
    d: &str,
    weekday: &str,
) -> Group {
    let mine = |list: &[Rec]| {
        list.iter()
            .filter(|r| t.section(r) == sec)
            .cloned()
            .collect::<Vec<_>>()
    };
    let own_week = t
        .has_in(WEEK, sec)
        .then(|| week_of(rd.weeks.iter().filter(|w| t.section(w) == sec), d))
        .flatten();
    let n = own_week
        .as_ref()
        .or(shared)
        .and_then(|w| int(&w.record, "number"));
    let own_topics = t.has_in(TOPIC, sec);
    let topics = if own_topics {
        mine(&rd.topics)
    } else {
        rd.topics.clone()
    };
    let mut found: Vec<Rec> = rd
        .slots
        .iter()
        .filter(|s| t.section(s) == sec && applies(&s.record, n, weekday))
        .cloned()
        .collect();
    found.sort_by_key(|s| int(&s.record, "order").unwrap_or(i64::MAX));
    let slots: Vec<Slot> = found
        .into_iter()
        .map(|s| slot(s, &topics, n, &mut rd.time))
        .collect();
    let tests = mine(&rd.tests);
    let mut g = Group {
        section: sec.to_string(),
        week: own_week,
        planned: 0,
        done: 0,
        slots,
        reviews: mine(&rd.reviews),
        over: Vec::new(),
        behind: Vec::new(),
        sessions: t
            .sessions_in
            .get(sec)
            .cloned()
            .or_else(|| t.sessions.clone()),
        tests,
    };
    for s in &g.slots {
        let planned = int(&s.slot.record, "minutes").unwrap_or(0) * 60;
        g.planned += planned;
        g.done += s.done.min(planned);
    }
    for tst in &g.tests {
        let planned = int(&tst.record, "minutes").unwrap_or(0) * 60;
        g.planned += planned;
        if text(&tst.record, "status") == Some(DONE) {
            g.done += planned;
        }
    }
    if let (Some(n), true) = (n, own_topics) {
        let late = debts(&topics, &rd.time.spent, n);
        g.over = late.over;
        g.behind = late.behind;
    }
    g
}

/// A slot is on the day when its weeks (if it names any) hold week `n` and its days (if
/// any) hold the weekday: a slot without weeks goes every week.
pub(super) fn applies(r: &Json, n: Option<i64>, weekday: &str) -> bool {
    let weeks = match (int(r, "from_week"), int(r, "to_week")) {
        (None, None) => true,
        (from, to) => n.is_some_and(|n| from.is_none_or(|f| f <= n) && to.is_none_or(|e| e >= n)),
    };
    let days = match r["fields"]["days"].as_array() {
        Some(ds) if !ds.is_empty() => ds.iter().any(|x| x.as_str() == Some(weekday)),
        _ => true,
    };
    weeks && days
}

fn slot(s: Rec, topics: &[Rec], n: Option<i64>, time: &mut Time) -> Slot {
    let codes: Vec<&str> = text(&s.record, "codes")
        .map(|c| {
            c.split(',')
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let (topic, next) = if codes.is_empty() {
        pick(topics, text(&s.record, "track"), n.unwrap_or(i64::MAX))
    } else {
        pick_codes(topics, &codes)
    };
    let spent = time.of_slot(id_of(&s.record), topic.as_ref().map(|tp| id_of(&tp.record)));
    Slot {
        slot: s,
        topic,
        next,
        done: spent.secs,
        sessions: spent.sessions,
    }
}
