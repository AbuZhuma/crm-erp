//! `core.time`: a time of day, `HH:MM` from 00:00 to 23:59, with no date and no time zone:
//! "the lesson starts at 09:00" wherever and whenever it is read. Stored as the same text,
//! which sorts in time order.

use rusqlite::types::Value as Sql;
use serde_json::{json, Value as Json};

use super::{Column, FieldError, FieldType, Op, Options, ORDERED_OPS, TEXT_COLUMN};

struct Clock;

pub fn clock(o: &Options) -> Result<Box<dyn FieldType>, String> {
    o.allow(&[])?;
    Ok(Box::new(Clock))
}

/// "09:30" → minutes from midnight.
pub fn parse_clock(s: &str) -> Option<u32> {
    let (h, m) = s.split_once(':')?;
    if h.len() != 2 || m.len() != 2 || !h.bytes().chain(m.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

fn checked(s: &str) -> Result<String, FieldError> {
    parse_clock(s)
        .map(|_| s.to_string())
        .ok_or_else(|| FieldError::invalid(format!("`{s}` is not a time like 09:30")))
}

impl FieldType for Clock {
    fn columns(&self) -> &'static [Column] {
        TEXT_COLUMN
    }

    fn write(&self, value: &Json) -> Result<Vec<Sql>, FieldError> {
        let Json::String(s) = value else {
            return Err(FieldError::invalid("expected a time like 09:30"));
        };
        checked(s).map(|s| vec![Sql::Text(s)])
    }

    fn read(&self, columns: &[Sql]) -> Json {
        match &columns[0] {
            Sql::Text(s) => Json::String(s.clone()),
            _ => Json::Null,
        }
    }

    fn schema(&self) -> Json {
        json!({"type": "string", "pattern": "^([01][0-9]|2[0-3]):[0-5][0-9]$", "example": "09:30"})
    }

    fn ops(&self) -> &'static [Op] {
        ORDERED_OPS
    }

    fn filter(&self, raw: &str) -> Result<Sql, FieldError> {
        checked(raw).map(Sql::Text)
    }
}
