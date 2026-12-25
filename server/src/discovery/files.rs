//! Files of records in the reference (docs/034).

use serde_json::{json, Value as Json};

use super::{ok, op, path_param, query_param};

const TAG: &str = "platform";

pub fn add(doc: &mut Json) {
    let ws = || path_param("ws", "Workspace ID");
    let meta = json!({ "type": "object", "properties": {
        "id": { "type": "string", "format": "uuid" }, "name": { "type": "string" },
        "size": { "type": "integer", "description": "Bytes" }, "type": { "type": "string", "enum": ["application/pdf", "image/png", "image/jpeg", "image/webp"] },
    } });
    let mut upload = op("files.upload", TAG, "Upload one file (PDF, PNG, JPEG or WebP, told by its bytes; 25 MB by default) to put its ID into a file field when creating or changing a record. Not attached within a day, it is removed", vec![ws()], None, vec![ok("201", "The file", meta)]);
    upload["requestBody"] = json!({ "required": true, "content": { "multipart/form-data": { "schema": { "type": "object", "required": ["file"], "properties": { "file": { "type": "string", "format": "binary" } } } } } });
    doc["paths"]["/workspaces/{ws}/files"] = json!({ "post": upload });
    doc["paths"]["/workspaces/{ws}/files/{id}"] = json!({
        "get": op("files.download", TAG, "A file of a record you read, with its field; or your own upload not attached yet. A download, or to view with inline=1", vec![
            ws(), path_param("id", "File ID"),
            query_param("inline", "1: to view in the browser, in a sandbox", json!({ "type": "string", "enum": ["1"] })),
        ], None, vec![("200".to_string(), json!({ "description": "The file", "content": { "application/octet-stream": { "schema": { "type": "string", "format": "binary" } } } }))]),
    });
}
