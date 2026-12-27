//! Rules in the reference (docs/021): turning them on in sections, changing them, and
//! their last runs.

use serde_json::{json, Value as Json};

use super::objects::idempotency_key;
use super::{ok, op, path_param, reference};

const TAG: &str = "platform";

pub fn add(doc: &mut Json) {
    let ws = || path_param("ws", "Workspace ID");
    let id = |what: &str| path_param("id", &format!("{what} ID"));
    let key = idempotency_key;
    let paths = &mut doc["paths"];
    paths["/workspaces/{ws}/rules"] = json!({ "get": op("rules.list", TAG, "Rules turned on in the sections you see", vec![ws()], None, vec![ok("200", "Rules", json!({ "type": "array", "items": reference("RuleInSection") }))]) });
    paths["/workspaces/{ws}/sections/{id}/rules"] = json!({ "post": op("rules.enable", TAG, "Turn a rule of the catalog on in a section (section.configure). It acts as you, with your rights", vec![ws(), id("Section"), key()], Some(reference("EnableRule")), vec![ok("201", "The rule", reference("RuleInSection"))]) });
    paths["/workspaces/{ws}/rules/{id}"] = json!({ "patch": op("rules.update", TAG, "Turn on or off, bind other tables, another time zone. Whoever changes a rule that is on takes it over", vec![ws(), id("Rule"), key()], Some(reference("UpdateRule")), vec![ok("200", "The rule", reference("RuleInSection"))]) });
    paths["/workspaces/{ws}/rules/{id}/runs"] = json!({ "get": op("rules.runs", TAG, "The last 100 runs, newest first", vec![ws(), id("Rule")], None, vec![ok("200", "Runs", json!({ "type": "array", "items": reference("RuleRun") }))]) });
}

pub fn schemas() -> Json {
    let s = || json!({ "type": "string" });
    let map = || json!({ "type": "object", "additionalProperties": { "type": "string" }, "description": "Target key → collection ID" });
    json!({
        "RuleInSection": { "type": "object", "required": ["id", "section_id", "rule", "targets", "timezone", "enabled", "enabled_by", "revision"],
            "properties": { "id": s(), "section_id": s(), "rule": s(), "targets": map(), "timezone": s(), "enabled": { "type": "boolean" },
                "def": { "type": "object", "description": "An own rule: `{ file, def }`, its file and what it means" },
                "enabled_by": { "type": "string", "description": "Member the rule acts as" }, "enabled_at": s(), "revision": { "type": "integer" }, "created_at": s(),
                "stopped": { "type": "object", "description": "Why the rule turned itself off: { code, message }" } } },
        "EnableRule": { "type": "object", "additionalProperties": false, "required": ["rule", "targets"],
            "properties": { "rule": s(), "targets": map(), "timezone": { "type": "string", "description": "IANA name; yours by default" } } },
        "UpdateRule": { "type": "object", "additionalProperties": false, "required": ["revision"],
            "properties": { "revision": { "type": "integer" }, "enabled": { "type": "boolean" }, "targets": map(), "timezone": s(),
                "rule": { "type": "object", "description": "An own rule only: a new definition, as its file without `id` and `targets`" } } },
        "RuleRun": { "type": "object", "required": ["id", "at", "status", "made"],
            "properties": { "id": { "type": "integer" }, "at": s(), "cause_seq": { "type": "integer" },
                "status": { "type": "string", "enum": ["done", "failed", "waiting", "skipped"] }, "code": s(), "message": s(),
                "made": { "type": "array", "items": { "type": "integer" }, "description": "Journal numbers of the changes it made" } } },
    })
}
