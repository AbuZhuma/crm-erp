//! Values a rule or an action writes (docs/021, docs/023): constants, the time (`@now`,
//! `@today`), the record that set it off or that the button is on (`@record.<field>`,
//! `@record.id`), and texts with `{record.<field>}` and `{today}` in them. Actions also
//! have the fields of their dialog (`@input.<field>`, `{input.<field>}`) and the member
//! who pressed (`@me`) and the member whose abuzhuma login or ID is in a text field of
//! the record (`@member.<field>`).

use std::collections::HashMap;

use chrono::{TimeZone, Utc};
use chrono_tz::Tz;
use serde::Serialize;
use serde_json::{json, Map, Value as Json};

use crate::fields::format_datetime;

/// A value a rule writes: a constant, or taken from the time or the record.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Const(Json),
    Now,
    Today,
    RecordId,
    Field(String),
    /// A field of an action's dialog.
    Input(String),
    /// The member who acts: who pressed the button, or whom the rule acts as.
    Me,
    /// The active member whose abuzhuma login or ID is in a text field of the record.
    Member(String),
    /// Text with `{record.<field>}`, `{input.<field>}` and `{today}` in it.
    Text(Vec<Piece>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    Lit(String),
    Field(String),
    Input(String),
    Today,
}

impl Serialize for Value {
    /// As written in the file.
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Value::Const(v) => v.serialize(s),
            Value::Now => s.serialize_str("@now"),
            Value::Today => s.serialize_str("@today"),
            Value::RecordId => s.serialize_str("@record.id"),
            Value::Field(f) => s.serialize_str(&format!("@record.{f}")),
            Value::Input(f) => s.serialize_str(&format!("@input.{f}")),
            Value::Me => s.serialize_str("@me"),
            Value::Member(f) => s.serialize_str(&format!("@member.{f}")),
            Value::Text(pieces) => {
                let text: String = pieces
                    .iter()
                    .map(|p| match p {
                        Piece::Lit(t) => t.replace('{', "{{").replace('}', "}}"),
                        Piece::Field(f) => format!("{{record.{f}}}"),
                        Piece::Input(f) => format!("{{input.{f}}}"),
                        Piece::Today => "{today}".to_string(),
                    })
                    .collect();
                s.serialize_str(&text)
            }
        }
    }
}

impl Value {
    /// `@now`, `@today`, `@record.id`, `@record.<field>`; a string with `{…}` is a text
    /// template (`{{` and `}}` for braces themselves); anything else as it is.
    pub fn parse(v: &Json) -> Result<Self, String> {
        let Some(s) = v.as_str() else {
            return Ok(Value::Const(v.clone()));
        };
        if let Some(name) = s.strip_prefix('@') {
            return match name {
                "now" => Ok(Value::Now),
                "today" => Ok(Value::Today),
                "me" => Ok(Value::Me),
                "record.id" => Ok(Value::RecordId),
                _ => match name.split_once('.') {
                    Some(("record", f)) if !f.is_empty() => Ok(Value::Field(f.to_string())),
                    Some(("input", f)) if !f.is_empty() => Ok(Value::Input(f.to_string())),
                    Some(("member", f)) if !f.is_empty() => Ok(Value::Member(f.to_string())),
                    _ => Err(format!(
                        "`{s}`: use @now, @today, @me, @record.id, @record.<field>, @input.<field> or @member.<field>"
                    )),
                },
            };
        }
        if s.contains(['{', '}']) {
            return template(s).map(Value::Text);
        }
        Ok(Value::Const(v.clone()))
    }

    /// Fields of the dialog it reads.
    pub fn inputs(&self) -> Vec<&str> {
        match self {
            Value::Input(f) => vec![f],
            Value::Text(p) => p
                .iter()
                .filter_map(|p| match p {
                    Piece::Input(f) => Some(f.as_str()),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Fields of the record that set the rule off it reads.
    pub fn reads(&self) -> Vec<&str> {
        match self {
            Value::Field(f) | Value::Member(f) => vec![f],
            Value::Text(p) => p
                .iter()
                .filter_map(|p| match p {
                    Piece::Field(f) => Some(f.as_str()),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    pub fn needs_record(&self) -> bool {
        matches!(self, Value::RecordId) || !self.reads().is_empty()
    }

    pub fn resolve(&self, cx: &Context) -> Json {
        match self {
            Value::Const(v) => v.clone(),
            Value::Now => json!(format_datetime(cx.now)),
            Value::Today => json!(cx.today()),
            Value::RecordId => cx.record_id.map_or(Json::Null, |id| json!(id)),
            Value::Field(f) => cx.field(f).clone(),
            Value::Input(f) => cx.input(f).clone(),
            Value::Me => cx.me.map_or(Json::Null, |m| json!(m)),
            Value::Member(f) => cx
                .members
                .and_then(|m| m.get(&login_key(cx.field(f))))
                .map_or(Json::Null, |id| json!(id)),
            Value::Text(pieces) => {
                let text: String = pieces
                    .iter()
                    .map(|p| match p {
                        Piece::Lit(t) => t.clone(),
                        Piece::Today => cx.today(),
                        Piece::Field(f) => as_text(cx.field(f)),
                        Piece::Input(f) => as_text(cx.input(f)),
                    })
                    .collect();
                json!(text)
            }
        }
    }
}

fn template(s: &str) -> Result<Vec<Piece>, String> {
    let mut out = Vec::new();
    let mut lit = String::new();
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        if rest.starts_with("{{") || rest.starts_with("}}") {
            lit.push(c);
            rest = &rest[2..];
        } else if c == '{' {
            let end = rest
                .find('}')
                .ok_or_else(|| format!("`{s}`: `{{` is not closed"))?;
            let name = &rest[1..end];
            let piece = match name {
                "today" => Piece::Today,
                _ => match (name.strip_prefix("record."), name.strip_prefix("input.")) {
                    (Some(f), _) if !f.is_empty() => Piece::Field(f.to_string()),
                    (_, Some(f)) if !f.is_empty() => Piece::Input(f.to_string()),
                    _ => {
                        return Err(format!(
                            "`{s}`: `{{{name}}}` is unknown; use {{record.<field>}}, {{input.<field>}} or {{today}}"
                        ))
                    }
                },
            };
            if !lit.is_empty() {
                out.push(Piece::Lit(std::mem::take(&mut lit)));
            }
            out.push(piece);
            rest = &rest[end + 1..];
        } else if c == '}' {
            return Err(format!(
                "`{s}`: `}}` without `{{`; write `}}}}` for a brace"
            ));
        } else {
            lit.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    if !lit.is_empty() {
        out.push(Piece::Lit(lit));
    }
    Ok(out)
}

/// A field's value inside a text: text as it is, money as "12.50 KGS".
fn as_text(v: &Json) -> String {
    match v {
        Json::Null => String::new(),
        Json::String(s) => s.clone(),
        Json::Object(m) if m.contains_key("amount") => {
            let part = |k: &str| m.get(k).and_then(Json::as_str).unwrap_or_default();
            format!("{} {}", part("amount"), part("currency"))
                .trim()
                .to_string()
        }
        other => other.to_string(),
    }
}

/// How a login is looked up: logins and IDs of abuzhuma do not depend on the case.
pub fn login_key(v: &Json) -> String {
    v.as_str().unwrap_or_default().trim().to_lowercase()
}

/// What values are taken from when a rule or an action runs.
pub struct Context<'a> {
    pub now: i64,
    /// The rule's or the member's time zone: `@today` is the date there.
    pub tz: Tz,
    pub record_id: Option<&'a str>,
    pub record: Option<&'a Map<String, Json>>,
    /// The fields of an action's dialog, checked.
    pub input: Option<&'a Map<String, Json>>,
    /// The member ID `@me` stands for.
    pub me: Option<&'a str>,
    /// Active members by `login_key` of their login and of their ID, for `@member.<field>`.
    pub members: Option<&'a HashMap<String, String>>,
}

impl Context<'_> {
    pub fn today(&self) -> String {
        Utc.timestamp_millis_opt(self.now)
            .single()
            .map(|t| t.with_timezone(&self.tz).date_naive().to_string())
            .unwrap_or_default()
    }

    fn field(&self, id: &str) -> &Json {
        self.record.and_then(|r| r.get(id)).unwrap_or(&Json::Null)
    }

    fn input(&self, id: &str) -> &Json {
        self.input.and_then(|r| r.get(id)).unwrap_or(&Json::Null)
    }
}
