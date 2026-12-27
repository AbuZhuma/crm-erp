//! Platform methods: the same for every caller.

use serde_json::{json, Value as Json};

use super::objects::idempotency_key;
use super::{ok, op, path_param, query_param, reference};

const TAG: &str = "platform";

fn arr(name: &str) -> Json {
    json!({ "type": "array", "items": reference(name) })
}

pub fn add(doc: &mut Json) {
    let ws = || path_param("ws", "Workspace ID");
    let id = |what: &str| path_param("id", &format!("{what} ID"));
    let key = idempotency_key;
    let paths = &mut doc["paths"];
    paths["/me"] = json!({ "get": op("me", TAG, "Who am I", vec![], None, vec![ok("200", "The caller", reference("Me"))]) });
    paths["/tokens"] = json!({
        "get": op("tokens.list", TAG, "My API tokens (session only)", vec![], None, vec![ok("200", "Tokens", arr("Token"))]),
        "post": op("tokens.create", TAG, "New API token (session only); the token is shown once", vec![], Some(reference("TokenInput")), vec![ok("201", "The token", reference("NewToken"))]),
    });
    paths["/tokens/{id}"] = json!({ "delete": op("tokens.revoke", TAG, "Revoke a token", vec![id("Token")], None, vec![("204".into(), json!({ "description": "Revoked" }))]) });
    paths["/workspaces"] = json!({
        "get": op("workspaces.list", TAG, "My workspaces", vec![], None, vec![ok("200", "Workspaces", arr("Workspace"))]),
        "post": op("workspaces.create", TAG, "New workspace (at most 50 active of your own)", vec![key()], Some(reference("WorkspaceInput")), vec![ok("201", "The workspace", reference("Workspace"))]),
    });
    paths["/workspaces/{ws}"] = json!({
        "get": op("workspaces.get", TAG, "A workspace", vec![ws()], None, vec![ok("200", "The workspace", reference("Workspace"))]),
        "patch": op("workspaces.rename", TAG, "Rename", vec![ws(), key()], Some(reference("WorkspaceUpdate")), vec![ok("200", "The workspace", reference("Workspace"))]),
        "delete": op("workspaces.delete", TAG, "Delete for good, archived or not: every section, table, record, file and member of it. Only the owner; cannot be undone", vec![ws(), key()], None, vec![ok("200", "Deleted", json!({ "type": "object", "properties": { "id": { "type": "string" }, "deleted": { "type": "boolean" } } }))]),
    });
    for (verb, summary) in [
        ("archive", "Archive: read-only until restored"),
        ("restore", "Restore from the archive"),
    ] {
        paths[format!("/workspaces/{{ws}}/{verb}")] = json!({ "post": op(&format!("workspaces.{verb}"), TAG, summary, vec![ws(), key()], None, vec![ok("200", "The workspace", reference("Workspace"))]) });
    }
    paths["/ws"] = json!({ "get": op("live", TAG, "Real time: a WebSocket. Send `{\"type\":\"subscribe\",\"workspace\",\"since\"}` and `{\"type\":\"ping\"}` every 25 s; receive `subscribed` (with your rights, the locks you see and `sight`: a mark of what you may see; a different one than you kept means data you kept may no longer be yours), `changes` (`from`, `to`, `items` as in the journal, `records` as you see them now, `lost`), `lock` (`lock`, `held`), `rights` (with a new `sight`), `reset` (reload, then subscribe from its `seq`), `gone`, `pong`, `signed_out`. Close code 4000: subscribe again from your last `seq`.", vec![], None, vec![("101".into(), json!({ "description": "Switching to WebSocket" }))]) });
    paths["/workspaces/{ws}/locks"] = json!({
        "get": op("locks.list", TAG, "Edit locks on what you see", vec![ws()], None, vec![ok("200", "Locks", arr("Lock"))]),
        "post": op("locks.take", TAG, "Take an edit lock for 30 s (201), or renew your own (200). Changes by others are refused with 423 `locked` while you hold it; without a lock anyone may change as before.", vec![ws()], Some(reference("LockInput")), vec![ok("201", "The lock", reference("Lock")), ok("200", "Your lock, renewed", reference("Lock"))]),
    });
    paths["/workspaces/{ws}/locks/{id}"] = json!({ "delete": op("locks.release", TAG, "Release your lock, or break someone else's with `locks.break` (journaled)", vec![ws(), id("Lock"), key()], None, vec![ok("200", "The lock that ended", reference("Lock"))]) });
    paths["/workspaces/{ws}/locks/{id}/renew"] = json!({ "post": op("locks.renew", TAG, "Keep your lock: every 10 s while editing", vec![ws(), id("Lock")], None, vec![ok("200", "The lock", reference("Lock"))]) });
    paths["/workspaces/{ws}/changes"] = json!({ "get": op("changes.since", TAG, "Journal after `since`", vec![ws(), query_param("since", "Last `seq` you have; 0 for all.", json!({ "type": "integer" })), query_param("limit", "1..1000", json!({ "type": "integer" }))], None, vec![ok("200", "Changes", reference("ChangesPage"))]) });

    for (plural, one, input, update) in [
        ("sections", "Section", "SectionInput", "SectionUpdate"),
        (
            "collections",
            "Collection",
            "CollectionInput",
            "CollectionUpdate",
        ),
    ] {
        paths[format!("/workspaces/{{ws}}/{plural}")] = json!({
            "get": op(&format!("{plural}.list"), TAG, &format!("All {plural}"), vec![ws()], None, vec![ok("200", one, arr(one))]),
            "post": op(&format!("{plural}.create"), TAG, &format!("New {}", one.to_lowercase()), vec![ws(), key()], Some(reference(input)), vec![ok("201", one, reference(one))]),
        });
        paths[format!("/workspaces/{{ws}}/{plural}/{{id}}")] = json!({
            "get": op(&format!("{plural}.get"), TAG, one, vec![ws(), id(one)], None, vec![ok("200", one, reference(one))]),
            "patch": op(&format!("{plural}.update"), TAG, "Rename or move", vec![ws(), id(one), key()], Some(reference(update)), vec![ok("200", one, reference(one))]),
        });
        for (verb, summary) in [
            ("archive", "Archive (can be restored)"),
            ("restore", "Restore from the archive"),
        ] {
            paths[format!("/workspaces/{{ws}}/{plural}/{{id}}/{verb}")] = json!({ "post": op(&format!("{plural}.{verb}"), TAG, summary, vec![ws(), id(one), key()], None, vec![ok("200", one, reference(one))]) });
        }
    }
    let coll = || id("Collection");
    paths["/workspaces/{ws}/collections/{id}/fields"] = json!({ "post": op("fields.add", TAG, "Add a field. On an own table (no `schema` at creation) it becomes a column: its ID is given by the server", vec![ws(), coll(), key()], Some(reference("FieldAdd")), vec![ok("201", "The collection", reference("Collection"))]) });
    paths["/workspaces/{ws}/collections/{id}/fields/{field}"] = json!({
        "patch": op("fields.update", TAG, "Change title or required; on an own table also choice options (an option in use cannot go: 409 `option_in_use`)", vec![ws(), coll(), path_param("field", "Field ID"), key()], Some(reference("FieldUpdate")), vec![ok("200", "The collection", reference("Collection"))]),
        "delete": op("fields.remove", TAG, "Remove a user field without data; on an own table the field goes to `own.removed` with its data kept", vec![ws(), coll(), path_param("field", "Field ID"), key()], Some(reference("Revision")), vec![ok("200", "The collection", reference("Collection"))]),
    });
    paths["/workspaces/{ws}/collections/{id}/fields/{field}/restore"] = json!({ "post": op("fields.restore", TAG, "Bring a removed field of an own table back, optional, with its data", vec![ws(), coll(), path_param("field", "Field ID"), key()], Some(reference("Revision")), vec![ok("200", "The collection", reference("Collection"))]) });
    paths["/workspaces/{ws}/collections/{id}/fields/{field}/type"] = json!({ "post": op("fields.retype", TAG, "A new type for a field of an own table: `field` holds `type` and its options. Every value is converted (text and numbers into each other, an option by its title); if any does not fit, 409 `type_mismatch` says how many and nothing changes. The old columns stay in the table.", vec![ws(), coll(), path_param("field", "Field ID"), key()], Some(reference("FieldAdd")), vec![ok("200", "The collection", reference("Collection"))]) });
    paths["/workspaces/{ws}/collections/{id}/fields/{field}/move"] = json!({ "post": op("fields.move", TAG, "Put a field at `position` among the fields", vec![ws(), coll(), path_param("field", "Field ID"), key()], Some(reference("FieldMove")), vec![ok("200", "The collection", reference("Collection"))]) });
    paths["/workspaces/{ws}/collections/{id}/interfaces"] = json!({ "post": op("collections.declare_interface", TAG, "An own table declares an interface of the core (`core.task`, `core.slot`…): its missing required fields are made under the interface's codes (a removed one of that code comes back), so «Сегодня», «День» and the plan calendar find the table. A field of that code but another type: 409 `field_type_mismatch`. While declared, its fields cannot be removed or retyped and the choices the code knows stay: 409 `field_in_interface`", vec![ws(), coll(), key()], Some(reference("InterfaceDeclare")), vec![ok("200", "The collection", reference("Collection"))]) });
    paths["/workspaces/{ws}/collections/{id}/interfaces/{interface}"] = json!({ "delete": op("collections.undeclare_interface", TAG, "Take an interface back from an own table; its fields and data stay", vec![ws(), coll(), path_param("interface", "Interface ID"), key()], Some(reference("Revision")), vec![ok("200", "The collection", reference("Collection"))]) });
    let rec = || id("Record");
    paths["/workspaces/{ws}/records/{id}"] = json!({
        "get": op("records.get", TAG, "A record of any collection", vec![ws(), rec()], None, vec![ok("200", "The record", reference("Record"))]),
        "patch": op("records.update", TAG, "Change fields; send the revision you read (see Update.<collection>)", vec![ws(), rec(), key()], Some(reference("RecordUpdate")), vec![ok("200", "The record", reference("Record"))]),
        "delete": op("records.delete", TAG, "Delete (can be restored)", vec![ws(), rec(), key()], None, vec![ok("200", "The record", reference("Record"))]),
    });
    paths["/workspaces/{ws}/records/{id}/restore"] = json!({ "post": op("records.restore", TAG, "Restore a deleted record", vec![ws(), rec(), key()], None, vec![ok("200", "The record", reference("Record"))]) });
    paths["/workspaces/{ws}/records/{id}/history"] = json!({ "get": op("records.history", TAG, "Every change of the record", vec![ws(), rec()], None, vec![ok("200", "Changes", arr("Change"))]) });
    paths["/catalog"] = json!({ "get": op("catalog", TAG, "Packages and details", vec![], None, vec![ok("200", "The catalog", json!({ "type": "object" }))]) });
    paths["/catalog/{id}"] = json!({ "get": op("catalog.detail", TAG, "One package or detail with its wiki text", vec![id("Detail")], None, vec![ok("200", "The detail", json!({ "type": "object" }))]) });
    paths["/discovery"] = json!({ "get": op("discovery", TAG, "This document", vec![], None, vec![ok("200", "OpenAPI 3.1", json!({ "type": "object" }))]) });
}
