//! Processes in the reference (docs/021): taking steps, attaching processes, and for each
//! collection led by one the steps it has.

use serde_json::{json, Value as Json};

use super::objects::idempotency_key;
use super::{ok, op, path_param, reference};
use crate::db::collections::Collection;
use crate::packages::Registry;

const TAG: &str = "platform";

pub fn add(doc: &mut Json) {
    let ws = || path_param("ws", "Workspace ID");
    let id = |what: &str| path_param("id", &format!("{what} ID"));
    let key = idempotency_key;
    let paths = &mut doc["paths"];
    paths["/workspaces/{ws}/records/{id}/transitions"] = json!({
        "get": op("records.transitions", TAG, "Steps of the record's processes: which can be taken now, and why not", vec![ws(), id("Record")], None, vec![ok("200", "Steps", json!({ "type": "array", "items": reference("Step") }))]),
        "post": op("records.transition", TAG, "Take a step: needs `process.<process>.<step>`. 409 wrong_state, 422 transition_blocked with reasons, 423 locked", vec![ws(), id("Record"), key()], Some(reference("TransitionInput")), vec![ok("200", "The record", reference("Record"))]),
    });
    paths["/workspaces/{ws}/collections/{id}/processes"] = json!({ "post": op("collections.attach_process", TAG, "Attach a process (section.configure). Records without a state get the initial one", vec![ws(), id("Collection"), key()], Some(reference("AttachProcess")), vec![ok("200", "The collection", reference("Collection"))]) });
    paths["/workspaces/{ws}/collections/{id}/processes/{process}"] = json!({ "delete": op("collections.detach_process", TAG, "Take a process away; the state field becomes an ordinary one", vec![ws(), id("Collection"), path_param("process", "Process ID"), key()], Some(reference("Revision")), vec![ok("200", "The collection", reference("Collection"))]) });
}

pub fn schemas() -> Json {
    let s = || json!({ "type": "string" });
    json!({
        "TransitionInput": { "type": "object", "additionalProperties": false, "required": ["process", "transition", "revision"],
            "properties": { "process": s(), "transition": s(), "revision": { "type": "integer" }, "comment": { "type": "string", "maxLength": 2000, "description": "As the step asks: none, optional or required" } } },
        "Step": { "type": "object", "required": ["process", "transition", "to", "allowed"],
            "properties": { "process": s(), "transition": s(), "to": s(), "allowed": { "type": "boolean" },
                "reasons": { "type": "array", "items": { "type": "object", "properties": { "reason": { "enum": ["no_permission", "wrong_state", "needs", "when", "deleted", "locked"] }, "field": s(), "state": s(), "permission": s() } } } } },
        "AttachProcess": { "type": "object", "additionalProperties": false, "required": ["process", "revision"], "properties": { "process": s(), "revision": { "type": "integer" } } },
    })
}

/// The state field of each process leading `c` says so, and lists the steps.
pub fn collection(fields: &mut Json, reg: &Registry, lang: &str, c: &Collection) {
    for p in c
        .processes
        .iter()
        .filter_map(|a| crate::packages::own_logic::process_of(reg, a))
    {
        let steps: Vec<Json> = p
            .transitions
            .iter()
            .filter(|t| !t.is_timed())
            .map(|t| json!({ "transition": t.id, "title": t.title.get(lang), "from": t.from, "to": t.to, "permission": p.atom(&t.id), "comment": t.comment }))
            .collect();
        let field = &mut fields["properties"][&p.field];
        if field.is_object() {
            field["readOnly"] = json!(true);
            field["x-process"] = json!({ "id": p.id, "title": p.title.get(lang), "initial": p.initial, "steps": steps });
        }
    }
}
