//! `core.ref`: a link to a record of a schema, or of any schema that implements an
//! interface (`target`). Here only the form of the ID is checked; that the record exists,
//! is in the same workspace and fits the target is checked by the command (it needs the
//! database).

use rusqlite::types::Value as Sql;
use serde_json::{json, Value as Json};

use super::{Column, FieldError, FieldType, Op, Options, EQUALITY_OPS, TEXT_COLUMN};

struct Reference {
    target: String,
}

pub fn reference(o: &Options) -> Result<Box<dyn FieldType>, String> {
    o.allow(&["target"])?;
    let target = o
        .target
        .clone()
        .ok_or("`target` is missing: a schema or interface ID")?;
    Ok(Box::new(Reference { target }))
}

/// A record ID: a UUID in its canonical lowercase form.
pub fn parse_id(s: &str) -> Result<String, FieldError> {
    match uuid::Uuid::try_parse(s) {
        Ok(id) if id.hyphenated().to_string() == s => Ok(s.to_string()),
        _ => Err(FieldError::invalid("expected a record ID")),
    }
}

impl FieldType for Reference {
    fn columns(&self) -> &'static [Column] {
        TEXT_COLUMN
    }

    fn write(&self, value: &Json) -> Result<Vec<Sql>, FieldError> {
        let Json::String(s) = value else {
            return Err(FieldError::invalid("expected a record ID"));
        };
        Ok(vec![Sql::Text(parse_id(s)?)])
    }

    fn read(&self, columns: &[Sql]) -> Json {
        match &columns[0] {
            Sql::Text(s) => Json::String(s.clone()),
            _ => Json::Null,
        }
    }

    fn schema(&self) -> Json {
        json!({
            "type": "string",
            "format": "uuid",
            "description": format!("ID of a `{}` record", self.target),
            "example": "0193d2a4-7c1e-7b3a-9f00-3c2d1e0f4a5b",
        })
    }

    fn ops(&self) -> &'static [Op] {
        EQUALITY_OPS
    }

    fn filter(&self, raw: &str) -> Result<Sql, FieldError> {
        parse_id(raw).map(Sql::Text)
    }

    fn target(&self) -> Option<&str> {
        Some(&self.target)
    }
}
