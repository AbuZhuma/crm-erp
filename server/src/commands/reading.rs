//! A long text to read on a page of its own, such as a lesson (docs/089): the record's
//! name and the text, for whoever may read the record and see the field.

use rusqlite::Connection;
use serde_json::Value as Json;

use super::access::{self, Need};
use super::{records as record_cmds, Caller, Env};
use crate::error::ApiError;
use crate::fields::Field;

pub struct Reading {
    /// The record's name: its first short text and its `title`, as the interface names it.
    pub name: String,
    /// The field's title.
    pub field: String,
    /// Markdown.
    pub text: String,
}

const TEXT: &str = "core.text";
const LONG_TEXT: &str = "core.long_text";

pub fn text(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    record: &str,
    field: &str,
    lang: &str,
) -> Result<Reading, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    let (t, mut rec) = record_cmds::find(conn, &env.reg, &a, record)?;
    a.cut_record(&mut rec, &a.hidden(&t.coll.id, &t.schema, &t.coll.fields));
    let fields: Vec<(&Field, &serde_json::Map<String, Json>)> = t
        .schema
        .fields
        .iter()
        .map(|f| (f, &rec.fields))
        .chain(t.user_fields.iter().map(|f| (f, &rec.extra)))
        .collect();
    let value = |f: &Field, values: &serde_json::Map<String, Json>| {
        values
            .get(&f.def.id)
            .and_then(Json::as_str)
            .map(str::to_string)
    };
    let missing = || ApiError::not_found("field");
    let (def, values) = fields
        .iter()
        .find(|(f, _)| f.def.id == field && f.def.type_id == LONG_TEXT)
        .ok_or_else(missing)?;
    let text = value(def, values)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(missing)?;
    // The interface's name of a record: its required short text, else its first one.
    let texts = || fields.iter().filter(|(f, _)| f.def.type_id == TEXT);
    let first = texts()
        .find(|(f, _)| f.def.required)
        .or_else(|| texts().next());
    let titled = fields.iter().find(|(f, _)| f.def.id == "title");
    let mut parts: Vec<String> = Vec::new();
    for (f, values) in [first, titled].into_iter().flatten() {
        if let Some(v) = value(f, values).filter(|v| !v.is_empty() && !parts.contains(v)) {
            parts.push(v);
        }
    }
    Ok(Reading {
        name: parts.join(" · "),
        field: def.def.title.get(lang).to_string(),
        text,
    })
}
