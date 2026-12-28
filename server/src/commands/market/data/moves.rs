//! Weeks and dates of a package moved to the person's plan (docs/079, part 4).

use std::collections::HashSet;

use serde_json::json;

use super::answers::parse_date;
use super::apply::{int, s, SLOT, TRACK_ITEM};
use super::weeks::Weeks;
use super::{Plan, Rec, Table};

/// Week numbers of records not laid anew; the last week of the plan they reach.
pub(super) fn move_weeks(
    plan: &Plan,
    w: &Weeks,
    t: &Table,
    recs: &mut [Rec],
    laid: &HashSet<String>,
) -> i64 {
    let mut fields: Vec<&str> = [
        (TRACK_ITEM, "start_week"),
        (TRACK_ITEM, "end_week"),
        (SLOT, "from_week"),
        (SLOT, "to_week"),
    ]
    .iter()
    .filter_map(|(i, n)| t.role(i, n))
    .collect();
    fields.extend(
        plan.week_fields
            .iter()
            .filter(|f| f.table == t.key)
            .map(|f| f.field.as_str()),
    );
    let mut last = 0;
    for r in recs.iter_mut() {
        let done = laid.contains(&r.id);
        for f in &fields {
            if let Some(v) = int(r, f) {
                let n = if done { v } else { w.week(v) };
                r.fields.insert((*f).into(), json!(n));
                last = last.max(n - w.offset);
            }
        }
    }
    last
}

/// Dates of the plan moved; a text naming a moved date names the new one.
pub(super) fn move_dates(plan: &Plan, w: &Weeks, t: &Table, recs: &mut [Rec]) {
    let dates: Vec<&str> = t
        .fields
        .iter()
        .filter(|f| f.type_id == "core.date")
        .map(|f| f.id.as_str())
        .collect();
    let texts: Vec<&str> = t
        .fields
        .iter()
        .filter(|f| f.type_id == "core.text")
        .map(|f| f.id.as_str())
        .collect();
    for r in recs.iter_mut().filter(|r| !plan.fixed.contains(&r.id)) {
        let mut moved = Vec::new();
        for f in &dates {
            if let Some(d) = s(r, f).as_deref().and_then(parse_date) {
                let n = w.date(d);
                moved.push((d.to_string(), n.to_string()));
                r.fields.insert((*f).into(), json!(n.to_string()));
            }
        }
        for f in &texts {
            if let Some(mut v) = s(r, f) {
                for (old, new) in &moved {
                    v = v.replace(old, new);
                }
                r.fields.insert((*f).into(), json!(v));
            }
        }
    }
}
