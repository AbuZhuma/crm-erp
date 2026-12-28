//! The stopwatch in the reference (docs/027).

use serde_json::{json, Value as Json};

use super::objects::idempotency_key;
use super::{ok, op, path_param, reference};

const TAG: &str = "platform";

pub fn add(doc: &mut Json) {
    let ws = || path_param("ws", "Workspace ID");
    let paths = &mut doc["paths"];
    paths["/workspaces/{ws}/stopwatch"] = json!({
        "get": op("stopwatch.mine", TAG, "Your running stopwatch in the workspace, or null", vec![ws()], None,
            vec![ok("200", "The stopwatch", json!({ "type": "object", "properties": { "stopwatch": { "oneOf": [reference("Stopwatch"), { "type": "null" }] } } }))]),
        "post": op("stopwatch.start", TAG, "Start your stopwatch: at a task (its table of sessions is found by it, shared values such as the direction are copied) or with a table of sessions and values; one per member and workspace", vec![ws(), idempotency_key()], Some(reference("StopwatchStart")), vec![ok("201", "The stopwatch", reference("Stopwatch"))]),
        "patch": op("stopwatch.change", TAG, "Another task or other values while it runs; the start stays", vec![ws(), idempotency_key()], Some(reference("StopwatchChange")), vec![ok("200", "The stopwatch", reference("Stopwatch"))]),
        "delete": op("stopwatch.discard", TAG, "Throw the stopwatch away: nothing is written; the answer is the stopwatch as it was, for /restore", vec![ws()], None, vec![ok("200", "The stopwatch thrown away", json!({ "type": "object", "properties": { "stopwatch": reference("Stopwatch") } }))]),
    });
    paths["/workspaces/{ws}/stopwatch/stop"] = json!({
        "post": op("stopwatch.stop", TAG, "Stop: a session is written (a record of the table of sessions) and, with done, the task is marked done for the day it began, with close the lesson's topic is done; all or nothing. A session is at most a day long", vec![ws(), idempotency_key()], Some(reference("StopwatchStop")),
            vec![ok("200", "The session and the report", json!({ "type": "object", "properties": { "session": reference("TodayItem"), "report": { "oneOf": [reference("TodayItem"), { "type": "null" }] } } }))]),
    });
    let rev = || json!({ "type": "object", "additionalProperties": false, "required": ["revision"], "properties": { "revision": { "type": "integer" } } });
    paths["/workspaces/{ws}/stopwatch/pause"] = json!({
        "post": op("stopwatch.pause", TAG, "Pause: the time stops until /resume and the pause is not counted in the session", vec![ws(), idempotency_key()], Some(rev()), vec![ok("200", "The stopwatch", reference("Stopwatch"))]),
    });
    paths["/workspaces/{ws}/stopwatch/resume"] = json!({
        "post": op("stopwatch.resume", TAG, "Run again after a pause", vec![ws(), idempotency_key()], Some(rev()), vec![ok("200", "The stopwatch", reference("Stopwatch"))]),
    });
    paths["/workspaces/{ws}/stopwatch/restore"] = json!({
        "post": op("stopwatch.restore", TAG, "Put back a stopwatch thrown away, as the discard returned it: the same task, values, start and pauses; the start within the last day", vec![ws(), idempotency_key()], Some(reference("StopwatchRestore")), vec![ok("201", "The stopwatch", reference("Stopwatch"))]),
    });
    paths["/me/stopwatches"] = json!({
        "get": op("stopwatch.of_user", TAG, "Your running stopwatches in every workspace", vec![], None,
            vec![ok("200", "Stopwatches", json!({ "type": "object", "properties": { "items": { "type": "array", "items": reference("Stopwatch") } } }))]),
    });
}

pub fn schemas() -> Json {
    let s = || json!({ "type": "string" });
    let values = || json!({ "type": "object", "description": "The session's own values: a direction, a note" });
    json!({
        "Stopwatch": { "type": "object", "properties": {
            "workspace_id": s(), "member_id": s(), "collection_id": { "type": "string", "description": "The table of sessions" },
            "task_id": { "type": ["string", "null"] }, "fields": values(),
            "started_at": { "type": "string", "format": "date-time" }, "revision": { "type": "integer" },
            "paused_at": { "type": ["string", "null"], "format": "date-time", "description": "Paused since; null while it runs" },
            "paused_ms": { "type": "integer", "description": "Milliseconds of earlier pauses, not counted" },
            "label": { "type": "object", "description": "What the top bar says, {ru, en}" },
            "now": { "type": "string", "format": "date-time", "description": "The server's clock" } } },
        "StopwatchStart": { "type": "object", "additionalProperties": false, "properties": {
            "task": { "type": "string", "description": "Record ID of a task of «Сегодня»" },
            "collection": { "type": "string", "description": "Without a task: the table of sessions" }, "fields": values() } },
        "StopwatchChange": { "type": "object", "additionalProperties": false, "required": ["revision"], "properties": {
            "revision": { "type": "integer" }, "task": s(), "collection": s(), "fields": values() } },
        "StopwatchRestore": { "type": "object", "additionalProperties": false, "required": ["collection_id", "started_at"], "properties": {
            "task_id": { "type": ["string", "null"] }, "collection_id": s(), "fields": values(),
            "started_at": { "type": "string", "format": "date-time" }, "paused_at": { "type": ["string", "null"], "format": "date-time" },
            "paused_ms": { "type": "integer" } } },
        "StopwatchStop": { "type": "object", "additionalProperties": false, "required": ["revision"], "properties": {
            "revision": { "type": "integer" },
            "duration": { "type": "integer", "description": "Seconds, to correct the time; at most the time it ran" },
            "fields": values(), "done": { "type": "boolean", "description": "Mark the task done for the day" },
            "fact": { "type": "string", "description": "What was done, for the report" },
            "close": { "type": "boolean", "description": "Finish the lesson: the topic the session is on (`topic_ref`) gets its done date, the day the session began" } } },
    })
}
