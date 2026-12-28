//! A workspace into a file and back in the reference (docs/046).

use serde_json::{json, Value as Json};

use super::{ok, op, path_param, query_param, reference};

const TAG: &str = "platform";

fn loaded() -> Json {
    json!({ "type": "object", "properties": {
        "workspace": reference("Workspace"),
        "records": { "type": "integer", "description": "Records loaded, the trash included" },
        "files": { "type": "integer", "description": "Files loaded" },
        "cleared": { "type": "array", "description": "References to records the file does not have, cleared", "items": { "type": "object", "properties": {
            "collection": { "type": "string", "format": "uuid" }, "name": { "type": "string" }, "field": { "type": "string" }, "count": { "type": "integer" },
        } } },
    } })
}

pub fn add(doc: &mut Json) {
    let ws = || path_param("ws", "Workspace ID");
    doc["paths"]["/workspaces/{ws}/export"] = json!({
        "get": op("workspaces.export", TAG, "The whole workspace as a .crm file (a zip of JSON and file bytes): structure, records with the trash, files. People, invitations and the journal stay out (workspace.export)", vec![
            ws(),
            query_param("files", "Put the files of records in; true by default", json!({ "type": "boolean" })),
        ], None, vec![("200".to_string(), json!({ "description": "The file", "content": { "application/zip": { "schema": { "type": "string", "format": "binary" } } } }))]),
    });
    let mut import = op("workspaces.import", TAG, "A .crm file as a new workspace of yours, with new IDs for everything. Values that named people name you. A bad file is refused with `invalid_file` and its problems in `details.problems`; nothing is changed", vec![], None, vec![ok("201", "The new workspace and what was loaded", loaded())]);
    import["requestBody"] = json!({ "required": true, "content": { "multipart/form-data": { "schema": { "type": "object", "required": ["file"], "properties": {
        "file": { "type": "string", "format": "binary" }, "name": { "type": "string", "description": "Name of the new workspace; as in the file by default" },
    } } } } });
    doc["paths"]["/workspaces/import"] = json!({ "post": import });
    doc["paths"]["/workspaces/{ws}/convert"] = json!({
        "post": op("workspaces.convert", TAG, "The workspace leaves the packages: every table made from a package schema becomes an own table with the same fields (IDs and roles), records, processes, actions and rules; page blocks keep what they named from packages; sections forget their templates. One transaction; nothing left to move changes nothing. `dry` does it all and rolls back, telling what would change (workspace.configure)", vec![ws()],
            Some(json!({ "type": "object", "additionalProperties": false, "required": ["name"], "properties": {
                "name": { "type": "string", "description": "The workspace's name, to confirm" },
                "dry": { "type": "boolean", "default": false, "description": "Only tell what would change" },
            } })),
            vec![ok("200", "What moved, or would move", json!({ "type": "object", "properties": {
                "dry": { "type": "boolean" }, "tables": { "type": "integer" }, "records": { "type": "integer", "description": "Records copied, the trash included" },
                "pages": { "type": "integer" }, "processes": { "type": "integer" }, "actions": { "type": "integer" }, "rules": { "type": "integer" },
                "roles": { "type": "integer", "description": "Package roles given in the workspace, now its own roles" }, "sections": { "type": "integer", "description": "Sections that named a template" },
            } }))]),
    });
    doc["paths"]["/workspaces/{ws}/copy"] = json!({
        "post": op("workspaces.copy", TAG, "A copy of the workspace made on the server, as an export loaded back (workspace.export)", vec![ws()],
            Some(json!({ "type": "object", "properties": { "name": { "type": "string" }, "files": { "type": "boolean", "default": true } } })),
            vec![ok("201", "The new workspace and what was loaded", loaded())]),
    });
}
