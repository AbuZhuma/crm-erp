//! A block's counted metrics laid out as a table (docs/027): points in time, parts of a
//! date, options or records are rows and series are columns; one value per series is a
//! row each. Goals and goal lines are rows after the data.

use std::collections::HashMap;

use rusqlite::Connection;
use serde_json::Value as Json;

use super::access::Access;
use super::export_labels::{self as labels, label_cells, label_head, Axis, Fields};
use super::export_table::{Cell, Table};
use super::widget_data::Item;
use super::Env;
use crate::error::ApiError;
use crate::i18n::Strings;

/// One counted metric of a block, ready to be written.
struct Part {
    name: String,
    unit: String,
    axis: Axis,
    /// Options of the second breakdown by ID, or none: records, named by their titles.
    split: Option<(HashMap<String, String>, bool)>,
    series: Vec<Json>,
    previous: Option<(String, String, Vec<Json>)>,
    goal: Option<String>,
}

fn cell(v: &Json, unit: &str) -> Cell {
    match v.as_str() {
        None => Cell::Empty,
        Some(text) if unit == "duration" => {
            // Seconds, an average may have decimals: shown to the second.
            text.parse::<f64>()
                .map_or(Cell::Empty, |s| Cell::Duration(s.round() as i64))
        }
        Some(text) => Cell::Number(text.to_string()),
    }
}

/// The parts of a block, in its order; items not counted become notes.
fn parts(
    conn: &Connection,
    env: &Env,
    a: &Access,
    s: &Strings,
    lang: &str,
    items: &[(String, &Item)],
    notes: &mut Vec<String>,
) -> Result<Vec<Part>, ApiError> {
    let mut tables: HashMap<String, Fields> = HashMap::new();
    let mut out = Vec::new();
    for (name, item) in items {
        let j = &item.json;
        if let Some(e) = j.get("error").and_then(Json::as_str) {
            let why = if e == "no_permission" {
                s.export_denied
            } else {
                s.export_failed
            };
            notes.push(format!("{name}: {why}"));
            continue;
        }
        let r = &j["result"];
        let coll = j["collection"].as_str().unwrap_or_default().to_string();
        if !tables.contains_key(&coll) {
            let f = Fields::load(conn, env, &a.ws.id, &coll)?;
            tables.insert(coll.clone(), f);
        }
        let fields = &tables[&coll];
        let period = r["period"]
            .as_str()
            .and_then(crate::metrics::buckets::parse_period);
        let axis = match (period, &item.def) {
            (Some(p), _) => Axis::Period(p),
            (None, Some(def)) => fields.axis(def, lang),
            (None, None) => Axis::None,
        };
        let split = item
            .def
            .as_ref()
            .and_then(|d| d.split.as_ref())
            .map(|sp| (fields.options(&sp.field, lang), fields.is_ref(&sp.field)));
        let list = |v: &Json| v.as_array().cloned().unwrap_or_default();
        let previous = r.get("previous").map(|p| {
            let text = |k: &str| p[k].as_str().unwrap_or_default().to_string();
            (text("from"), text("to"), list(&p["series"]))
        });
        out.push(Part {
            name: name.clone(),
            unit: r["unit"].as_str().unwrap_or("number").to_string(),
            axis,
            split,
            series: list(&r["series"]),
            previous,
            goal: j["goal"].as_str().map(str::to_string),
        });
    }
    Ok(out)
}

/// Records named by the parts: points of a reference, groups of a split by one.
fn record_ids(parts: &[Part]) -> Vec<String> {
    let mut ids = Vec::new();
    for p in parts {
        for s in &p.series {
            if matches!(p.axis, Axis::Field { refs: true, .. }) {
                let points = s["points"]
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or_default();
                ids.extend(
                    points
                        .iter()
                        .filter_map(|pt| pt["x"].as_str())
                        .map(String::from),
                );
            }
            if let (Some((_, true)), Some(g)) = (&p.split, s["group"].as_str()) {
                ids.push(g.to_string());
            }
        }
    }
    ids.sort();
    ids.dedup();
    ids
}

/// A column: a series of a part.
struct Column<'a> {
    name: String,
    part: &'a Part,
    points: HashMap<Option<String>, &'a Json>,
    previous: Option<HashMap<Option<String>, &'a Json>>,
}

fn points(s: &Json) -> HashMap<Option<String>, &Json> {
    let list = s["points"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    list.iter()
        .map(|p| (p["x"].as_str().map(str::to_string), &p["v"]))
        .collect()
}

fn columns<'a>(parts: &'a [Part], records: &HashMap<String, String>) -> Vec<Column<'a>> {
    let mut out = Vec::new();
    for p in parts {
        for s in &p.series {
            let group = s["group"].as_str();
            let currency = s["currency"].as_str();
            let mut name = match (group, &p.split) {
                (Some(g), Some((options, false))) => options.get(g).cloned().unwrap_or(g.into()),
                (Some(g), _) => records.get(g).cloned().unwrap_or(g.into()),
                (None, _) => p.name.clone(),
            };
            if let Some(c) = currency {
                name = format!("{name}, {c}");
            }
            if p.unit == "percent" {
                name.push_str(", %");
            }
            let previous = p.previous.as_ref().and_then(|(_, _, list)| {
                list.iter()
                    .find(|q| q["group"].as_str() == group && q["currency"].as_str() == currency)
                    .map(points)
            });
            out.push(Column {
                name,
                part: p,
                points: points(s),
                previous,
            });
        }
    }
    out
}

/// The points of the table in order: those of the first part with points, then any new.
fn keys(parts: &[Part]) -> Vec<Option<String>> {
    let mut out: Vec<Option<String>> = Vec::new();
    for p in parts.iter().filter(|p| !matches!(p.axis, Axis::None)) {
        for s in &p.series {
            let list = s["points"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default();
            for x in list.iter().map(|pt| pt["x"].as_str().map(str::to_string)) {
                if !out.contains(&x) {
                    out.push(x);
                }
            }
        }
    }
    out
}

/// The numbers of a block's items as a table; `items` pairs each with its name.
#[allow(clippy::too_many_arguments)]
pub fn of_items(
    conn: &Connection,
    env: &Env,
    a: &Access,
    s: &Strings,
    lang: &str,
    title: String,
    items: &[(String, &Item)],
    lines: &[(String, String)],
) -> Result<Table, ApiError> {
    let mut notes = Vec::new();
    let parts = parts(conn, env, a, s, lang, items, &mut notes)?;
    let records = labels::record_titles(conn, env, a, &record_ids(&parts), s)?;
    let range = items.iter().find_map(|(_, i)| {
        let r = &i.json["result"];
        Some((
            r["from"].as_str()?.to_string(),
            r["to"].as_str()?.to_string(),
        ))
    });
    let cols = columns(&parts, &records);
    let axis = parts
        .iter()
        .map(|p| &p.axis)
        .find(|a| !matches!(a, Axis::None));
    let (head, rows) = match axis {
        None => values(&cols, &parts, s),
        Some(axis) => wide(&cols, &parts, axis, s, &records, lines),
    };
    Ok(Table {
        title,
        range,
        head,
        rows,
        notes,
    })
}

fn previous_head(parts: &[Part], name: &str, s: &Strings) -> String {
    let range = parts
        .iter()
        .find_map(|p| p.previous.as_ref())
        .map(|(from, to, _)| labels::range_text(from, to, s))
        .unwrap_or_default();
    s.export_previous
        .replacen("{}", name, 1)
        .replacen("{}", &range, 1)
}

/// One value per series: a row each.
fn values(cols: &[Column], parts: &[Part], s: &Strings) -> (Vec<String>, Vec<Vec<Cell>>) {
    let compared = cols.iter().any(|c| c.previous.is_some());
    let goals = parts.iter().any(|p| p.goal.is_some());
    let mut head = vec![s.export_item.to_string(), s.export_value.to_string()];
    if compared {
        head.push(previous_head(parts, s.export_value, s));
    }
    if goals {
        head.push(s.export_goal.into());
    }
    let rows = cols
        .iter()
        .map(|c| {
            let unit = &c.part.unit;
            let one = |m: &HashMap<Option<String>, &Json>| {
                m.values().next().map_or(Cell::Empty, |v| cell(v, unit))
            };
            let mut row = vec![Cell::Text(c.name.clone()), one(&c.points)];
            if compared {
                row.push(c.previous.as_ref().map_or(Cell::Empty, one));
            }
            if goals {
                row.push(goal_cell(c.part));
            }
            row
        })
        .collect();
    (head, rows)
}

fn goal_cell(p: &Part) -> Cell {
    p.goal
        .as_ref()
        .map_or(Cell::Empty, |g| cell(&Json::String(g.clone()), &p.unit))
}

/// Points as rows, series as columns, then the goals and the goal lines.
fn wide(
    cols: &[Column],
    parts: &[Part],
    axis: &Axis,
    s: &Strings,
    records: &HashMap<String, String>,
    lines: &[(String, String)],
) -> (Vec<String>, Vec<Vec<Cell>>) {
    let labels = label_head(axis, s);
    let pad = labels.len();
    let mut head = labels;
    for c in cols {
        head.push(c.name.clone());
        if c.previous.is_some() {
            head.push(previous_head(parts, &c.name, s));
        }
    }
    let mut rows = Vec::new();
    for x in keys(parts) {
        let mut row = label_cells(axis, x.as_deref(), s, records);
        for c in cols {
            let v = |m: &HashMap<Option<String>, &Json>| {
                m.get(&x).map_or(Cell::Empty, |v| cell(v, &c.part.unit))
            };
            row.push(v(&c.points));
            if let Some(prev) = &c.previous {
                row.push(v(prev));
            }
        }
        rows.push(row);
    }
    let footer = |name: &str, value: &dyn Fn(&Column) -> Cell| {
        let mut row = vec![Cell::Text(name.to_string())];
        row.extend((1..pad).map(|_| Cell::Empty));
        for c in cols {
            row.push(value(c));
            if c.previous.is_some() {
                row.push(Cell::Empty);
            }
        }
        row
    };
    if parts.iter().any(|p| p.goal.is_some()) {
        rows.push(footer(s.export_goal, &|c| goal_cell(c.part)));
    }
    for (title, value) in lines {
        rows.push(footer(title, &|c| {
            cell(&Json::String(value.clone()), &c.part.unit)
        }));
    }
    (head, rows)
}
