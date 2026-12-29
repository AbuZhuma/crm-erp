//! `core.text` (one line) and `core.long_text` (several lines). Length counts characters,
//! not bytes.

use regex::Regex;
use rusqlite::types::Value as Sql;
use serde_json::{json, Value as Json};

use super::{Column, FieldError, FieldType, Op, Options, TEXT_COLUMN};

const TEXT_MAX: u32 = 10_000;
const TEXT_DEFAULT_MAX: u32 = 1_000;
const LONG_MAX: u32 = 1_000_000;
const LONG_DEFAULT_MAX: u32 = 100_000;

const TEXT_OPS: &[Op] = &[
    Op::Eq,
    Op::Ne,
    Op::Lt,
    Op::Lte,
    Op::Gt,
    Op::Gte,
    Op::Empty,
    Op::NotEmpty,
    Op::Contains,
];

struct Text {
    long: bool,
    min_len: u32,
    max_len: u32,
    pattern: Option<Regex>,
    pattern_src: Option<String>,
}

/// A link template: `https://` and one `{}` where the value goes.
fn link_ok(link: &str) -> Result<(), String> {
    if link.starts_with("https://") && link.matches("{}").count() == 1 && link.len() <= 500 {
        Ok(())
    } else {
        Err("link: an https:// address with one {} for the value".into())
    }
}

fn limits(o: &Options, cap: u32, default_max: u32) -> Result<(u32, u32), String> {
    let max = o.max_len.unwrap_or(default_max);
    let min = o.min_len.unwrap_or(0);
    if max == 0 || max > cap {
        return Err(format!("max_len must be 1..={cap}"));
    }
    if min > max {
        return Err("min_len is above max_len".into());
    }
    Ok((min, max))
}

pub fn text(o: &Options) -> Result<Box<dyn FieldType>, String> {
    o.allow(&["min_len", "max_len", "pattern", "link"])?;
    if let Some(link) = &o.link {
        link_ok(link)?;
    }
    let (min_len, max_len) = limits(o, TEXT_MAX, TEXT_DEFAULT_MAX)?;
    let pattern = match &o.pattern {
        Some(p) => Some(Regex::new(&format!("^(?:{p})$")).map_err(|e| format!("pattern: {e}"))?),
        None => None,
    };
    Ok(Box::new(Text {
        long: false,
        min_len,
        max_len,
        pattern,
        pattern_src: o.pattern.clone(),
    }))
}

pub fn long_text(o: &Options) -> Result<Box<dyn FieldType>, String> {
    o.allow(&["min_len", "max_len", "notebook", "reading"])?;
    let (min_len, max_len) = limits(o, LONG_MAX, LONG_DEFAULT_MAX)?;
    Ok(Box::new(Text {
        long: true,
        min_len,
        max_len,
        pattern: None,
        pattern_src: None,
    }))
}

impl FieldType for Text {
    fn columns(&self) -> &'static [Column] {
        TEXT_COLUMN
    }

    fn write(&self, value: &Json) -> Result<Vec<Sql>, FieldError> {
        let Json::String(s) = value else {
            return Err(FieldError::invalid("expected text"));
        };
        if s.contains('\0') {
            return Err(FieldError::invalid("text contains a NUL character"));
        }
        if !self.long && (s.contains('\n') || s.contains('\r')) {
            return Err(FieldError::invalid("one line only"));
        }
        let len = s.chars().count();
        if len > self.max_len as usize {
            return Err(FieldError::new(
                "too_long",
                format!("at most {} characters", self.max_len),
            ));
        }
        if len < self.min_len as usize {
            return Err(FieldError::new(
                "too_short",
                format!("at least {} characters", self.min_len),
            ));
        }
        if let Some(re) = &self.pattern {
            if !re.is_match(s) {
                return Err(FieldError::new("pattern", "does not match the pattern"));
            }
        }
        Ok(vec![Sql::Text(s.clone())])
    }

    fn read(&self, columns: &[Sql]) -> Json {
        match &columns[0] {
            Sql::Text(s) => Json::String(s.clone()),
            _ => Json::Null,
        }
    }

    fn schema(&self) -> Json {
        let mut s = json!({
            "type": "string",
            "maxLength": self.max_len,
            "example": if self.long { "Line one\nLine two" } else { "Text" },
        });
        if self.min_len > 0 {
            s["minLength"] = json!(self.min_len);
        }
        if let Some(p) = &self.pattern_src {
            s["pattern"] = json!(format!("^(?:{p})$"));
        }
        s
    }

    fn ops(&self) -> &'static [Op] {
        TEXT_OPS
    }

    fn filter(&self, raw: &str) -> Result<Sql, FieldError> {
        Ok(Sql::Text(raw.to_string()))
    }
}
