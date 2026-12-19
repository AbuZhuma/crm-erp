//! `core.multi`: several options from a fixed list. Stored as a JSON list of option IDs
//! in the order of the options, so the same set is always the same value. The filter
//! `contains:<option>` finds records that have the option.

use rusqlite::types::Value as Sql;
use serde_json::{json, Value as Json};

use super::choice::{checked_options, find_option};
use super::{Choice, Column, FieldError, FieldType, Op, Options, TEXT_COLUMN};

const MULTI_OPS: &[Op] = &[Op::Contains, Op::Empty, Op::NotEmpty];

struct Multi {
    options: Vec<Choice>,
}

pub fn multi(o: &Options) -> Result<Box<dyn FieldType>, String> {
    o.allow(&["options"])?;
    Ok(Box::new(Multi {
        options: checked_options(o)?,
    }))
}

/// The stored form of one option in the list: with its quotes, so `contains` finds the
/// whole ID and never a part of a longer one.
pub fn needle(id: &str) -> String {
    format!("\"{id}\"")
}

impl FieldType for Multi {
    fn columns(&self) -> &'static [Column] {
        TEXT_COLUMN
    }

    fn write(&self, value: &Json) -> Result<Vec<Sql>, FieldError> {
        let Json::Array(items) = value else {
            return Err(FieldError::invalid("expected a list of option IDs"));
        };
        let mut picked = Vec::with_capacity(items.len());
        for item in items {
            let Json::String(id) = item else {
                return Err(FieldError::invalid("expected a list of option IDs"));
            };
            find_option(&self.options, id)?;
            if picked.contains(&id.as_str()) {
                return Err(FieldError::invalid(format!("`{id}` is listed twice")));
            }
            picked.push(id.as_str());
        }
        let ordered: Vec<&str> = self
            .options
            .iter()
            .map(|o| o.id.as_str())
            .filter(|id| picked.contains(id))
            .collect();
        Ok(vec![Sql::Text(json!(ordered).to_string())])
    }

    fn read(&self, columns: &[Sql]) -> Json {
        match &columns[0] {
            Sql::Text(s) => serde_json::from_str(s).unwrap_or(Json::Null),
            _ => Json::Null,
        }
    }

    fn schema(&self) -> Json {
        let ids: Vec<&str> = self.options.iter().map(|o| o.id.as_str()).collect();
        json!({
            "type": "array",
            "items": {"type": "string", "enum": ids},
            "uniqueItems": true,
            "example": [ids[0]],
        })
    }

    fn ops(&self) -> &'static [Op] {
        MULTI_OPS
    }

    fn filter(&self, raw: &str) -> Result<Sql, FieldError> {
        find_option(&self.options, raw)?;
        Ok(Sql::Text(needle(raw)))
    }
}
