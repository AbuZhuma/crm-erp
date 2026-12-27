//! Actions in the reference (docs/023): attaching them, which can run now, running them;
//! and for each collection the actions it has, with their dialogs.

use serde_json::{json, Value as Json};

use super::objects::idempotency_key;
use super::{object_of, ok, op, path_param, reference};
use crate::db::collections::Collection;
use crate::packages::Registry;

const TAG: &str = "platform";

pub fn add(doc: &mut Json) {
    let ws = || path_param("ws", "Workspace ID");
    let id = |what: &str| path_param("id", &format!("{what} ID"));
    let action = || path_param("action", "Action ID, e.g. requests.make_payment");
    let key = idempotency_key;
    let paths = &mut doc["paths"];
    paths["/workspaces/{ws}/collections/{id}/actions"] = json!({
        "get": op("collections.actions", TAG, "The actions of the collection; with ?record=<id>, whether each can run on that record now", vec![ws(), id("Collection")], None, vec![ok("200", "Actions", json!({ "type": "array", "items": reference("ActionAvailable") }))]),
        "post": op("collections.attach_action", TAG, "Attach an action (section.configure), its own targets bound to collections", vec![ws(), id("Collection"), key()], Some(reference("AttachAction")), vec![ok("200", "The collection", reference("Collection"))]),
    });
    paths["/workspaces/{ws}/collections/{id}/actions/{action}"] = json!({
        "post": op("collections.run_action", TAG, "Run an action over the table: needs `action.<action>` and the rights of each step; all steps or none", vec![ws(), id("Collection"), action(), key()], Some(reference("RunAction")), vec![ok("200", "What it did", reference("ActionRan"))]),
        "delete": op("collections.detach_action", TAG, "Take an action away", vec![ws(), id("Collection"), action(), key()], Some(reference("Revision")), vec![ok("200", "The collection", reference("Collection"))]),
    });
    paths["/workspaces/{ws}/records/{id}/actions/{action}"] = json!({
        "post": op("records.run_action", TAG, "Run an action over the record: needs `action.<action>` and the rights of each step; 422 action_blocked with reasons, 423 locked", vec![ws(), id("Record"), action(), key()], Some(reference("RunAction")), vec![ok("200", "What it did", reference("ActionRan"))]),
    });
}

pub fn schemas() -> Json {
    let s = || json!({ "type": "string" });
    json!({
        "AttachAction": { "type": "object", "additionalProperties": false, "required": ["action", "revision"],
            "properties": { "action": s(), "targets": { "type": "object", "additionalProperties": s(), "description": "Target key → collection ID" }, "revision": { "type": "integer" } } },
        "RunAction": { "type": "object", "additionalProperties": false,
            "properties": { "input": { "type": "object", "description": "The fields of the action's dialog (x-actions of the collection)" }, "revision": { "type": "integer", "description": "The record's revision you saw" } } },
        "ActionRan": { "type": "object", "required": ["action", "changes"], "properties": { "action": s(), "changes": { "type": "integer" } } },
        "ActionAvailable": { "type": "object", "required": ["action", "on", "allowed"],
            "properties": { "action": s(), "on": { "enum": ["record", "collection"] }, "allowed": { "type": "boolean" },
                "reasons": { "type": "array", "items": { "type": "object", "properties": { "reason": { "enum": ["no_permission", "needs", "conditions"] }, "field": s(), "permission": s() } } } } },
    })
}

/// The actions of `c`, each with its dialog as a JSON Schema.
pub fn collection(fields: &mut Json, reg: &Registry, lang: &str, c: &Collection) {
    let list: Vec<Json> = c
        .actions
        .iter()
        .filter_map(|x| crate::packages::own_logic::action_of(reg, x))
        .map(|a| {
            let input = object_of(&a.input_fields().list, lang);
            json!({ "action": a.id, "title": a.title.get(lang), "on": a.on, "permission": a.atom(), "input": input })
        })
        .collect();
    if !list.is_empty() {
        fields["x-actions"] = json!(list);
    }
}
