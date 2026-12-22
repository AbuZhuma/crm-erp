//! `core.integer`, `core.decimal` and `core.duration`. Decimals are stored as integers
//! scaled by 10^scale and travel as strings ("12.50"), so no value ever passes through a
//! float.

use rusqlite::types::Value as Sql;
use serde_json::{json, Value as Json};

use super::{Column, FieldError, FieldType, Op, Options, INTEGER_COLUMN, ORDERED_OPS};

pub const MAX_SCALE: u32 = 12;

/// "-12.5" at scale 2 → -1250. Digits only, an optional leading minus and one point; more
/// fraction digits than the scale is an error, never a rounding.
pub fn parse_decimal(s: &str, scale: u32) -> Result<i64, String> {
    let (negative, digits) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s),
    };
    let (int, frac) = digits.split_once('.').unwrap_or((digits, ""));
    let digits_ok = |p: &str| p.bytes().all(|b| b.is_ascii_digit());
    if int.is_empty()
        || !digits_ok(int)
        || !digits_ok(frac)
        || (digits.contains('.') && frac.is_empty())
    {
        return Err(format!("`{s}` is not a decimal number"));
    }
    if frac.len() > scale as usize {
        return Err(format!("at most {scale} digits after the point"));
    }
    let mut value: i128 = 0;
    for b in int.bytes().chain(frac.bytes()) {
        value = value * 10 + i128::from(b - b'0');
        if value > i128::from(i64::MAX) {
            return Err("number is too large".into());
        }
    }
    for _ in frac.len()..scale as usize {
        value *= 10;
        if value > i128::from(i64::MAX) {
            return Err("number is too large".into());
        }
    }
    let value = i64::try_from(value).map_err(|_| "number is too large".to_string())?;
    Ok(if negative { -value } else { value })
}

/// -1250 at scale 2 → "-12.50".
pub fn format_decimal(value: i64, scale: u32) -> String {
    if scale == 0 {
        return value.to_string();
    }
    let sign = if value < 0 { "-" } else { "" };
    let abs = value.unsigned_abs();
    let div = 10u64.pow(scale);
    format!(
        "{sign}{}.{:0width$}",
        abs / div,
        abs % div,
        width = scale as usize
    )
}

fn int_option(v: &Option<Json>, name: &str) -> Result<Option<i64>, String> {
    match v {
        None => Ok(None),
        Some(Json::Number(n)) if n.is_i64() => Ok(n.as_i64()),
        Some(_) => Err(format!("`{name}` must be an integer")),
    }
}

pub(super) fn check_range(
    value: i64,
    min: Option<i64>,
    max: Option<i64>,
    show: impl Fn(i64) -> String,
) -> Result<(), FieldError> {
    if let Some(min) = min.filter(|m| value < *m) {
        return Err(FieldError::new(
            "too_small",
            format!("at least {}", show(min)),
        ));
    }
    if let Some(max) = max.filter(|m| value > *m) {
        return Err(FieldError::new(
            "too_large",
            format!("at most {}", show(max)),
        ));
    }
    Ok(())
}

fn range_schema(s: &mut Json, min: Option<i64>, max: Option<i64>) {
    if let Some(min) = min {
        s["minimum"] = json!(min);
    }
    if let Some(max) = max {
        s["maximum"] = json!(max);
    }
}

// ---- integer and duration --------------------------------------------------------------

struct Integer {
    min: Option<i64>,
    max: Option<i64>,
    /// `core.duration`: whole seconds, never negative.
    seconds: bool,
}

fn integer_type(o: &Options, seconds: bool) -> Result<Box<dyn FieldType>, String> {
    o.allow(&["min", "max"])?;
    let mut min = int_option(&o.min, "min")?;
    let max = int_option(&o.max, "max")?;
    if seconds {
        if min.is_some_and(|m| m < 0) {
            return Err("a duration cannot be negative".into());
        }
        min = Some(min.unwrap_or(0));
    }
    if let (Some(a), Some(b)) = (min, max) {
        if a > b {
            return Err("min is above max".into());
        }
    }
    Ok(Box::new(Integer { min, max, seconds }))
}

pub fn integer(o: &Options) -> Result<Box<dyn FieldType>, String> {
    integer_type(o, false)
}

pub fn duration(o: &Options) -> Result<Box<dyn FieldType>, String> {
    integer_type(o, true)
}

impl FieldType for Integer {
    fn columns(&self) -> &'static [Column] {
        INTEGER_COLUMN
    }

    fn write(&self, value: &Json) -> Result<Vec<Sql>, FieldError> {
        let n = match value {
            Json::Number(n) if n.is_i64() => n.as_i64().unwrap_or_default(),
            _ if self.seconds => return Err(FieldError::invalid("expected whole seconds")),
            _ => return Err(FieldError::invalid("expected a whole number")),
        };
        check_range(n, self.min, self.max, |v| v.to_string())?;
        Ok(vec![Sql::Integer(n)])
    }

    fn read(&self, columns: &[Sql]) -> Json {
        match columns[0] {
            Sql::Integer(n) => json!(n),
            _ => Json::Null,
        }
    }

    fn schema(&self) -> Json {
        let mut s = json!({"type": "integer", "example": if self.seconds { 3600 } else { 42 }});
        if self.seconds {
            s["description"] = json!("seconds");
        }
        range_schema(&mut s, self.min, self.max);
        s
    }

    fn ops(&self) -> &'static [Op] {
        ORDERED_OPS
    }

    fn filter(&self, raw: &str) -> Result<Sql, FieldError> {
        raw.parse::<i64>()
            .map(Sql::Integer)
            .map_err(|_| FieldError::invalid("expected a whole number"))
    }
}

// ---- decimal ---------------------------------------------------------------------------

struct Decimal {
    scale: u32,
    min: Option<i64>,
    max: Option<i64>,
}

pub fn scale_option(o: &Options, default: u32) -> Result<u32, String> {
    let scale = o.scale.unwrap_or(default);
    if scale > MAX_SCALE {
        return Err(format!("scale must be 0..={MAX_SCALE}"));
    }
    Ok(scale)
}

pub(super) fn decimal_option(
    v: &Option<Json>,
    name: &str,
    scale: u32,
) -> Result<Option<i64>, String> {
    match v {
        None => Ok(None),
        Some(Json::String(s)) => parse_decimal(s, scale)
            .map(Some)
            .map_err(|e| format!("{name}: {e}")),
        Some(_) => Err(format!("`{name}` must be a string like \"10.5\"")),
    }
}

pub fn decimal(o: &Options) -> Result<Box<dyn FieldType>, String> {
    o.allow(&["scale", "min", "max"])?;
    let scale = scale_option(o, 2)?;
    let min = decimal_option(&o.min, "min", scale)?;
    let max = decimal_option(&o.max, "max", scale)?;
    if let (Some(a), Some(b)) = (min, max) {
        if a > b {
            return Err("min is above max".into());
        }
    }
    Ok(Box::new(Decimal { scale, min, max }))
}

/// A decimal from the API: a string, or a JSON integer for convenience. Fractions as JSON
/// numbers are refused: they would have passed through a float.
pub fn decimal_value(value: &Json, scale: u32) -> Result<i64, FieldError> {
    match value {
        Json::String(s) => parse_decimal(s, scale).map_err(FieldError::invalid),
        Json::Number(n) if n.is_i64() => {
            parse_decimal(&n.to_string(), scale).map_err(FieldError::invalid)
        }
        _ => Err(FieldError::invalid(
            "expected a decimal as a string, like \"12.50\"",
        )),
    }
}

impl FieldType for Decimal {
    fn columns(&self) -> &'static [Column] {
        INTEGER_COLUMN
    }

    fn write(&self, value: &Json) -> Result<Vec<Sql>, FieldError> {
        let n = decimal_value(value, self.scale)?;
        check_range(n, self.min, self.max, |v| format_decimal(v, self.scale))?;
        Ok(vec![Sql::Integer(n)])
    }

    fn read(&self, columns: &[Sql]) -> Json {
        match columns[0] {
            Sql::Integer(n) => json!(format_decimal(n, self.scale)),
            _ => Json::Null,
        }
    }

    fn schema(&self) -> Json {
        let mut s = json!({
            "type": "string",
            "pattern": if self.scale == 0 { "^-?[0-9]+$".to_string() } else { format!("^-?[0-9]+(\\.[0-9]{{1,{}}})?$", self.scale) },
            "example": format_decimal(1250 * 10i64.pow(self.scale) / 100, self.scale),
            "description": format!("decimal, {} digits after the point", self.scale),
        });
        if let Some(min) = self.min {
            s["x-minimum"] = json!(format_decimal(min, self.scale));
        }
        if let Some(max) = self.max {
            s["x-maximum"] = json!(format_decimal(max, self.scale));
        }
        s
    }

    fn ops(&self) -> &'static [Op] {
        ORDERED_OPS
    }

    fn filter(&self, raw: &str) -> Result<Sql, FieldError> {
        parse_decimal(raw, self.scale)
            .map(Sql::Integer)
            .map_err(FieldError::invalid)
    }
}
