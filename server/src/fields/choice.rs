//! `core.choice`: one option from a fixed list; the option ID is stored.

use rusqlite::types::Value as Sql;
use serde_json::{json, Value as Json};

use super::def::name_ok;
use super::{Choice, Column, FieldError, FieldType, Op, Options, EQUALITY_OPS, TEXT_COLUMN};

const MAX_OPTIONS: usize = 500;

struct ChoiceType {
    options: Vec<Choice>,
}

pub fn choice(o: &Options) -> Result<Box<dyn FieldType>, String> {
    o.allow(&["options"])?;
    Ok(Box::new(ChoiceType {
        options: checked_options(o)?,
    }))
}

/// The `options` of a choice or multiple choice field, checked.
pub(super) fn checked_options(o: &Options) -> Result<Vec<Choice>, String> {
    let options = o.options.clone().unwrap_or_default();
    if options.is_empty() {
        return Err("`options` is missing or empty".into());
    }
    if options.len() > MAX_OPTIONS {
        return Err(format!("at most {MAX_OPTIONS} options"));
    }
    for (i, opt) in options.iter().enumerate() {
        if !name_ok(&opt.id) {
            return Err(format!(
                "option id `{}`: use a-z, 0-9 and _, start with a letter",
                opt.id
            ));
        }
        if options[..i].iter().any(|o| o.id == opt.id) {
            return Err(format!("option `{}` is listed twice", opt.id));
        }
    }
    Ok(options)
}

/// Is `id` one of `options`? The error lists them.
pub(super) fn find_option(options: &[Choice], id: &str) -> Result<(), FieldError> {
    if options.iter().any(|o| o.id == id) {
        Ok(())
    } else {
        let ids: Vec<&str> = options.iter().map(|o| o.id.as_str()).collect();
        Err(FieldError::new(
            "unknown_option",
            format!("`{id}` is not an option; options: {}", ids.join(", ")),
        ))
    }
}

impl ChoiceType {
    fn find(&self, id: &str) -> Result<(), FieldError> {
        find_option(&self.options, id)
    }
}

impl FieldType for ChoiceType {
    fn columns(&self) -> &'static [Column] {
        TEXT_COLUMN
    }

    fn write(&self, value: &Json) -> Result<Vec<Sql>, FieldError> {
        let Json::String(id) = value else {
            return Err(FieldError::invalid("expected an option ID"));
        };
        self.find(id)?;
        Ok(vec![Sql::Text(id.clone())])
    }

    fn read(&self, columns: &[Sql]) -> Json {
        match &columns[0] {
            Sql::Text(s) => Json::String(s.clone()),
            _ => Json::Null,
        }
    }

    fn schema(&self) -> Json {
        let ids: Vec<&str> = self.options.iter().map(|o| o.id.as_str()).collect();
        json!({"type": "string", "enum": ids, "example": ids[0]})
    }

    fn ops(&self) -> &'static [Op] {
        EQUALITY_OPS
    }

    fn filter(&self, raw: &str) -> Result<Sql, FieldError> {
        self.find(raw)?;
        Ok(Sql::Text(raw.to_string()))
    }
}
