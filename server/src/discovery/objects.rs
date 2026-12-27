//! Component schemas of platform objects, as the API returns them.

use serde_json::{json, Value as Json};

use super::reference;

fn s() -> Json {
    json!({ "type": "string" })
}
fn s_null() -> Json {
    json!({ "type": ["string", "null"] })
}
fn int() -> Json {
    json!({ "type": "integer" })
}
fn time() -> Json {
    json!({ "type": "string", "format": "date-time" })
}
fn time_null() -> Json {
    json!({ "type": ["string", "null"], "format": "date-time" })
}

fn object(props: Json, required: &[&str]) -> Json {
    json!({ "type": "object", "properties": props, "required": required })
}

pub fn idempotency_key() -> Json {
    json!({
        "name": "Idempotency-Key", "in": "header", "required": false,
        "description": "Any unique string (a UUID). Repeating the request with the same key returns the first answer and changes nothing.",
        "schema": { "type": "string", "maxLength": 100 },
    })
}

/// Common properties of every record; `fields` and `extra` are filled per collection.
pub fn record_base() -> Json {
    object(
        json!({
            "id": s(), "collection_id": s(), "revision": int(), "owner": s(),
            "created_at": time(), "created_by": s(), "updated_at": time(), "updated_by": s(), "deleted_at": time_null(),
            "fields": { "type": "object" }, "extra": { "type": "object" },
        }),
        &[
            "id",
            "collection_id",
            "revision",
            "owner",
            "created_at",
            "created_by",
            "updated_at",
            "updated_by",
            "deleted_at",
            "fields",
            "extra",
        ],
    )
}

pub fn components() -> Json {
    let title = json!({ "anyOf": [s(), { "type": "object", "properties": { "ru": s(), "en": s() }, "required": ["ru", "en"] }] });
    json!({
        "securitySchemes": {
            "bearer": { "type": "http", "scheme": "bearer", "description": "An API token `crm_...` from POST /tokens." },
            "session": { "type": "apiKey", "in": "cookie", "name": "crm_sid", "description": "The browser session." },
        },
        "responses": {
            "Error": { "description": "An error", "content": { "application/json": { "schema": reference("Error") } } },
        },
        "schemas": {
            "Error": object(json!({ "code": s(), "message": s(), "field": s(), "details": { "type": "object" } }), &["code", "message"]),
            "Me": object(json!({ "public_id": s(), "username": s(), "timezone": s(), "lang": s_null(), "account_created_at": s(), "via": { "enum": ["ui", "api"] }, "read_only": { "type": "boolean" } }), &["public_id", "username"]),
            "Token": object(json!({ "id": s(), "name": s(), "read_only": { "type": "boolean" }, "workspaces": { "type": ["array", "null"], "items": s() }, "created_at": time(), "expires_at": time_null(), "last_used_at": time_null() }), &["id", "name"]),
            "NewToken": { "allOf": [reference("Token"), object(json!({ "token": s() }), &["token"])] },
            "TokenInput": object(json!({ "name": s(), "read_only": { "type": "boolean" }, "workspaces": { "type": "array", "items": s() }, "expires_in_days": { "type": "integer", "minimum": 1, "maximum": 3650 } }), &["name"]),
            "Workspace": object(json!({ "id": s(), "name": s(), "owner": s(), "revision": int(), "last_seq": int(), "created_at": time(), "archived_at": time_null() }), &["id", "name", "revision"]),
            "WorkspaceInput": object(json!({ "name": s(), "template": { "type": "string", "description": "A workspace template to start from, e.g. study.prep" } }), &["name"]),
            "WorkspaceUpdate": object(json!({ "revision": int(), "name": s() }), &["revision", "name"]),
            "Section": object(json!({ "id": s(), "parent_id": s_null(), "name": s(), "position": int(), "revision": int(), "created_at": time(), "archived_at": time_null(), "template_id": s_null(), "kind": { "enum": ["section", "category"] } }), &["id", "name", "revision", "kind"]),
            "SectionInput": object(json!({ "name": s(), "parent_id": s_null(), "position": int(), "kind": { "enum": ["section", "category"], "description": "A category is a top-level heading that holds only sections" } }), &["name"]),
            "SectionUpdate": object(json!({ "revision": int(), "name": s(), "parent_id": s_null(), "position": int() }), &["revision"]),
            "FieldDef": object(json!({ "id": s(), "type": s(), "title": title, "required": { "type": "boolean" }, "index": { "type": "boolean" } }), &["id", "type", "title"]),
            "Collection": object(json!({ "id": s(), "section_id": s(), "schema": s(), "name": s(), "position": int(), "fields": { "type": "array", "items": reference("FieldDef") }, "own": { "type": "object" }, "revision": int(), "created_at": time(), "archived_at": time_null() }), &["id", "schema", "name", "revision"]),
            "CollectionInput": object(json!({ "section_id": s(), "schema": s(), "name": s(), "position": int(), "datasets": { "type": "array", "items": s() } }), &["section_id"]),
            "CollectionUpdate": object(json!({ "revision": int(), "name": s(), "section_id": s(), "position": int() }), &["revision"]),
            "FieldAdd": object(json!({ "revision": int(), "field": reference("FieldDef") }), &["revision", "field"]),
            "FieldUpdate": object(json!({ "revision": int(), "title": title, "required": { "type": "boolean" }, "options": { "type": "array", "items": { "type": "object" } } }), &["revision"]),
            "FieldMove": object(json!({ "revision": int(), "position": int() }), &["revision", "position"]),
            "Revision": object(json!({ "revision": int() }), &["revision"]),
            "InterfaceDeclare": object(json!({ "interface": json!({ "type": "string", "description": "An interface of the core, `core.task` say" }), "revision": int() }), &["interface", "revision"]),
            "RevisionOptional": object(json!({ "revision": int() }), &[]),
            "Change": object(json!({ "seq": int(), "entity": s(), "entity_id": s(), "collection_id": s_null(), "op": s(), "before": {}, "after": {}, "actor": s(), "via": s(), "command_id": s_null(), "at": time() }), &["seq", "entity", "entity_id", "op", "at"]),
            "Lock": object(json!({ "id": s(), "entity": { "type": "string", "enum": ["record", "section"] }, "entity_id": s(), "holder": s(), "since": s(), "expires_at": s() }), &["id", "entity", "entity_id", "holder", "since", "expires_at"]),
            "LockInput": object(json!({ "entity": { "type": "string", "enum": ["record", "section"] }, "id": s() }), &["entity", "id"]),
            "ChangesPage": object(json!({ "items": { "type": "array", "items": reference("Change") }, "last_seq": int(), "next_since": int() }), &["items", "last_seq", "next_since"]),
            "Record": record_base(),
            "RecordUpdate": object(json!({ "revision": int(), "fields": { "type": "object" }, "extra": { "type": "object" } }), &["revision"]),
        },
    })
}
