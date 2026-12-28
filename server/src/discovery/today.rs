//! «Сегодня», CSV, values of open choices and workspace templates in the reference
//! (docs/023, docs/027).

use serde_json::{json, Value as Json};

use super::objects::idempotency_key;
use super::{ok, op, path_param, query_param, reference};

const TAG: &str = "platform";

pub fn add(doc: &mut Json) {
    let ws = || path_param("ws", "Workspace ID");
    let text = |name: &str, what: &str| query_param(name, what, json!({ "type": "string" }));
    let paths = &mut doc["paths"];
    paths["/workspaces/{ws}/today"] = json!({
        "get": op("today.day", TAG, "One day from every table you read that implements an interface of «Сегодня»: tasks on that day with their reports, records of the day, deadlines of 14 days, countdowns; in your time zone", vec![
            ws(), query_param("day", "A date, YYYY-MM-DD; your today without it", json!({ "type": "string", "format": "date" })),
        ], None, vec![ok("200", "The day", reference("TodayDay"))]),
    });
    paths["/workspaces/{ws}/today/report"] = json!({
        "put": op("today.report", TAG, "The report of a task on a day (not ahead of today), found or made in one command: never two for one task and day", vec![ws(), idempotency_key()], Some(reference("TodayReport")), vec![ok("200", "The report", reference("TodayItem"))]),
    });
    paths["/workspaces/{ws}/today/plan"] = json!({
        "get": op("today.plan", TAG, "Plan and fact of duties over days: each day a task repeats on (from the day it was made, up to today) is one duty, done when its report of that day says so; misses are past duties not done", vec![
            ws(),
            query_param("from", "A date, YYYY-MM-DD; this week's Monday without it", json!({ "type": "string", "format": "date" })),
            query_param("to", "A date, YYYY-MM-DD; at most 400 days after `from`", json!({ "type": "string", "format": "date" })),
            query_param("by", "A field of the tasks to group by; `direction` without it", json!({ "type": "string" })),
        ], None, vec![ok("200", "Planned, done, missed and pending; groups, days and the latest 50 misses", json!({ "type": "object" }))]),
    });
    paths["/workspaces/{ws}/course/day"] = json!({
        "get": op("course.day", TAG, "The plan of a day from the tables implementing the core's study interfaces, in one group per section (a direction of study): the shared week of the day, `lessons` — the track items whose lesson date is the day or that were done on it, each with `closed`, `planned` (its hours) and `done` seconds of the day with the sessions counted — on today also `late`: lessons of days before not done; the day's tests, mistakes due for review, planned and done seconds; in your time zone", vec![
            ws(), query_param("day", "A date, YYYY-MM-DD; your today without it", json!({ "type": "string", "format": "date" })),
        ], None, vec![ok("200", "The day's plan", json!({ "type": "object" }))]),
    });
    paths["/workspaces/{ws}/course/calendar"] = json!({
        "get": op("course.calendar", TAG, "One month of the plan as a calendar: the grid from the Monday before the first to the Sunday after the last, the weeks of the plan that touch it, the events of those days — lessons on their dates, plan tests, deadlines and countdowns of the workspace, each record once — `days`: the seconds each section plans on a day (its lessons and tests), and `sources`: every table the calendar reads, its date field and whether it is turned off", vec![
            ws(), query_param("month", "A month, YYYY-MM; your current month without it", json!({ "type": "string" })),
            query_param("off", "Tables not to show, comma-separated IDs", json!({ "type": "string" })),
        ], None, vec![ok("200", "The month", json!({ "type": "object" }))]),
    });
    paths["/workspaces/{ws}/course/review"] = json!({
        "post": op("course.review", TAG, "A mistake reviewed today: right moves the next review 3 then 7 days on and closes it after three right in a row; wrong resets the count and sets the review to tomorrow", vec![ws(), idempotency_key()], Some(json!({ "type": "object", "additionalProperties": false, "required": ["record", "right"], "properties": { "record": { "type": "string", "description": "Record ID of the mistake" }, "right": { "type": "boolean" } } })), vec![ok("200", "The mistake", reference("Record"))]),
    });
    paths["/workspaces/{ws}/course/weak"] = json!({
        "post": op("course.weak", TAG, "After a test: the five topics with the most mistakes linked to it become lessons again tomorrow (done date cleared), unless a lesson is already ahead", vec![ws(), idempotency_key()], Some(json!({ "type": "object", "additionalProperties": false, "required": ["test"], "properties": { "test": { "type": "string", "description": "Record ID of the plan test" } } })), vec![ok("200", "The topics, the most mistakes first", json!({ "type": "array", "items": { "type": "object" } }))]),
    });
    paths["/workspaces/{ws}/collections/{id}/export"] = json!({
        "get": op("collections.export", TAG, "The table as CSV or Excel (up to 50 000 rows): the filters and sort of the record list, only fields you read; in CSV dates and money as stored, in Excel numbers, days and durations typed", vec![
            ws(), path_param("id", "Collection ID"),
            text("columns", "Field IDs and @owner, @created_at, @updated_at, comma-separated; every readable field without it"),
            text("view", "A view whose own CSV format to use, e.g. study.words"),
            text("header", "false: a CSV without the header line, as a block's own format says"),
            text("separator", "`,` (by default), `;` or `tab`"),
            text("format", "csv (default) or xlsx"),
        ], None, vec![("200".to_string(), json!({ "description": "CSV in UTF-8, or an Excel file", "content": { "text/csv": { "schema": { "type": "string" } }, "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet": { "schema": { "type": "string", "format": "binary" } } } }))]),
    });
    paths["/workspaces/{ws}/collections/{id}/values/{field}"] = json!({
        "get": op("collections.used_values", TAG, "Values people already gave an open choice field (open = true) in this table, from the records you see, the most frequent first (up to 200); the field's options are left out", vec![
            ws(), path_param("id", "Collection ID"), path_param("field", "Field ID"),
        ], None, vec![ok("200", "Values", json!({ "type": "object", "properties": { "values": { "type": "array", "items": { "type": "object", "properties": { "value": { "type": "string" }, "n": { "type": "integer" } } } } } }))]),
    });
    paths["/workspaces/{ws}/template"] = json!({
        "post": op("workspaces.apply_template", TAG, "Start a workspace without sections from a workspace template of the catalog (workspace.configure): its sections in order, in one command", vec![ws(), idempotency_key()], Some(reference("ApplySpace")), vec![ok("201", "The sections made", json!({ "type": "object" }))]),
    });
}

pub fn schemas() -> Json {
    let s = || json!({ "type": "string" });
    let items = || json!({ "type": "array", "items": reference("TodayItem") });
    json!({
        "TodayItem": { "type": "object", "required": ["collection", "record"], "properties": { "collection": s(), "record": reference("Record") } },
        "TodayDay": { "type": "object", "required": ["day", "today", "now", "sources", "tasks", "dated", "deadlines", "countdowns"], "properties": {
            "day": s(), "today": s(), "now": { "type": "string", "description": "HH:MM in your time zone" },
            "sources": { "type": "array", "items": { "type": "object", "properties": {
                "collection": s(), "role": { "enum": ["task", "report", "dated", "deadline", "countdown"] }, "create": { "type": "boolean" } } } },
            "tasks": { "type": "array", "items": { "type": "object", "required": ["collection", "record"], "properties": {
                "collection": s(), "record": reference("Record"), "report": reference("TodayItem") } } },
            "dated": items(), "deadlines": items(), "countdowns": items() } },
        "TodayReport": { "type": "object", "additionalProperties": false, "required": ["task", "day"], "properties": {
            "task": { "type": "string", "description": "Record ID of the task" }, "day": { "type": "string", "format": "date" },
            "fields": { "type": "object", "description": "done, fact and the report table's own fields" } } },
        "ApplySpace": { "type": "object", "additionalProperties": false, "required": ["template"], "properties": { "template": { "type": "string", "description": "e.g. study.prep" } } },
    })
}
