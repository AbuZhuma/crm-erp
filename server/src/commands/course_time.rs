//! Time spent by the plan (docs/029, 060): seconds by topic in all, and on one day by
//! slot and by topic, with the sessions behind them, so a mark taken back removes them.

use std::collections::HashMap;

use chrono::{DateTime, NaiveDate};
use chrono_tz::Tz;
use serde::Serialize;

use super::course_read::{id_of, int, text, Rec};
use super::course_topics::Spent;

/// Time of one day on one slot or topic.
#[derive(Default, Clone)]
pub struct DayTime {
    pub secs: i64,
    pub sessions: Vec<SessionRef>,
}

/// A session counted on a day: enough to delete it with its revision.
#[derive(Serialize, Clone)]
pub struct SessionRef {
    pub id: String,
    pub revision: i64,
    pub collection_id: String,
    pub duration: i64,
}

#[derive(Default)]
pub struct Time {
    pub spent: HashMap<String, Spent>,
    /// The day, by slot ID: sessions made for a slot.
    pub by_slot: HashMap<String, DayTime>,
    /// The day, by topic ID: sessions on a topic without a slot.
    pub by_topic: HashMap<String, DayTime>,
}

/// The fields a session is read with.
pub const FIELDS: &str = "topic_ref,slot,kind,start,duration";

pub fn count(sessions: &[Rec], day: NaiveDate, tz: Tz) -> Time {
    let mut t = Time::default();
    for s in sessions {
        let r = &s.record;
        let Some(secs) = int(r, "duration") else {
            continue;
        };
        let topic = text(r, "topic_ref");
        if let Some(topic) = topic {
            let e = t.spent.entry(topic.to_string()).or_default();
            e.total += secs;
            if text(r, "kind") == Some("video") {
                e.video += secs;
            }
        }
        if text(r, "start").and_then(|st| day_of(st, tz)) != Some(day) {
            continue;
        }
        let at = match (text(r, "slot"), topic) {
            (Some(slot), _) => t.by_slot.entry(slot.to_string()).or_default(),
            (None, Some(topic)) => t.by_topic.entry(topic.to_string()).or_default(),
            (None, None) => continue,
        };
        at.secs += secs;
        at.sessions.push(SessionRef {
            id: id_of(r).to_string(),
            revision: r["revision"].as_i64().unwrap_or(0),
            collection_id: s.collection.clone(),
            duration: secs,
        });
    }
    t
}

impl Time {
    /// The time of a slot on the day: its own sessions, and once per day those on its
    /// topic made without a slot (the first slot with the topic takes them).
    pub fn of_slot(&mut self, slot: &str, topic: Option<&str>) -> DayTime {
        let mut d = self.by_slot.get(slot).cloned().unwrap_or_default();
        if let Some(free) = topic.and_then(|tp| self.by_topic.remove(tp)) {
            d.secs += free.secs;
            d.sessions.extend(free.sessions);
        }
        d
    }
}

fn day_of(start: &str, tz: Tz) -> Option<NaiveDate> {
    DateTime::parse_from_rfc3339(start)
        .ok()
        .map(|t| t.with_timezone(&tz).date_naive())
}
