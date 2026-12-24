//! `core.currency`: an ISO 4217 code chosen from the list, not typed (docs/027). Stored as
//! the three letters, as a text field with a pattern kept it, so changing such a field to
//! this type leaves the data as it is.

use rusqlite::types::Value as Sql;
use serde_json::{json, Value as Json};

use super::money::{currencies, currency_ok};
use super::{Column, FieldError, FieldType, Op, Options, EQUALITY_OPS, TEXT_COLUMN};

struct Currency {
    /// Only these, when the field says so.
    only: Option<Vec<String>>,
}

pub fn currency(o: &Options) -> Result<Box<dyn FieldType>, String> {
    o.allow(&["currencies"])?;
    if let Some(list) = &o.currencies {
        if list.is_empty() {
            return Err("`currencies` is empty".into());
        }
        if let Some(bad) = list.iter().find(|c| !currency_ok(c)) {
            return Err(format!("`{bad}` is not an ISO 4217 currency code"));
        }
    }
    Ok(Box::new(Currency {
        only: o.currencies.clone(),
    }))
}

impl Currency {
    fn check(&self, code: &str) -> Result<(), FieldError> {
        let allowed = match &self.only {
            Some(list) => list.iter().any(|c| c == code),
            None => currency_ok(code),
        };
        if allowed {
            Ok(())
        } else {
            Err(FieldError::new(
                "unknown_currency",
                format!("`{code}` is not a currency of this field (ISO 4217, like KGS)"),
            ))
        }
    }
}

impl FieldType for Currency {
    fn columns(&self) -> &'static [Column] {
        TEXT_COLUMN
    }

    fn write(&self, value: &Json) -> Result<Vec<Sql>, FieldError> {
        let Json::String(code) = value else {
            return Err(FieldError::invalid("expected a currency code like KGS"));
        };
        self.check(code)?;
        Ok(vec![Sql::Text(code.clone())])
    }

    fn read(&self, columns: &[Sql]) -> Json {
        match &columns[0] {
            Sql::Text(s) => Json::String(s.clone()),
            _ => Json::Null,
        }
    }

    fn schema(&self) -> Json {
        let codes: Vec<&str> = match &self.only {
            Some(list) => list.iter().map(String::as_str).collect(),
            None => currencies(),
        };
        json!({"type": "string", "enum": codes, "example": "KGS"})
    }

    fn ops(&self) -> &'static [Op] {
        EQUALITY_OPS
    }

    fn filter(&self, raw: &str) -> Result<Sql, FieldError> {
        self.check(raw)?;
        Ok(Sql::Text(raw.to_string()))
    }
}
