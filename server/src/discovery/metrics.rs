//! Metrics and widgets in the reference (docs/023): a metric over any table that fits
//! it, and what a widget block of a page shows.

use serde_json::{json, Value as Json};

use super::{ok, op, path_param, query_param, reference};

const TAG: &str = "platform";

pub fn add(doc: &mut Json) {
    let ws = || path_param("ws", "Workspace ID");
    let day = |name: &str| {
        query_param(
            name,
            "A date, YYYY-MM-DD",
            json!({ "type": "string", "format": "date" }),
        )
    };
    let paths = &mut doc["paths"];
    paths["/workspaces/{ws}/collections/{id}/metrics/{metric}"] = json!({
        "get": op("collections.metric", TAG, "Count a metric of the catalog over the table: needs records.read and every field it reads; counts only the records you see; periods in your time zone", vec![
            ws(), path_param("id", "Collection ID"), path_param("metric", "Metric ID, e.g. dashboard.payments_by_month"),
            query_param("period", "An own period of a series in time", json!({ "enum": ["day", "week", "month", "quarter", "year"] })), day("from"), day("to"),
            query_param("range", "`all`: from the first record", json!({ "enum": ["all"] })),
            query_param("compare", "`1`: the same over the range before (`previous`), for a metric that is no series in time", json!({ "enum": ["1"] })),
            query_param("transform", "A running total or the average of seven points, for a series in time", json!({ "enum": ["cumulative", "avg7"] })),
        ], None, vec![ok("200", "The metric", reference("Metric"))]),
    });
    paths["/workspaces/{ws}/collections/{id}/query"] = json!({
        "post": op("collections.query", TAG, "Count what you choose in a table, as a metric is counted (the analytics screen): op over a number field, by periods of a date, by a choice or reference field (`by`) or by a part of the date (`part`), a second breakdown (`split`), conditions (`where`); period, from, to, all, compare, transform", vec![
            ws(), path_param("id", "Collection ID"),
        ], Some(json!({ "type": "object", "required": ["op", "date"], "properties": {
            "op": { "enum": ["count", "sum", "avg", "min", "max", "last", "streak", "per_day", "best"] }, "field": { "type": "string" }, "date": { "type": "string" },
            "by": { "type": "string" }, "part": { "enum": ["weekday", "hour"] }, "split": { "type": "string" }, "where": { "type": "array" },
            "period": { "enum": ["day", "week", "month", "quarter", "year"] }, "from": { "type": "string" }, "to": { "type": "string" },
            "all": { "type": "boolean" }, "compare": { "type": "boolean" }, "transform": { "enum": ["cumulative", "avg7"] } } })), vec![ok("200", "The result", reference("Metric"))]),
    });
    paths["/workspaces/{ws}/pages/{id}/blocks/{n}/data"] = json!({
        "get": op("pages.block_data", TAG, "What a widget block shows: each metric over its bound table (or `error` when you may not see it), the goal of each metric (`goal`, scaled to the period shown) and the goal lines; the page's range applies unless the block has its own", vec![
            ws(), path_param("id", "Page ID"), path_param("n", "The block's place on the page, from 0"),
            query_param("period", "The page's period", json!({ "enum": ["day", "week", "month", "quarter", "year"] })), day("from"), day("to"),
            query_param("range", "`all`: from the first record", json!({ "enum": ["all"] })),
        ], None, vec![ok("200", "The widget's data", reference("WidgetData"))]),
    });
}

pub fn schemas() -> Json {
    let s = || json!({ "type": "string" });
    json!({
        "Metric": { "type": "object", "required": ["metric", "unit", "scale", "series"], "properties": {
            "metric": s(), "unit": { "enum": ["count", "number", "money", "days", "duration", "percent"] }, "scale": { "type": "integer" },
            "period": { "enum": ["day", "week", "month", "quarter", "year"] }, "from": s(), "to": s(), "transform": { "enum": ["cumulative", "avg7"] },
            "previous": { "type": "object", "description": "With compare: from, to and series over the range before" },
            "series": { "type": "array", "description": "One per group of the second breakdown and per currency for money, else one", "items": { "type": "object", "properties": {
                "group": s(), "currency": s(),
                "points": { "type": "array", "items": { "type": "object", "properties": {
                    "x": { "type": ["string", "null"], "description": "The period's first day or the option; null for one value" },
                    "v": { "type": ["string", "null"], "description": "An exact decimal; null where there is nothing to show" } } } } } } } } },
        "WidgetData": { "type": "object", "required": ["widget", "series", "lines"], "properties": {
            "widget": s(),
            "series": { "type": "array", "items": { "type": "object", "properties": {
                "metric": s(), "target": s(), "collection": s(), "result": reference("Metric"), "goal": s(), "error": s() } } },
            "lines": { "type": "array", "items": { "type": "object", "properties": { "value": s(), "title": { "type": "object" } } } } } },
        "WidgetBlock": { "type": "object", "additionalProperties": false, "required": ["widget", "targets"], "properties": {
            "widget": s(), "title": { "type": "string", "maxLength": 120, "description": "Its own title instead of the widget's" },
            "targets": { "type": "object", "additionalProperties": s(), "description": "Target key → collection ID, anywhere in the workspace" },
            "width": { "type": "integer", "minimum": 1, "maximum": 4 }, "lines": { "type": "array", "items": s(), "description": "Own values of the goal lines" },
            "period": { "enum": ["day", "week", "month", "quarter", "year"] }, "from": s(), "to": s(),
            "chart": { "enum": ["line", "bar", "stacked"] }, "transform": { "enum": ["cumulative", "avg7"] },
            "skip": { "type": "array", "items": s() },
            "field": { "type": "object", "description": "For widgets of a chosen field: op, field (number), date; by (a choice or reference) or part of the date; split; where", "properties": {
                "field": s(), "date": s(), "op": { "enum": ["count", "sum", "avg", "min", "max", "last", "streak", "per_day", "best"] },
                "by": s(), "part": { "enum": ["weekday", "hour"] }, "split": s(), "where": { "type": "array" } } } } },
    })
}
