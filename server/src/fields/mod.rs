//! Field types: how a value is checked, stored in SQLite, read back, described for the
//! API reference and compared in filters. Types are code; schemas in package files pick a
//! type by ID (`core.text`) and set its options.
//!
//! A value travels as JSON in the API and as one or more SQLite columns. `null` (and an
//! empty string) means "no value" and is handled here, before a type sees anything, so a
//! type only deals with real values.

mod boolean;
mod choice;
mod clock;
pub mod convert;
mod currency;
mod def;
pub mod file;
mod member;
mod money;
mod multi;
mod number;
mod reference;
pub mod relative;
pub mod repeat;
mod text;
mod time;

pub use def::{name_ok, Choice, FieldDef, I18n, Options, Title};
pub use member::ME;
pub use money::currencies;
pub use number::{format_decimal, parse_decimal};
pub use reference::parse_id;
#[allow(unused_imports)] // read by «Сегодня» (docs/023, part 6.3)
pub use repeat::Repeat;
pub use time::format_datetime;
#[cfg(test)]
pub use time::parse_datetime;

use rusqlite::types::Value as Sql;
use serde_json::Value as Json;

/// One SQLite column of a field. The column is named `<field id><suffix>`.
pub struct Column {
    pub suffix: &'static str,
    pub sql: &'static str,
}

pub const TEXT_COLUMN: &[Column] = &[Column {
    suffix: "",
    sql: "TEXT",
}];
pub const INTEGER_COLUMN: &[Column] = &[Column {
    suffix: "",
    sql: "INTEGER",
}];

/// A value that does not fit its field. `code` is stable for API clients.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldError {
    pub code: &'static str,
    pub message: String,
}

impl FieldError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        FieldError {
            code,
            message: message.into(),
        }
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new("invalid_value", message)
    }
}

/// Comparison in a list filter: `?f.day=gte:2026-01-01`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Eq,
    Ne,
    Lt,
    Lte,
    Gt,
    Gte,
    Empty,
    NotEmpty,
    Contains,
}

impl Op {
    pub const ALL: &'static [Op] = &[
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

    pub fn name(self) -> &'static str {
        match self {
            Op::Eq => "eq",
            Op::Ne => "ne",
            Op::Lt => "lt",
            Op::Lte => "lte",
            Op::Gt => "gt",
            Op::Gte => "gte",
            Op::Empty => "empty",
            Op::NotEmpty => "notempty",
            Op::Contains => "contains",
        }
    }

    pub fn parse(s: &str) -> Option<Op> {
        Op::ALL.iter().copied().find(|op| op.name() == s)
    }

    /// `empty` and `notempty` take no value.
    pub fn takes_value(self) -> bool {
        !matches!(self, Op::Empty | Op::NotEmpty)
    }
}

/// Values with an order: numbers, dates, text.
pub const ORDERED_OPS: &[Op] = &[
    Op::Eq,
    Op::Ne,
    Op::Lt,
    Op::Lte,
    Op::Gt,
    Op::Gte,
    Op::Empty,
    Op::NotEmpty,
];
/// Values without an order: choices, references, yes/no.
pub const EQUALITY_OPS: &[Op] = &[Op::Eq, Op::Ne, Op::Empty, Op::NotEmpty];

pub trait FieldType: Send + Sync {
    /// Columns in storage order; the first one is compared and sorted on.
    fn columns(&self) -> &'static [Column];
    /// A real (non-empty) value into column values, one per column.
    fn write(&self, value: &Json) -> Result<Vec<Sql>, FieldError>;
    /// Column values (the first one is not NULL) back into the API value.
    fn read(&self, columns: &[Sql]) -> Json;
    /// JSON Schema of the API value, with an `example`.
    fn schema(&self) -> Json;
    fn ops(&self) -> &'static [Op];
    /// A filter value from the query string into the first column's value.
    fn filter(&self, raw: &str) -> Result<Sql, FieldError>;
    /// For references: the schema or interface ID the value points to.
    fn target(&self) -> Option<&str> {
        None
    }
    /// For `core.member`: the value is a member of the workspace.
    fn is_member(&self) -> bool {
        false
    }
    /// For `core.file`: the value lists uploaded files (docs/034).
    fn is_file(&self) -> bool {
        false
    }
}

type Build = fn(&Options) -> Result<Box<dyn FieldType>, String>;

/// Every field type the server knows, by ID. Packages with code add theirs here.
pub const TYPES: &[(&str, Build)] = &[
    ("core.text", text::text),
    ("core.long_text", text::long_text),
    ("core.integer", number::integer),
    ("core.decimal", number::decimal),
    ("core.money", money::money),
    ("core.currency", currency::currency),
    ("core.bool", boolean::boolean),
    ("core.date", time::date),
    ("core.datetime", time::datetime),
    ("core.duration", number::duration),
    ("core.choice", choice::choice),
    ("core.multi", multi::multi),
    ("core.ref", reference::reference),
    ("core.member", member::member),
    ("core.time", clock::clock),
    ("core.repeat", repeat::repeat),
    ("core.file", file::file),
];

pub fn build(type_id: &str, options: &Options) -> Result<Box<dyn FieldType>, String> {
    let (_, build) = TYPES
        .iter()
        .find(|(id, _)| *id == type_id)
        .ok_or_else(|| format!("unknown field type `{type_id}`"))?;
    build(options)
}

/// The least options a type needs to be built: for fields known by ID and type only.
fn least_options(type_id: &str) -> Options {
    match type_id {
        "core.choice" | "core.multi" => Options {
            options: Some(vec![Choice {
                id: "a".into(),
                title: Title::Plain("a".into()),
                closed: false,
            }]),
            ..Options::default()
        },
        "core.ref" => Options {
            target: Some("x.y".into()),
            ..Options::default()
        },
        _ => Options::default(),
    }
}

/// Filter operations of a type. They do not depend on the options, so the type is built
/// with the least options it needs.
pub fn type_ops(type_id: &str) -> Vec<&'static str> {
    build(type_id, &least_options(type_id))
        .map(|ty| ty.ops().iter().map(|o| o.name()).collect())
        .unwrap_or_default()
}

/// A field known by ID and type only, as an interface declares it. Its operations are
/// right; its filter values cannot be checked (no choice options, no reference target).
pub fn loose(id: &str, type_id: &str) -> Result<Field, String> {
    Field::new(FieldDef {
        id: id.to_string(),
        type_id: type_id.to_string(),
        title: Title::Plain(id.to_string()),
        required: false,
        index: false,
        options: least_options(type_id),
    })
}

/// "No value": JSON `null`, an empty string or an empty list.
pub fn is_empty(value: &Json) -> bool {
    match value {
        Json::Null => true,
        Json::String(s) => s.is_empty(),
        Json::Array(a) => a.is_empty(),
        _ => false,
    }
}

/// A field ready for use: its definition and its built type.
pub struct Field {
    pub def: FieldDef,
    pub ty: Box<dyn FieldType>,
}

impl Field {
    pub fn new(def: FieldDef) -> Result<Self, String> {
        let ty = build(&def.type_id, &def.options)?;
        Ok(Field { def, ty })
    }

    pub fn id(&self) -> &str {
        &self.def.id
    }

    /// Column names of this field in a schema table.
    pub fn column_names(&self) -> Vec<String> {
        self.ty
            .columns()
            .iter()
            .map(|c| format!("{}{}", self.def.id, c.suffix))
            .collect()
    }

    /// The API value into column values: `None` for "no value".
    pub fn to_columns(&self, value: &Json) -> Result<Option<Vec<Sql>>, FieldError> {
        if is_empty(value) {
            return Ok(None);
        }
        self.ty.write(value).map(Some)
    }

    /// Column values into the API value; NULL in the first column is `null`.
    pub fn value_of(&self, columns: &[Sql]) -> Json {
        match columns.first() {
            None | Some(Sql::Null) => Json::Null,
            Some(_) => self.ty.read(columns),
        }
    }

    /// The value as the server stores and returns it, for values kept in JSON (`extra`).
    pub fn canonical(&self, value: &Json) -> Result<Json, FieldError> {
        Ok(match self.to_columns(value)? {
            None => Json::Null,
            Some(cols) => self.ty.read(&cols),
        })
    }
}

#[cfg(test)]
mod tests;
