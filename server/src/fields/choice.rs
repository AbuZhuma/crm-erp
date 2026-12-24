//! `core.choice`: one option from a fixed list; the option ID is stored. With `open`,
//! a person may also give a value of their own (docs/027): it is stored as written, and
//! the list offered next time includes the values already used.

use rusqlite::types::Value as Sql;
use serde_json::{json, Value as Json};

use super::def::name_ok;
use super::{Choice, Column, FieldError, FieldType, Op, Options, EQUALITY_OPS, TEXT_COLUMN};

const MAX_OPTIONS: usize = 500;

/// The longest own value of an open choice.
pub const OWN_MAX: usize = 100;

struct ChoiceType {
    options: Vec<Choice>,
    open: bool,
}

pub fn choice(o: &Options) -> Result<Box<dyn FieldType>, String> {
    o.allow(&["options", "open"])?;
    Ok(Box::new(ChoiceType {
        options: checked_options(o)?,
        open: o.open == Some(true),
    }))
}

/// The `options` of a choice or multiple choice field, checked. An open one may have
/// none: its values are all people's own.
pub(super) fn checked_options(o: &Options) -> Result<Vec<Choice>, String> {
    let options = o.options.clone().unwrap_or_default();
    if options.is_empty() && o.open != Some(true) {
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

/// An option, or for an open choice a value of one's own: some text on one line.
pub(super) fn find_value(options: &[Choice], open: bool, v: &str) -> Result<(), FieldError> {
    if !open || options.iter().any(|o| o.id == v) {
        return find_option(options, v);
    }
    let len = v.chars().count();
    if v.trim() != v || len == 0 || len > OWN_MAX || v.chars().any(char::is_control) {
        return Err(FieldError::invalid(format!(
            "an option or a value of your own: 1 to {OWN_MAX} characters on one line, no spaces at the ends"
        )));
    }
    Ok(())
}

/// JSON Schema of one value: an option, or any short text when the choice is open.
pub(super) fn value_schema(options: &[Choice], open: bool) -> Json {
    let ids: Vec<&str> = options.iter().map(|o| o.id.as_str()).collect();
    let example = ids.first().copied().unwrap_or("Bishkek");
    if open {
        json!({"type": "string", "maxLength": OWN_MAX, "description": format!("one of {} or a value of your own", ids.join(", ")), "example": example})
    } else {
        json!({"type": "string", "enum": ids, "example": example})
    }
}

impl ChoiceType {
    fn find(&self, id: &str) -> Result<(), FieldError> {
        find_value(&self.options, self.open, id)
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
        value_schema(&self.options, self.open)
    }

    fn ops(&self) -> &'static [Op] {
        EQUALITY_OPS
    }

    fn filter(&self, raw: &str) -> Result<Sql, FieldError> {
        self.find(raw)?;
        Ok(Sql::Text(raw.to_string()))
    }
}
