//! Own processes, actions and rules in the reference (docs/058): each is sent as the JSON
//! of a package file without `id` and `requires`; the wiki pages of processes, actions
//! and rules describe the files.

use serde_json::{json, Value as Json};

use super::objects::idempotency_key;
use super::{ok, op, path_param, reference};

const TAG: &str = "platform";

pub fn add(doc: &mut Json) {
    let ws = || path_param("ws", "Workspace ID");
    let id = |what: &str| path_param("id", &format!("{what} ID"));
    let key = idempotency_key;
    let coll = || reference("Collection");
    let paths = &mut doc["paths"];
    paths["/workspaces/{ws}/collections/{id}/own-processes"] = json!({ "post": op("collections.create_process", TAG, "Make an own process on an own table (section.configure). Its states are options of the choice field `field`; records without a state get the initial one. A definition that does not fit is 422 `invalid_definition` with every problem in `details.problems`", vec![ws(), id("Collection"), key()], Some(reference("OwnProcessInput")), vec![ok("201", "The collection", coll())]) });
    paths["/workspaces/{ws}/collections/{id}/processes/{process}"]["put"] = op("collections.update_process", TAG, "A new definition of an own process. The state field stays (`field_fixed`); a state with records in it stays (409 `state_in_use`); own actions and rules stepping it must still fit (409 `process_in_use`)", vec![ws(), id("Collection"), path_param("process", "Process ID"), key()], Some(reference("OwnProcessInput")), vec![ok("200", "The collection", coll())]);
    paths["/workspaces/{ws}/collections/{id}/own-actions"] = json!({ "post": op("collections.create_action", TAG, "Make an own action (a button) on any table (section.configure); `targets` binds the tables its steps name. Pressing it is the same call as for a package action", vec![ws(), id("Collection"), key()], Some(reference("OwnActionInput")), vec![ok("201", "The collection", coll())]) });
    paths["/workspaces/{ws}/collections/{id}/actions/{action}"]["put"] = op(
        "collections.update_action",
        TAG,
        "A new definition of an own action, or other tables for it",
        vec![
            ws(),
            id("Collection"),
            path_param("action", "Action ID"),
            key(),
        ],
        Some(reference("OwnActionInput")),
        vec![ok("200", "The collection", coll())],
    );
    paths["/workspaces/{ws}/sections/{id}/own-rules"] = json!({ "post": op("rules.create", TAG, "Make an own rule in a section (section.configure), turned on. It acts as you, with your rights; a new definition goes through `PATCH /rules/{id}` with `rule`", vec![ws(), id("Section"), key()], Some(reference("OwnRuleInput")), vec![ok("201", "The rule", reference("RuleInSection"))]) });
    paths["/workspaces/{ws}/rules/{id}"]["delete"] = op("rules.delete", TAG, "Delete an own rule with its runs; a rule of a package is turned off instead (409 `package_rule`)", vec![ws(), id("Rule"), key()], Some(reference("Revision")), vec![ok("200", "Deleted", json!({ "type": "object" }))]);
}

pub fn schemas() -> Json {
    let file = |what: &str| json!({ "type": "object", "description": format!("The JSON of a {what} file of a package, without `id` and `requires`; titles as {{ ru, en }}") });
    let map = || json!({ "type": "object", "additionalProperties": { "type": "string" }, "description": "Target key → collection ID" });
    json!({
        "OwnProcessInput": { "type": "object", "additionalProperties": false, "required": ["revision", "process"],
            "properties": { "revision": { "type": "integer" }, "process": file("process") } },
        "OwnActionInput": { "type": "object", "additionalProperties": false, "required": ["revision", "action"],
            "properties": { "revision": { "type": "integer" }, "action": file("action (also without `targets`)"), "targets": map() } },
        "OwnRuleInput": { "type": "object", "additionalProperties": false, "required": ["rule", "targets"],
            "properties": { "rule": file("rule (also without `targets`)"), "targets": map(), "timezone": { "type": "string", "description": "IANA name; yours by default" } } },
    })
}
