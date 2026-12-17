//! `core.date` (a calendar day, `YYYY-MM-DD`, no time zone) and `core.datetime` (a moment,
//! RFC 3339 in the API, milliseconds UTC in storage).

use chrono::{DateTime, NaiveDate, SecondsFormat, Utc};
use rusqlite::types::Value as Sql;
use serde_json::{json, Value as Json};

use super::{Column, FieldError, FieldType, Op, Options, INTEGER_COLUMN, ORDERED_OPS, TEXT_COLUMN};

fn parse_date(s: &str) -> Result<NaiveDate, String> {
    if s.len() != 10 {
        return Err(format!("`{s}` is not a date like 2026-12-31"));
    }
    NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .map_err(|_| format!("`{s}` is not a date like 2026-12-31"))
}

pub fn parse_datetime(s: &str) -> Result<i64, String> {
    DateTime::parse_from_rfc3339(s)
        .map(|d| d.timestamp_millis())
        .map_err(|_| format!("`{s}` is not a date and time like 2026-12-31T09:00:00Z"))
}

/// Milliseconds UTC → "2026-12-31T09:00:00.000Z".
pub fn format_datetime(ms: i64) -> String {
    DateTime::<Utc>::from_timestamp_millis(ms)
        .map(|d| d.to_rfc3339_opts(SecondsFormat::Millis, true))
        .unwrap_or_default()
}

fn string_option<T>(
    v: &Option<Json>,
    name: &str,
    parse: impl Fn(&str) -> Result<T, String>,
) -> Result<Option<T>, String> {
    match v {
        None => Ok(None),
        Some(Json::String(s)) => parse(s).map(Some).map_err(|e| format!("{name}: {e}")),
        Some(_) => Err(format!("`{name}` must be a string")),
    }
}

fn check<T: PartialOrd>(
    v: T,
    min: &Option<T>,
    max: &Option<T>,
    min_s: &Option<Json>,
    max_s: &Option<Json>,
) -> Result<(), FieldError> {
    if min.as_ref().is_some_and(|m| v < *m) {
        return Err(FieldError::new(
            "too_small",
            format!(
                "not before {}",
                min_s.as_ref().map(|s| s.to_string()).unwrap_or_default()
            ),
        ));
    }
    if max.as_ref().is_some_and(|m| v > *m) {
        return Err(FieldError::new(
            "too_large",
            format!(
                "not after {}",
                max_s.as_ref().map(|s| s.to_string()).unwrap_or_default()
            ),
        ));
    }
    Ok(())
}

fn bounds_schema(s: &mut Json, o: &Options) {
    if let Some(min) = &o.min {
        s["x-minimum"] = min.clone();
    }
    if let Some(max) = &o.max {
        s["x-maximum"] = max.clone();
    }
}

// ---- date ------------------------------------------------------------------------------

struct Date {
    min: Option<NaiveDate>,
    max: Option<NaiveDate>,
    options: Options,
}

pub fn date(o: &Options) -> Result<Box<dyn FieldType>, String> {
    o.allow(&["min", "max"])?;
    let min = string_option(&o.min, "min", parse_date)?;
    let max = string_option(&o.max, "max", parse_date)?;
    if let (Some(a), Some(b)) = (min, max) {
        if a > b {
            return Err("min is after max".into());
        }
    }
    Ok(Box::new(Date {
        min,
        max,
        options: o.clone(),
    }))
}

impl FieldType for Date {
    fn columns(&self) -> &'static [Column] {
        TEXT_COLUMN
    }

    fn write(&self, value: &Json) -> Result<Vec<Sql>, FieldError> {
        let Json::String(s) = value else {
            return Err(FieldError::invalid("expected a date like 2026-12-31"));
        };
        let d = parse_date(s).map_err(FieldError::invalid)?;
        check(
            d,
            &self.min,
            &self.max,
            &self.options.min,
            &self.options.max,
        )?;
        Ok(vec![Sql::Text(s.clone())])
    }

    fn read(&self, columns: &[Sql]) -> Json {
        match &columns[0] {
            Sql::Text(s) => Json::String(s.clone()),
            _ => Json::Null,
        }
    }

    fn schema(&self) -> Json {
        let mut s = json!({"type": "string", "format": "date", "example": "2026-12-31"});
        bounds_schema(&mut s, &self.options);
        s
    }

    fn ops(&self) -> &'static [Op] {
        ORDERED_OPS
    }

    fn filter(&self, raw: &str) -> Result<Sql, FieldError> {
        parse_date(raw).map_err(FieldError::invalid)?;
        Ok(Sql::Text(raw.to_string()))
    }
}

// ---- datetime --------------------------------------------------------------------------

struct Datetime {
    min: Option<i64>,
    max: Option<i64>,
    options: Options,
}

pub fn datetime(o: &Options) -> Result<Box<dyn FieldType>, String> {
    o.allow(&["min", "max"])?;
    let min = string_option(&o.min, "min", parse_datetime)?;
    let max = string_option(&o.max, "max", parse_datetime)?;
    if let (Some(a), Some(b)) = (min, max) {
        if a > b {
            return Err("min is after max".into());
        }
    }
    Ok(Box::new(Datetime {
        min,
        max,
        options: o.clone(),
    }))
}

impl FieldType for Datetime {
    fn columns(&self) -> &'static [Column] {
        INTEGER_COLUMN
    }

    fn write(&self, value: &Json) -> Result<Vec<Sql>, FieldError> {
        let Json::String(s) = value else {
            return Err(FieldError::invalid(
                "expected a date and time like 2026-12-31T09:00:00Z",
            ));
        };
        let ms = parse_datetime(s).map_err(FieldError::invalid)?;
        check(
            ms,
            &self.min,
            &self.max,
            &self.options.min,
            &self.options.max,
        )?;
        Ok(vec![Sql::Integer(ms)])
    }

    fn read(&self, columns: &[Sql]) -> Json {
        match columns[0] {
            Sql::Integer(ms) => json!(format_datetime(ms)),
            _ => Json::Null,
        }
    }

    fn schema(&self) -> Json {
        let mut s =
            json!({"type": "string", "format": "date-time", "example": "2026-12-31T09:00:00.000Z"});
        bounds_schema(&mut s, &self.options);
        s
    }

    fn ops(&self) -> &'static [Op] {
        ORDERED_OPS
    }

    fn filter(&self, raw: &str) -> Result<Sql, FieldError> {
        parse_datetime(raw)
            .map(Sql::Integer)
            .map_err(FieldError::invalid)
    }
}
