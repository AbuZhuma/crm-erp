//! Which topic a slot of the day template gets, and which topics are behind (docs/029).

use std::collections::HashMap;

use serde::Serialize;
use serde_json::Value as Json;

use super::course_read::{id_of, int, text, Rec, CLOSED, REPEAT, RESERVE};

/// A slot of this track takes the topics to repeat of every track.
const REPEAT_TRACK: &str = "repeat";
const MAX_DEBTS: usize = 20;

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
    pub repeat: u32,
}

/// Topics not closed whose hours are spent, and those whose last week has passed.
#[derive(Default)]
pub struct Debts {
    pub over: Vec<Rec>,
    pub behind: Vec<Rec>,
}

/// Hours of a decimal field ("2.5") in seconds.
fn hours_secs(r: &Json) -> Option<i64> {
    let h: f64 = text(r, "hours")?.parse().ok()?;
    Some((h * 3600.0).round() as i64)
}

pub fn open(r: &Json) -> bool {
    !matches!(text(r, "status"), Some(CLOSED | RESERVE))
}

pub fn count(topics: &[Rec]) -> Counts {
    let mut c = Counts::default();
    for tp in topics {
        match text(&tp.record, "status") {
            Some(RESERVE) => continue,
            Some(CLOSED) => c.closed += 1,
            Some(REPEAT) => c.repeat += 1,
            _ => {}
        }
        c.all += 1;
    }
    c
}

/// Debts on week `n`, earliest first.
pub fn debts(topics: &[Rec], spent: &HashMap<String, Spent>, n: i64) -> Debts {
    let mut d = Debts::default();
    for tp in topics.iter().filter(|tp| open(&tp.record)) {
        let r = &tp.record;
        let used = spent.get(id_of(r)).map_or(0, |s| s.total);
        if hours_secs(r).is_some_and(|h| h > 0 && used >= h) {
            d.over.push(tp.clone());
        } else if int(r, "end_week").is_some_and(|e| e < n) {
            d.behind.push(tp.clone());
        }
    }
    let by_order = |a: &Rec, b: &Rec| {
        (int(&a.record, "end_week"), int(&a.record, "order"))
            .cmp(&(int(&b.record, "end_week"), int(&b.record, "order")))
    };
    for list in [&mut d.over, &mut d.behind] {
        list.sort_by(by_order);
        list.truncate(MAX_DEBTS);
    }
    d
}

/// The topic of a slot on week `n`: topics to repeat first, then by order among those
/// whose week has begun (or that name no week); and the one after it.
pub fn pick(topics: &[Rec], track: Option<&str>, n: i64) -> (Option<Rec>, Option<Rec>) {
    let Some(track) = track else {
        return (None, None);
    };
    let in_track = |tp: &&Rec| {
        let r = &tp.record;
        open(r)
            && if track == REPEAT_TRACK {
                text(r, "status") == Some(REPEAT)
            } else {
                text(r, "track") == Some(track)
            }
    };
    let mut started: Vec<&Rec> = topics
        .iter()
        .filter(in_track)
        .filter(|tp| int(&tp.record, "start_week").is_none_or(|s| s <= n))
        .collect();
    started.sort_by_key(|tp| {
        let r = &tp.record;
        (
            text(r, "status") != Some(REPEAT),
            int(r, "order").unwrap_or(i64::MAX),
        )
    });
    let mut later: Vec<&Rec> = topics
        .iter()
        .filter(in_track)
        .filter(|tp| int(&tp.record, "start_week").is_some_and(|s| s > n))
        .collect();
    later.sort_by_key(|tp| int(&tp.record, "order").unwrap_or(i64::MAX));
    let mut list = started.into_iter().chain(later);
    let first = list.next().cloned();
    let second = list.next().cloned();
    (first, second)
}

/// The topic of a slot listing topic codes: those to repeat first, then in the order of
/// the list; and the one after it.
pub fn pick_codes(topics: &[Rec], codes: &[&str]) -> (Option<Rec>, Option<Rec>) {
    let at = |r: &Json| text(r, "code").and_then(|c| codes.iter().position(|x| *x == c));
    let mut list: Vec<(&Rec, usize)> = topics
        .iter()
        .filter(|tp| open(&tp.record))
        .filter_map(|tp| at(&tp.record).map(|n| (tp, n)))
        .collect();
    list.sort_by_key(|(tp, n)| (text(&tp.record, "status") != Some(REPEAT), *n));
    let mut it = list.into_iter().map(|(tp, _)| tp.clone());
    (it.next(), it.next())
}
