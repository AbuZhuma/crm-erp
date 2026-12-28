//! The answers to a package's form (docs/079, part 2): each checked against its question,
//! a missing one taken from the question's default.

use std::collections::BTreeMap;

use chrono::{Duration, NaiveDate};
use serde_json::{Map, Value as Json};

use super::weeks::monday;
use super::{Kind, Question};
use crate::error::ApiError;

/// A date default meaning the next Monday, or today when it is one.
pub const NEXT_MONDAY: &str = "next_monday";

/// Answers by question, every question answered.
#[derive(Debug, Clone, Default)]
pub struct Answers(pub BTreeMap<String, Json>);

fn bad(id: &str, message: impl Into<String>) -> ApiError {
    ApiError::invalid("invalid_answer", message).field(format!("answers.{id}"))
}

pub fn parse_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

/// The Monday a week starting on `today` or later begins.
pub fn next_monday(today: NaiveDate) -> NaiveDate {
    let m = monday(today);
    if m == today {
        m
    } else {
        m + Duration::days(7)
    }
}

/// A question's default as an answer: `next_monday` is a date counted from `today`.
pub fn default_of(q: &Question, today: NaiveDate) -> Option<Json> {
    match (&q.default, q.kind) {
        (Some(Json::String(s)), Kind::Date) if s == NEXT_MONDAY => {
            Some(Json::String(next_monday(today).to_string()))
        }
        (Some(v), _) => Some(v.clone()),
        (None, Kind::Bool) => Some(Json::Bool(false)),
        (None, Kind::Multi) => Some(Json::Array(Vec::new())),
        (None, _) => None,
    }
}

fn option_ok(q: &Question, v: &str) -> bool {
    q.options.iter().any(|o| o.id == v)
}

/// One answer checked; `Ok(None)` when it may stay empty.
pub fn check_one(q: &Question, v: &Json) -> Result<(), ApiError> {
    let ok = match (q.kind, v) {
        (Kind::Date, Json::String(s)) => parse_date(s).is_some(),
        (Kind::Number, Json::Number(n)) => {
            let n = n.as_f64().unwrap_or(f64::NAN);
            if q.min.is_some_and(|m| n < m) || q.max.is_some_and(|m| n > m) {
                return Err(bad(
                    &q.id,
                    format!(
                        "from {} to {}",
                        q.min.map_or("…".into(), |m| m.to_string()),
                        q.max.map_or("…".into(), |m| m.to_string())
                    ),
                ));
            }
            n.is_finite()
        }
        (Kind::Choice, Json::String(s)) => option_ok(q, s),
        (Kind::Multi, Json::Array(list)) => list
            .iter()
            .all(|x| x.as_str().is_some_and(|s| option_ok(q, s))),
        (Kind::Bool, Json::Bool(_)) => true,
        _ => false,
    };
    if ok {
        Ok(())
    } else {
        Err(bad(
            &q.id,
            format!("not a valid answer of kind {:?}", q.kind).to_lowercase(),
        ))
    }
}

/// Every question answered: given answers checked, the rest from defaults; an answer to
/// no question is refused.
pub fn read(
    form: &[Question],
    given: &Map<String, Json>,
    today: NaiveDate,
) -> Result<Answers, ApiError> {
    if let Some(k) = given.keys().find(|k| !form.iter().any(|q| q.id == **k)) {
        return Err(bad(k, "the form has no such question"));
    }
    let mut out = BTreeMap::new();
    for q in form {
        let v = match given.get(&q.id).filter(|v| !v.is_null()) {
            Some(v) => v.clone(),
            None => default_of(q, today).ok_or_else(|| bad(&q.id, "an answer is needed"))?,
        };
        check_one(q, &v)?;
        out.insert(q.id.clone(), v);
    }
    Ok(Answers(out))
}

impl Answers {
    pub fn date(&self, id: &str) -> Option<NaiveDate> {
        self.0.get(id)?.as_str().and_then(parse_date)
    }

    pub fn number(&self, id: &str) -> Option<f64> {
        self.0.get(id)?.as_f64()
    }

    /// The values chosen: one for a choice, several for a multi; a «yes» is `["true"]`.
    pub fn chosen(&self, id: &str) -> Vec<String> {
        match self.0.get(id) {
            Some(Json::String(s)) => vec![s.clone()],
            Some(Json::Array(l)) => l
                .iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect(),
            Some(Json::Bool(true)) => vec!["true".into()],
            _ => Vec::new(),
        }
    }

    pub fn get(&self, id: &str) -> Option<&Json> {
        self.0.get(id)
    }
}
