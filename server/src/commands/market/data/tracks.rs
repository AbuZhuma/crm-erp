//! Tracks of a package after the answers (docs/079, parts 2 and 4): those skipped go to
//! the reserve and give their slots' minutes to the others; the topics of the part «from
//! the start» are laid anew by their hours over the minutes their track gets a week.

use std::collections::{BTreeMap, HashSet};

use serde_json::{json, Value as Json};

use super::answers::Answers;
use super::apply::{hours, int, s, Summary, RESERVE, SLOT, TRACK_ITEM};
use super::layout::{lay, scale, Place, Topic};
use super::weeks::Weeks;
use super::{Action, Plan, Rec, Table};

/// Tracks skipped by the answers: their topics to the reserve, their slots out, the
/// minutes of those given to the other slots of the same weeks.
pub(super) fn skip(
    plan: &Plan,
    a: &Answers,
    tables: &mut [(&Table, Vec<Rec>)],
    sum: &mut Summary,
) -> HashSet<String> {
    let mut out = HashSet::new();
    for q in &plan.form {
        let Action::SkipTrack { when, tracks } = &q.action else {
            continue;
        };
        if a.chosen(&q.id).iter().any(|c| when.contains(c)) {
            out.extend(tracks.iter().cloned());
        }
    }
    if out.is_empty() {
        return out;
    }
    for (t, recs) in tables.iter_mut() {
        if let (Some(track), Some(status)) =
            (t.role(TRACK_ITEM, "track"), t.role(TRACK_ITEM, "status"))
        {
            let h = t.role(TRACK_ITEM, "hours");
            for r in recs
                .iter_mut()
                .filter(|r| s(r, track).is_some_and(|x| out.contains(&x)))
            {
                if s(r, status).as_deref() != Some(RESERVE) {
                    sum.reserved += 1;
                    sum.reserved_hours += h.map_or(0.0, |h| hours(r, h));
                    r.fields.insert(status.into(), json!(RESERVE));
                }
            }
        }
        let (Some(track), Some(m), Some(from), Some(to), Some(days)) = (
            t.role(SLOT, "track"),
            t.role(SLOT, "minutes"),
            t.role(SLOT, "from_week"),
            t.role(SLOT, "to_week"),
            t.role(SLOT, "days"),
        ) else {
            continue;
        };
        let week_minutes = |r: &Rec| {
            int(r, m).unwrap_or(0)
                * r.fields
                    .get(days)
                    .and_then(Json::as_array)
                    .map_or(0, |d| d.len() as i64)
        };
        let (gone, kept): (Vec<Rec>, Vec<Rec>) = recs
            .drain(..)
            .partition(|r| s(r, track).is_some_and(|x| out.contains(&x)));
        *recs = kept;
        for g in &gone {
            let (gf, gt) = (int(g, from).unwrap_or(0), int(g, to).unwrap_or(0));
            let near = |r: &Rec| int(r, from).unwrap_or(0) <= gt && int(r, to).unwrap_or(0) >= gf;
            let have: i64 = recs.iter().filter(|r| near(r)).map(week_minutes).sum();
            if have == 0 {
                continue;
            }
            let f = (have + week_minutes(g)) as f64 / have as f64;
            for r in recs.iter_mut().filter(|r| near(r)) {
                if let Some(v) = int(r, m) {
                    r.fields.insert(m.into(), json!(scale(v, f)));
                }
            }
        }
    }
    out
}

/// Topics of the part «from the start» laid anew; the records laid, by ID.
pub(super) fn lay_topics(
    plan: &Plan,
    w: &Weeks,
    tables: &mut [(&Table, Vec<Rec>)],
    skipped: &HashSet<String>,
    sum: &mut Summary,
) -> HashSet<String> {
    let mut laid = HashSet::new();
    if w.old_len == 0 {
        return laid;
    }
    // Minutes a week each track gets from the slots of the first part.
    let mut per_week: BTreeMap<String, i64> = BTreeMap::new();
    for (t, recs) in tables.iter() {
        let (Some(track), Some(m), Some(from), Some(days)) = (
            t.role(SLOT, "track"),
            t.role(SLOT, "minutes"),
            t.role(SLOT, "from_week"),
            t.role(SLOT, "days"),
        ) else {
            continue;
        };
        for r in recs
            .iter()
            .filter(|r| int(r, from).is_some_and(|f| (1..=w.old_len).contains(&f)))
        {
            let n = r
                .fields
                .get(days)
                .and_then(Json::as_array)
                .map_or(0, Vec::len) as i64;
            if let Some(tr) = s(r, track) {
                *per_week.entry(tr).or_default() += int(r, m).unwrap_or(0) * n;
            }
        }
    }
    let rank = |r: &Rec| -> Option<usize> {
        let res = plan.reserve.as_ref()?;
        let v = s(r, &res.field)?;
        res.order.iter().position(|o| *o == v)
    };
    for (t, recs) in tables.iter_mut() {
        let (Some(track), Some(order), Some(h), Some(sw), Some(ew), Some(status)) = (
            t.role(TRACK_ITEM, "track"),
            t.role(TRACK_ITEM, "order"),
            t.role(TRACK_ITEM, "hours"),
            t.role(TRACK_ITEM, "start_week"),
            t.role(TRACK_ITEM, "end_week"),
            t.role(TRACK_ITEM, "status"),
        ) else {
            continue;
        };
        let mut by_track: BTreeMap<String, Vec<Topic>> = BTreeMap::new();
        for (at, r) in recs.iter().enumerate() {
            let first = int(r, sw).is_some_and(|x| (1..=w.old_len).contains(&x));
            let open = s(r, status).as_deref() != Some(RESERVE);
            if let (true, true, Some(tr)) = (first, open, s(r, track)) {
                if skipped.contains(&tr) || per_week.get(&tr).copied().unwrap_or(0) == 0 {
                    continue;
                }
                let minutes = (hours(r, h) * 60.0).round() as i64;
                by_track.entry(tr).or_default().push(Topic {
                    at,
                    order: int(r, order).unwrap_or(0),
                    minutes,
                    drop_rank: rank(r),
                });
            }
        }
        for (tr, topics) in by_track {
            let (places, over) = lay(&topics, per_week[&tr], w.new_len);
            sum.over_weeks = sum.over_weeks.max(over);
            for (at, place) in places {
                let r = &mut recs[at];
                laid.insert(r.id.clone());
                match place {
                    Place::Weeks(a, b) => {
                        r.fields.insert(sw.into(), json!(a + w.offset));
                        r.fields.insert(ew.into(), json!(b + w.offset));
                    }
                    Place::Reserve => {
                        sum.reserved += 1;
                        sum.reserved_hours += hours(r, h);
                        r.fields.insert(status.into(), json!(RESERVE));
                        r.fields.insert(sw.into(), Json::Null);
                        r.fields.insert(ew.into(), Json::Null);
                    }
                }
            }
        }
    }
    laid
}
