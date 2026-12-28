//! Time spent by the plan (docs/029, 083): seconds by topic in all, and on one day by
//! topic, with the sessions behind them.

use std::collections::HashMap;

use chrono::{DateTime, NaiveDate};
use chrono_tz::Tz;
use serde::Serialize;

use super::course_read::{id_of, int, text, Rec};
use super::course_topics::Spent;

/// Time of one day on one topic.
#[derive(Default, Clone)]
pub struct DayTime {
    pub secs: i64,
    pub sessions: Vec<SessionRef>,
}

/// A session counted on a day: enough to find or delete it.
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
    /// The day, by topic ID.
    pub by_topic: HashMap<String, DayTime>,
}

/// The fields a session is read with.
pub const FIELDS: &str = "topic_ref,kind,start,duration";

pub fn count(sessions: &[Rec], day: NaiveDate, tz: Tz) -> Time {
    let mut t = Time::default();
    for s in sessions {
        let r = &s.record;
        let (Some(secs), Some(topic)) = (int(r, "duration"), text(r, "topic_ref")) else {
            continue;
        };
        let e = t.spent.entry(topic.to_string()).or_default();
        e.total += secs;
        if text(r, "kind") == Some("video") {
            e.video += secs;
        }
        if text(r, "start").and_then(|st| day_of(st, tz)) != Some(day) {
            continue;
        }
        let at = t.by_topic.entry(topic.to_string()).or_default();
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

fn day_of(start: &str, tz: Tz) -> Option<NaiveDate> {
    DateTime::parse_from_rfc3339(start)
        .ok()
        .map(|t| t.with_timezone(&tz).date_naive())
}
