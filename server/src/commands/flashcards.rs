//! Flashcards (docs/078): the queue of a block for today and an answer to a card. Cards are
//! records of a table with the interface `core.flashcard`; its fields are found by code
//! or role, so a dictionary's «Слово» may be the front. Records are read through the list
//! API and changed through the record commands, so rights, locks and the journal hold.

use chrono::{Days, NaiveDate};
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Map, Value as Json};

use super::access::{self, Access, Need};
use super::course_read::rows;
use super::records::{self, UpdateInput};
use super::today::now_in;
use super::{list, Caller, Env, Journal};
use crate::db::collections::{self, Collection};
use crate::error::ApiError;
use crate::metrics::widget::WidgetBlock;
use crate::packages::{own, Registry};

pub const CARD: &str = "core.flashcard";
/// Days to the next showing at each step after the first.
const LADDER: [u64; 7] = [1, 3, 7, 14, 30, 60, 120];
/// The step from which a card is known: its interval is 30 days.
const KNOWN_FROM: i64 = 5;
pub const NEW_PER_DAY: u16 = 20;
/// Cards due that one queue gives at most.
const REVIEWS: usize = 200;

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Answer {
    Again,
    Good,
    Easy,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Next {
    pub step: i64,
    pub due: NaiveDate,
    pub status: &'static str,
}

/// Where a card goes after an answer: «again» starts over and shows it once more today,
/// «good» takes the next step, «easy» skips one.
pub fn next(step: Option<i64>, answer: Answer, today: NaiveDate) -> Next {
    let s = step.unwrap_or(0).max(0);
    let top = i64::try_from(LADDER.len()).unwrap_or(i64::MAX);
    let n = match answer {
        Answer::Again => 0,
        Answer::Good => s + 1,
        Answer::Easy => s + 2,
    }
    .min(top);
    let days = usize::try_from(n - 1).map_or(0, |i| LADDER[i]);
    Next {
        step: n,
        due: today.checked_add_days(Days::new(days)).unwrap_or(today),
        status: if n >= KNOWN_FROM { "known" } else { "learning" },
    }
}

/// The table's fields that play the card's parts.
struct Names {
    front: String,
    back: String,
    example: Option<String>,
    due: String,
    step: String,
    learned_on: String,
    status: String,
}

fn not_cards() -> ApiError {
    ApiError::conflict("not_flashcards", "The table has no interface «Flashcard».")
}

fn names(reg: &Registry, coll: &Collection) -> Result<Names, ApiError> {
    if !reg.fits_collection(coll, CARD) {
        return Err(not_cards());
    }
    let schema = own::schema_of(reg, coll)
        .ok_or_else(|| anyhow::anyhow!("unknown schema {}", coll.schema_id))?;
    let iface = reg
        .interfaces
        .get(CARD)
        .ok_or_else(|| anyhow::anyhow!("no interface {CARD}"))?;
    let of = |id: &str| {
        iface
            .fields
            .iter()
            .find(|f| f.id == id)
            .and_then(|need| schema.field_for(need))
            .map(|f| f.id().to_string())
    };
    let need = |id: &str| of(id).ok_or_else(not_cards);
    Ok(Names {
        front: need("front")?,
        back: need("back")?,
        example: of("example"),
        due: need("due")?,
        step: need("step")?,
        learned_on: need("learned_on")?,
        status: need("status")?,
    })
}

fn card(n: &Names, r: &Json) -> Json {
    let f = &r["fields"];
    let get = |id: &String| f.get(id).cloned().unwrap_or(Json::Null);
    json!({
        "id": r["id"],
        "revision": r["revision"],
        "front": get(&n.front),
        "back": get(&n.back),
        "example": n.example.as_ref().map_or(Json::Null, get),
        "step": get(&n.step),
        "due": get(&n.due),
        "status": get(&n.status),
    })
}

fn pairs(p: &[(String, String)]) -> Vec<(&str, String)> {
    p.iter().map(|(k, v)| (k.as_str(), v.clone())).collect()
}

/// How many records of the table answer the conditions.
fn count(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    coll: &str,
    params: Vec<(String, String)>,
) -> Result<i64, ApiError> {
    let mut p = params;
    p.push(("count".into(), "true".into()));
    p.push(("limit".into(), "1".into()));
    Ok(list::records(conn, env, caller, ws, coll, &p)?
        .count
        .unwrap_or(0))
}

/// What a flashcards block shows today: cards due, then new ones up to the day's limit,
/// with the counts above them and the day the next cards are due.
pub fn queue(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    a: &Access,
    b: &WidgetBlock,
) -> Result<Json, ApiError> {
    let coll_id = b.targets.values().next().cloned().unwrap_or_default();
    let coll = collections::get(conn, &a.ws.id, &coll_id)?
        .ok_or_else(|| ApiError::not_found("collection"))?;
    let n = names(&env.reg, &coll)?;
    let ws = a.ws.id.as_str();
    let today = now_in(caller).date_naive().to_string();
    let base: Vec<(String, String)> = b
        .filters
        .iter()
        .map(|f| {
            let v = f
                .value
                .as_ref()
                .map_or(f.op.clone(), |v| format!("{}:{v}", f.op));
            (format!("f.{}", f.field), v)
        })
        .collect();
    let with = |more: &[(String, String)]| -> Vec<(String, String)> {
        base.iter().chain(more).cloned().collect()
    };
    let f = |id: &String| format!("f.{id}");
    let due_p = with(&[
        (f(&n.due), format!("lte:{today}")),
        ("sort".into(), n.due.clone()),
        ("limit".into(), REVIEWS.to_string()),
    ]);
    let due = rows(conn, env, caller, ws, &coll_id, &pairs(&due_p), 1)?;
    let started = count(
        conn,
        env,
        caller,
        ws,
        &coll_id,
        with(&[(f(&n.learned_on), format!("eq:{today}"))]),
    )?;
    let per_day = i64::from(b.new_per_day.unwrap_or(NEW_PER_DAY));
    let left = (per_day - started).max(0);
    let fresh = if left > 0 {
        let p = with(&[
            (f(&n.due), "empty".into()),
            ("sort".into(), "created_at".into()),
            ("limit".into(), left.to_string()),
        ]);
        rows(conn, env, caller, ws, &coll_id, &pairs(&p), 1)?
    } else {
        Vec::new()
    };
    let due_count = count(
        conn,
        env,
        caller,
        ws,
        &coll_id,
        with(&[(f(&n.due), format!("lte:{today}"))]),
    )?;
    let known = count(
        conn,
        env,
        caller,
        ws,
        &coll_id,
        with(&[(f(&n.status), "eq:known".into())]),
    )?;
    let total = count(conn, env, caller, ws, &coll_id, with(&[]))?;
    let later_p = with(&[
        (f(&n.due), format!("gt:{today}")),
        ("sort".into(), n.due.clone()),
        ("limit".into(), "1".into()),
    ]);
    let later = rows(conn, env, caller, ws, &coll_id, &pairs(&later_p), 1)?;
    let next_due = later
        .first()
        .map_or(Json::Null, |r| r["fields"][&n.due].clone());
    let cards: Vec<Json> = due.iter().chain(&fresh).map(|r| card(&n, r)).collect();
    Ok(json!({
        "today": today,
        "collection": coll_id,
        "cards": cards,
        "due": due_count,
        "new_left": i64::try_from(fresh.len()).unwrap_or(0),
        "known": known,
        "total": total,
        "next_due": next_due,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnswerInput {
    pub answer: Answer,
    pub revision: i64,
}

/// `POST /flashcards/{id}/answer`: the card answered today.
pub fn answer(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws: &str,
    id: &str,
    input: AnswerInput,
) -> Result<Json, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    let (t, rec) = records::find(conn, &env.reg, &a, id)?;
    let n = names(&env.reg, &t.coll)?;
    let today = now_in(caller).date_naive();
    let step = rec.fields.get(&n.step).and_then(Json::as_i64);
    let next = next(step, input.answer, today);
    let mut fields = Map::new();
    fields.insert(n.step.clone(), json!(next.step));
    fields.insert(n.due.clone(), json!(next.due.to_string()));
    fields.insert(n.status.clone(), json!(next.status));
    if rec.fields.get(&n.learned_on).is_none_or(Json::is_null) {
        fields.insert(n.learned_on.clone(), json!(today.to_string()));
    }
    let saved = records::update(
        conn,
        j,
        env,
        caller,
        ws,
        id,
        UpdateInput {
            revision: input.revision,
            fields,
            extra: Map::new(),
        },
    )?;
    let back = json!(saved);
    Ok(card(&n, &back))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn a_card_climbs_the_ladder_and_falls_back_when_forgotten() {
        let today = day("2026-12-28");
        let first = next(None, Answer::Good, today);
        assert_eq!(
            first,
            Next {
                step: 1,
                due: day("2026-12-29"),
                status: "learning"
            }
        );
        let easy = next(Some(1), Answer::Easy, today);
        assert_eq!((easy.step, easy.due), (3, day("2027-01-04")));
        let known = next(Some(4), Answer::Good, today);
        assert_eq!((known.step, known.status), (5, "known"));
        assert_eq!(known.due, day("2027-01-27"));
        let again = next(Some(6), Answer::Again, today);
        assert_eq!(
            again,
            Next {
                step: 0,
                due: today,
                status: "learning"
            }
        );
        let top = next(Some(7), Answer::Easy, today);
        assert_eq!((top.step, top.due), (7, day("2027-04-27")));
    }
}
