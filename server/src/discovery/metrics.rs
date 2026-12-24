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
            query_param("period", "An own period of a series in time", json!({ "enum": ["day", "week", "month"] })), day("from"), day("to"),
        ], None, vec![ok("200", "The metric", reference("Metric"))]),
    });
    paths["/workspaces/{ws}/pages/{id}/blocks/{n}/data"] = json!({
        "get": op("pages.block_data", TAG, "What a widget block shows: each metric over its bound table (or `error` when you may not see it) and its goal lines", vec![
            ws(), path_param("id", "Page ID"), path_param("n", "The block's place on the page, from 0"),
        ], None, vec![ok("200", "The widget's data", reference("WidgetData"))]),
    });
}

pub fn schemas() -> Json {
    let s = || json!({ "type": "string" });
    json!({
        "Metric": { "type": "object", "required": ["metric", "unit", "scale", "series"], "properties": {
            "metric": s(), "unit": { "enum": ["count", "number", "money", "days", "duration"] }, "scale": { "type": "integer" },
            "period": { "enum": ["day", "week", "month"] }, "from": s(), "to": s(),
            "series": { "type": "array", "description": "One per currency for money, else one", "items": { "type": "object", "properties": {
                "currency": s(),
                "points": { "type": "array", "items": { "type": "object", "properties": {
                    "x": { "type": ["string", "null"], "description": "The period's first day or the option; null for one value" },
                    "v": { "type": ["string", "null"], "description": "An exact decimal; null where there is nothing to show" } } } } } } } } },
        "WidgetData": { "type": "object", "required": ["widget", "series", "lines"], "properties": {
            "widget": s(),
            "series": { "type": "array", "items": { "type": "object", "properties": {
                "metric": s(), "target": s(), "collection": s(), "result": reference("Metric"), "error": s() } } },
            "lines": { "type": "array", "items": { "type": "object", "properties": { "value": s(), "title": { "type": "object" } } } } } },
        "WidgetBlock": { "type": "object", "additionalProperties": false, "required": ["widget", "targets"], "properties": {
            "widget": s(), "targets": { "type": "object", "additionalProperties": s(), "description": "Target key → collection ID, anywhere in the workspace" },
            "width": { "type": "integer", "minimum": 1, "maximum": 4 }, "lines": { "type": "array", "items": s(), "description": "Own values of the goal lines" },
            "period": { "enum": ["day", "week", "month"] }, "from": s(), "to": s(),
            "field": { "type": "object", "description": "For the field chart: field (number or money), date, op", "properties": {
                "field": s(), "date": s(), "op": { "enum": ["count", "sum", "avg", "min", "max", "last", "streak"] } } } } },
    })
}
