//! A table as a file (docs/023, docs/032): the columns a person sees, with the filters
//! and order of the list API, only fields they may read. CSV goes out as rows are read, a
//! page at a time; Excel is built whole (export_sheet.rs). A view may offer its own CSV
//! format, such as the dictionary's "for Anki".

use std::collections::HashMap;

use rusqlite::Connection;
use serde_json::Value as Json;

use super::access::{self, Need};
use super::{list, values, Caller, Env};
use crate::access::atoms::RECORDS_READ;
use crate::access::Scope;
use crate::db::{members, now_ms};
use crate::error::ApiError;
use crate::fields::Field;
use crate::views::META_COLUMNS;

pub const MAX_ROWS: usize = 50_000;
const PAGE: &str = "500";
/// Bytes gathered before a piece is handed on.
const CHUNK: usize = 64 * 1024;

/// List parameters the export sets itself.
const OWN_PARAMS: &[&str] = &["limit", "cursor", "fields", "count"];

pub(super) enum Kind {
    /// A field, and whether it is a user field of the table (kept in `extra`).
    Field(Box<Field>, bool),
    Meta(&'static str),
}

pub(super) struct Column {
    pub(super) title: String,
    pub(super) kind: Kind,
}

/// The file a plan writes; only its name tells, the route picks the writer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Csv,
    Xlsx,
}

/// What one export writes, checked before the first byte is sent.
pub struct Plan {
    ws: String,
    coll: String,
    pub filename: String,
    pub(super) table: String,
    pub(super) columns: Vec<Column>,
    header: bool,
    separator: char,
    pub(super) lang: String,
    members: HashMap<String, String>,
    params: Vec<(String, String)>,
}

fn bad(code: &'static str, message: impl Into<String>, param: &str) -> ApiError {
    ApiError::bad_request(code, message).field(param)
}

/// Parameters: those of the list API (`f.<field>`, `sort`, `deleted`), `columns=a,b` or
/// `view=<view ID>` for the view's own format, `header=false` and `separator=;|tab` for a
/// block's own format (docs/070), and `format=csv|xlsx`.
pub fn plan(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    coll_id: &str,
    params: &[(String, String)],
) -> Result<Plan, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    a.find_collection(coll_id)?;
    a.require(RECORDS_READ, &Scope::Collection(coll_id.to_string()))?;
    let t = values::load(conn, &env.reg, ws, coll_id)?;
    let hidden = a.hidden(coll_id, &t.schema, &t.coll.fields);
    let lang = caller.user.lang.clone().unwrap_or_else(|| "ru".into());
    let (mut wanted, mut header, mut separator) = (None::<Vec<String>>, true, ',');
    let mut format = Format::Csv;
    let mut rest = Vec::new();
    for (k, v) in params {
        match k.as_str() {
            "columns" => {
                wanted = Some(
                    v.split(',')
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .collect(),
                )
            }
            "view" => {
                let x = env
                    .reg
                    .views
                    .get(v)
                    .filter(|view| t.schema.fits(&view.requires))
                    .and_then(|view| view.export.as_ref())
                    .ok_or_else(|| {
                        bad(
                            "unknown_format",
                            "the view has no CSV format for this table",
                            "view",
                        )
                    })?;
                wanted = Some(x.columns.clone());
                header = x.header;
                separator = x.separator.chars().next().unwrap_or(',');
            }
            "header" => {
                header = match v.as_str() {
                    "true" => true,
                    "false" => false,
                    _ => return Err(bad("invalid_parameter", "true or false", "header")),
                }
            }
            "separator" => {
                separator = match v.as_str() {
                    "," => ',',
                    ";" => ';',
                    "tab" | "\t" => '\t',
                    _ => return Err(bad("invalid_parameter", "`,`, `;` or `tab`", "separator")),
                }
            }
            "format" => {
                format = match v.as_str() {
                    "csv" => Format::Csv,
                    "xlsx" => Format::Xlsx,
                    _ => return Err(bad("unknown_format", "csv or xlsx", "format")),
                }
            }
            k if OWN_PARAMS.contains(&k) => {
                return Err(bad("unknown_parameter", "the export pages itself", k))
            }
            _ => rest.push((k.clone(), v.clone())),
        }
    }
    let field = |id: &str| -> Option<Kind> {
        if hidden.hides(id) {
            return None;
        }
        let (f, extra) = match t.schema.field(id) {
            Some(f) => (f, false),
            None => (t.user_fields.iter().find(|f| f.id() == id)?, true),
        };
        Field::new(f.def.clone())
            .ok()
            .map(|f| Kind::Field(Box::new(f), extra))
    };
    let ids = wanted.unwrap_or_else(|| {
        let all = t.schema.fields.iter().chain(t.user_fields.iter());
        all.filter(|f| !hidden.hides(f.id()))
            .map(|f| f.id().to_string())
            .collect()
    });
    let mut columns = Vec::new();
    for id in ids {
        let meta = META_COLUMNS.iter().find(|m| **m == id);
        let kind = match (meta, field(&id)) {
            (Some(m), _) => Kind::Meta(m),
            (None, Some(k)) => k,
            (None, None) => {
                return Err(bad(
                    "unknown_field",
                    format!("no column `{id}` to export"),
                    "columns",
                ))
            }
        };
        let title = match &kind {
            Kind::Field(f, _) => f.def.title.get(&lang).to_string(),
            Kind::Meta(m) => meta_title(m, &lang).to_string(),
        };
        columns.push(Column { title, kind });
    }
    if columns.is_empty() {
        return Err(bad("invalid_columns", "at least one column", "columns"));
    }
    let members = members::list(conn, ws, now_ms())?
        .into_iter()
        .map(|m| (m.id, m.user.username))
        .collect();
    // Checked now, so a wrong filter is an error and not an empty file.
    let mut probe = rest.clone();
    probe.push(("limit".into(), "1".into()));
    list::records(conn, env, caller, ws, coll_id, &probe)?;
    Ok(Plan {
        ws: ws.to_string(),
        coll: coll_id.to_string(),
        filename: format!(
            "{}.{}",
            t.coll.name,
            if format == Format::Xlsx {
                "xlsx"
            } else {
                "csv"
            }
        ),
        table: t.coll.name.clone(),
        columns,
        header,
        separator,
        lang,
        members,
        params: rest,
    })
}

fn meta_title(m: &str, lang: &str) -> &'static str {
    match (m, lang) {
        ("@owner", "en") => "Owner",
        ("@owner", _) => "Владелец",
        ("@created_at", "en") => "Created",
        ("@created_at", _) => "Создана",
        (_, "en") => "Changed",
        _ => "Изменена",
    }
}

/// Every row of the plan, up to [`MAX_ROWS`], a page at a time; `row` returns false to stop.
pub(super) fn each(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    plan: &Plan,
    mut row: impl FnMut(&Json) -> bool,
) -> Result<(), ApiError> {
    let (mut cursor, mut rows) = (None::<String>, 0);
    loop {
        let mut p = plan.params.clone();
        p.push(("limit".into(), PAGE.into()));
        if let Some(c) = &cursor {
            p.push(("cursor".into(), c.clone()));
        }
        let page = list::records(conn, env, caller, &plan.ws, &plan.coll, &p)?;
        for item in &page.items {
            if rows == MAX_ROWS {
                return Ok(());
            }
            rows += 1;
            if !row(item) {
                return Ok(());
            }
        }
        cursor = page.next_cursor;
        if cursor.is_none() {
            return Ok(());
        }
    }
}

/// Write the CSV in pieces of about 64 KB; `send` returns false once nobody listens.
pub fn write(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    plan: &Plan,
    mut send: impl FnMut(String) -> bool,
) -> Result<(), ApiError> {
    let mut buf = String::new();
    if plan.header {
        // A byte order mark, so spreadsheets read the text as UTF-8.
        buf.push('\u{feff}');
        let titles: Vec<&str> = plan.columns.iter().map(|c| c.title.as_str()).collect();
        line(
            &mut buf,
            plan.separator,
            titles.into_iter().map(|s| (s, false)),
        );
    }
    let mut listening = true;
    each(conn, env, caller, plan, |item| {
        let cells: Vec<(String, bool)> = plan.columns.iter().map(|c| cell(plan, c, item)).collect();
        line(
            &mut buf,
            plan.separator,
            cells.iter().map(|(s, t)| (s.as_str(), *t)),
        );
        if buf.len() >= CHUNK {
            listening = send(std::mem::take(&mut buf));
        }
        listening
    })?;
    if listening && !buf.is_empty() {
        send(buf);
    }
    Ok(())
}

/// One line; a cell is quoted when it holds the separator, a quote or a line break.
pub(super) fn line<'a>(buf: &mut String, sep: char, cells: impl Iterator<Item = (&'a str, bool)>) {
    for (n, (text, typed)) in cells.enumerate() {
        if n > 0 {
            buf.push(sep);
        }
        // A text a spreadsheet would read as a formula is kept as text.
        let guard = typed && text.starts_with(['=', '+', '-', '@']);
        let quote = text.contains([sep, '"', '\n', '\r']);
        if quote {
            buf.push('"');
        }
        if guard {
            buf.push('\'');
        }
        buf.push_str(&text.replace('"', "\"\""));
        if quote {
            buf.push('"');
        }
    }
    buf.push_str("\r\n");
}

/// A cell's text and whether it is free text. Dates, times and money stay as stored.
pub(super) fn cell(plan: &Plan, c: &Column, item: &Json) -> (String, bool) {
    let (f, extra) = match &c.kind {
        Kind::Meta("@owner") => return (member(plan, &item["owner"]), false),
        Kind::Meta(m) => return (plain(&item[&m[1..]]), false),
        Kind::Field(f, extra) => (f, *extra),
    };
    let source = if extra { "extra" } else { "fields" };
    let v = &item[source][f.id()];
    if v.is_null() {
        return (String::new(), false);
    }
    let title = |id: &str| -> String {
        let list = f.def.options.options.as_deref().unwrap_or_default();
        list.iter()
            .find(|o| o.id == id)
            .map_or(id.to_string(), |o| o.title.get(&plan.lang).to_string())
    };
    let text = match f.def.type_id.as_str() {
        "core.choice" => title(v.as_str().unwrap_or_default()),
        "core.multi" => v
            .as_array()
            .map(|l| {
                l.iter()
                    .map(|x| title(x.as_str().unwrap_or_default()))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default(),
        "core.member" => member(plan, v),
        "core.file" => v
            .as_array()
            .map(|l| {
                l.iter()
                    .filter_map(|f| f["name"].as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default(),
        "core.money" => format!("{} {}", plain(&v["amount"]), plain(&v["currency"])),
        "core.bool" => match (v.as_bool(), plan.lang.as_str()) {
            (Some(true), "en") => "yes".into(),
            (Some(true), _) => "да".into(),
            (_, "en") => "no".into(),
            _ => "нет".into(),
        },
        _ => plain(v),
    };
    let free = matches!(f.def.type_id.as_str(), "core.text" | "core.long_text");
    (text, free)
}

fn plain(v: &Json) -> String {
    match v {
        Json::String(s) => s.clone(),
        Json::Null => String::new(),
        other => other.to_string(),
    }
}

fn member(plan: &Plan, v: &Json) -> String {
    let id = v.as_str().unwrap_or_default();
    plan.members
        .get(id)
        .cloned()
        .unwrap_or_else(|| id.to_string())
}

#[cfg(test)]
mod tests {
    use super::line;

    fn one(cells: &[(&str, bool)], sep: char) -> String {
        let mut s = String::new();
        line(&mut s, sep, cells.iter().copied());
        s
    }

    #[test]
    fn quotes_only_what_needs_it() {
        assert_eq!(one(&[("a", true), ("b c", true)], ','), "a,b c\r\n");
        assert_eq!(
            one(&[("a,b", true), ("say \"hi\"", true)], ','),
            "\"a,b\",\"say \"\"hi\"\"\"\r\n"
        );
        assert_eq!(
            one(&[("a,b", true), ("two\nlines", true)], ';'),
            "a,b;\"two\nlines\"\r\n"
        );
    }

    #[test]
    fn text_that_looks_like_a_formula_stays_text() {
        assert_eq!(
            one(&[("=SUM(A1)", true), ("-5", false)], ','),
            "'=SUM(A1),-5\r\n"
        );
    }
}
