//! `core.bool`: yes or no, stored as 0 / 1.

use rusqlite::types::Value as Sql;
use serde_json::{json, Value as Json};

use super::{Column, FieldError, FieldType, Op, Options, EQUALITY_OPS, INTEGER_COLUMN};

struct Boolean;

pub fn boolean(o: &Options) -> Result<Box<dyn FieldType>, String> {
    o.allow(&[])?;
    Ok(Box::new(Boolean))
}

impl FieldType for Boolean {
    fn columns(&self) -> &'static [Column] {
        INTEGER_COLUMN
    }

    fn write(&self, value: &Json) -> Result<Vec<Sql>, FieldError> {
        match value {
            Json::Bool(b) => Ok(vec![Sql::Integer(i64::from(*b))]),
            _ => Err(FieldError::invalid("expected true or false")),
        }
    }

    fn read(&self, columns: &[Sql]) -> Json {
        match columns[0] {
            Sql::Integer(n) => json!(n != 0),
            _ => Json::Null,
        }
    }

    fn schema(&self) -> Json {
        json!({"type": "boolean", "example": true})
    }

    fn ops(&self) -> &'static [Op] {
        EQUALITY_OPS
    }

    fn filter(&self, raw: &str) -> Result<Sql, FieldError> {
        match raw {
            "true" => Ok(Sql::Integer(1)),
            "false" => Ok(Sql::Integer(0)),
            _ => Err(FieldError::invalid("expected true or false")),
        }
    }
}
