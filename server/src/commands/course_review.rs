//! Rules of the study plan that change records (docs/029, 083): a mistake reviewed right
//! or wrong moves its next review, and a test reviewed makes its weakest topics lessons
//! again, tomorrow.
//! Changes go through the record commands, so rights, locks and the journal hold.

use std::collections::HashMap;

use chrono::{Days, NaiveDate};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value as Json};

use super::access::{self, Need};
use super::course_read::{code_in, rows, text, CLOSED_ON, DATE, MISTAKE, RESERVE, TEST, TOPIC};
use super::read::readable_collections;
use super::records::{self, UpdateInput};
use super::today::now_in;
use super::{Caller, Env, Journal};
use crate::error::ApiError;

/// Days to the next review after the 1st, 2nd … right answer in a row.
const LADDER: [u64; 5] = [1, 3, 7, 14, 30];
/// Right answers in a row that close a mistake.
const CLOSE_AFTER: i64 = 3;
/// Topics set to repeat after a test.
const WEAKEST: usize = 5;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewInput {
    pub record: String,
    /// The answer was right.
    pub right: bool,
}

/// The next review of a mistake: the streak after the answer, the day and whether it is
/// closed now.
pub fn next_review(streak: i64, right: bool, today: NaiveDate) -> (i64, Option<NaiveDate>, bool) {
    if !right {
        return (0, today.checked_add_days(Days::new(LADDER[0])), false);
    }
    let s = streak.max(0) + 1;
    if s >= CLOSE_AFTER {
        return (CLOSE_AFTER, None, true);
    }
    let step = LADDER[usize::try_from(s).unwrap_or(0).min(LADDER.len() - 1)];
    (s, today.checked_add_days(Days::new(step)), false)
}

/// `POST /course/review`: a mistake reviewed today.
pub fn review(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws: &str,
    input: ReviewInput,
) -> Result<Json, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    let (t, rec) = records::find(conn, &env.reg, &a, &input.record)?;
    if !env.reg.fits_collection(&t.coll, MISTAKE) || rec.deleted_at.is_some() {
        return Err(
            ApiError::invalid("not_a_mistake", "the record is not a mistake to review")
                .field("record"),
        );
    }
    let streak = rec.fields.get("streak").and_then(Json::as_i64).unwrap_or(0);
    let today = now_in(caller).date_naive();
    let (streak, next, fixed) = next_review(streak, input.right, today);
    let mut fields = Map::new();
    fields.insert("streak".into(), json!(streak));
    fields.insert("next_review".into(), json!(next.map(|d| d.to_string())));
    fields.insert("fixed".into(), json!(fixed));
    let saved = records::update(
        conn,
        j,
        env,
        caller,
        ws,
        &rec.id,
        UpdateInput {
            revision: rec.revision,
            fields,
            extra: Map::new(),
        },
    )?;
    Ok(json!(saved))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeakInput {
    pub test: String,
}

#[derive(Serialize)]
pub struct Weak {
    pub collection: String,
    pub topic: String,
    pub title: Option<String>,
    pub mistakes: u32,
    /// It was made a lesson tomorrow now; false when one was already ahead.
    pub changed: bool,
}

/// `POST /course/weak`: the topics with the most mistakes of a test become lessons again.
pub fn weak(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws: &str,
    input: WeakInput,
) -> Result<Vec<Weak>, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    let (t, test) = records::find(conn, &env.reg, &a, &input.test)?;
    if !env.reg.fits_collection(&t.coll, TEST) || test.deleted_at.is_some() {
        return Err(ApiError::invalid("not_a_test", "the record is not a plan test").field("test"));
    }
    // Mistakes of the test by topic, in the order first seen.
    let mut counts: Vec<(String, u32)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for reach in readable_collections(conn, env, caller, ws)? {
        if !env.reg.fits_collection(&reach.coll, MISTAKE) {
            continue;
        }
        let found = rows(
            conn,
            env,
            caller,
            ws,
            &reach.coll.id,
            &[
                ("f.test", format!("eq:{}", test.id)),
                ("fields", "topic_ref".into()),
                ("limit", "500".into()),
            ],
            20,
        )?;
        for m in found {
            let Some(topic) = text(&m, "topic_ref") else {
                continue;
            };
            match at.get(topic) {
                Some(&n) => counts[n].1 += 1,
                None => {
                    at.insert(topic.to_string(), counts.len());
                    counts.push((topic.to_string(), 1));
                }
            }
        }
    }
    let now = now_in(caller).date_naive();
    let (today, tomorrow) = (now.to_string(), (now + Days::new(1)).to_string());
    // Stable: equal counts keep the order first seen.
    counts.sort_by_key(|x| std::cmp::Reverse(x.1));
    let mut out = Vec::new();
    for (topic, n) in counts {
        if out.len() == WEAKEST {
            break;
        }
        let Ok((tt, rec)) = records::find(conn, &env.reg, &a, &topic) else {
            continue;
        };
        if !env.reg.fits_collection(&tt.coll, TOPIC) || rec.deleted_at.is_some() {
            continue;
        }
        if rec.fields.get("status").and_then(Json::as_str) == Some(RESERVE) {
            continue;
        }
        // Again a lesson, tomorrow, unless one is already ahead.
        let (date, closed) = (
            code_in(env, &tt.coll, DATE),
            code_in(env, &tt.coll, CLOSED_ON),
        );
        let ahead = rec
            .fields
            .get(&date)
            .and_then(Json::as_str)
            .is_some_and(|d| d > today.as_str());
        let open = rec.fields.get(&closed).is_none_or(Json::is_null);
        let changed = !(ahead && open);
        if changed {
            let mut fields = Map::new();
            fields.insert(date, json!(tomorrow));
            fields.insert(closed, Json::Null);
            records::update(
                conn,
                j,
                env,
                caller,
                ws,
                &rec.id,
                UpdateInput {
                    revision: rec.revision,
                    fields,
                    extra: Map::new(),
                },
            )?;
        }
        out.push(Weak {
            collection: tt.coll.id.clone(),
            title: rec
                .fields
                .get("title")
                .and_then(Json::as_str)
                .map(str::to_string),
            topic: rec.id,
            mistakes: n,
            changed,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").expect("a date")
    }

    #[test]
    fn reviews_follow_the_ladder_and_close_after_three() {
        let today = d("2027-01-10");
        assert_eq!(
            next_review(0, true, today),
            (1, Some(d("2027-01-13")), false)
        );
        assert_eq!(
            next_review(1, true, today),
            (2, Some(d("2027-01-17")), false)
        );
        assert_eq!(next_review(2, true, today), (3, None, true));
        assert_eq!(
            next_review(2, false, today),
            (0, Some(d("2027-01-11")), false)
        );
    }
}
