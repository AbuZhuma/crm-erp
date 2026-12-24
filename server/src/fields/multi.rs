//! `core.multi`: several options from a fixed list. Stored as a JSON list of option IDs
//! in the order of the options, so the same set is always the same value. The filter
//! `contains:<option>` finds records that have the option. With `open`, people's own
//! values may be listed too; they follow the options, in alphabetical order.

use rusqlite::types::Value as Sql;
use serde_json::{json, Value as Json};

use super::choice::{checked_options, find_value, value_schema};
use super::{Choice, Column, FieldError, FieldType, Op, Options, TEXT_COLUMN};

const MULTI_OPS: &[Op] = &[Op::Contains, Op::Empty, Op::NotEmpty];

struct Multi {
    options: Vec<Choice>,
    open: bool,
}

pub fn multi(o: &Options) -> Result<Box<dyn FieldType>, String> {
    o.allow(&["options", "open"])?;
    Ok(Box::new(Multi {
        options: checked_options(o)?,
        open: o.open == Some(true),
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
            find_value(&self.options, self.open, id)?;
            if picked.contains(&id.as_str()) {
                return Err(FieldError::invalid(format!("`{id}` is listed twice")));
            }
            picked.push(id.as_str());
        }
        let mut ordered: Vec<&str> = self
            .options
            .iter()
            .map(|o| o.id.as_str())
            .filter(|id| picked.contains(id))
            .collect();
        let mut own: Vec<&str> = picked
            .iter()
            .copied()
            .filter(|v| !self.options.iter().any(|o| o.id == *v))
            .collect();
        own.sort_unstable();
        ordered.extend(own);
        Ok(vec![Sql::Text(json!(ordered).to_string())])
    }

    fn read(&self, columns: &[Sql]) -> Json {
        match &columns[0] {
            Sql::Text(s) => serde_json::from_str(s).unwrap_or(Json::Null),
            _ => Json::Null,
        }
    }

    fn schema(&self) -> Json {
        let item = value_schema(&self.options, self.open);
        let example = item["example"].clone();
        json!({
            "type": "array",
            "items": item,
            "uniqueItems": true,
            "example": [example],
        })
    }

    fn ops(&self) -> &'static [Op] {
        MULTI_OPS
    }

    fn filter(&self, raw: &str) -> Result<Sql, FieldError> {
        find_value(&self.options, self.open, raw)?;
        Ok(Sql::Text(needle(raw)))
    }
}
