//! The personal API reference (docs/007): an OpenAPI 3.1 document built for one caller.
//!
//! - Platform methods (`platform.rs`): the same for everyone.
//! - Per collection the caller can reach: its own list and create methods with the real
//!   fields of its schema and user fields — the "sub-APIs", grouped workspace → section
//!   → collection. The tree is also given as `x-crm-tree` for `/api/docs`.

mod actions;
mod builder;
mod files;
mod market;
mod metrics;
mod objects;
mod own_logic;
mod people;
mod platform;
mod rules;
mod steps;
mod stopwatch;
mod today;
mod transfer;

use serde_json::{json, Map, Value as Json};

use crate::catalog::field_json;
use crate::commands::Caller;
use crate::db::collections::Collection;
use crate::db::sections::Section;
use crate::db::workspaces::Workspace;
use crate::fields::{relative, Field};
use crate::packages::Registry;

/// What the caller can reach, read under the same access rules as every query.
pub struct Scope {
    pub workspaces: Vec<(Workspace, Vec<Section>, Vec<Reach>)>,
}

/// A collection whose records the caller reads: without the fields they may not read
/// (user fields are already cut from `coll`), and whether they may create records.
pub struct Reach {
    pub coll: Collection,
    pub hidden: std::collections::HashSet<String>,
    pub create: bool,
}

pub fn reference(name: &str) -> Json {
    json!({ "$ref": format!("#/components/schemas/{name}") })
}

/// A JSON response with a schema.
pub fn ok(status: &str, description: &str, schema: Json) -> (String, Json) {
    (
        status.to_string(),
        json!({ "description": description, "content": { "application/json": { "schema": schema } } }),
    )
}

/// An operation; the shared error response is added to every one.
pub fn op(
    id: &str,
    tag: &str,
    summary: &str,
    params: Vec<Json>,
    body: Option<Json>,
    responses: Vec<(String, Json)>,
) -> Json {
    let mut r: Map<String, Json> = responses.into_iter().collect();
    r.insert(
        "default".into(),
        json!({ "$ref": "#/components/responses/Error" }),
    );
    let mut o = json!({ "operationId": id, "tags": [tag], "summary": summary, "parameters": params, "responses": r });
    if let Some(schema) = body {
        o["requestBody"] =
            json!({ "required": true, "content": { "application/json": { "schema": schema } } });
    }
    o
}

pub fn path_param(name: &str, description: &str) -> Json {
    json!({ "name": name, "in": "path", "required": true, "description": description, "schema": { "type": "string" } })
}

pub fn query_param(name: &str, description: &str, schema: Json) -> Json {
    json!({ "name": name, "in": "query", "required": false, "description": description, "schema": schema })
}

fn object_of(fields: &[Field], lang: &str) -> Json {
    let props: Map<String, Json> = fields
        .iter()
        .map(|f| {
            let mut s = f.ty.schema();
            s["title"] = json!(f.def.title.get(lang));
            (
                f.id().to_string(),
                json!({ "anyOf": [s, { "type": "null" }] }),
            )
        })
        .collect();
    json!({ "type": "object", "additionalProperties": false, "properties": props })
}

fn example_of(fields: &[Field]) -> Json {
    Json::Object(
        fields
            .iter()
            .map(|f| (f.id().to_string(), f.ty.schema()["example"].clone()))
            .collect(),
    )
}

/// Methods and component schemas of one collection.
fn collection_api(
    doc: &mut Json,
    reg: &Registry,
    lang: &str,
    ws: &Workspace,
    reach: &Reach,
    tag: &str,
) {
    let c = &reach.coll;
    let Some(schema) = crate::packages::own::schema_of(reg, c) else {
        return;
    };
    let schema_fields: Vec<Field> = schema
        .fields
        .iter()
        .filter(|f| !reach.hidden.contains(f.id()))
        .filter_map(|f| Field::new(f.def.clone()).ok())
        .collect();
    let user_fields: Vec<Field> = c
        .fields
        .iter()
        .cloned()
        .filter_map(|d| Field::new(d).ok())
        .collect();
    let key = c.id.as_str();
    let required: Vec<&str> = schema_fields
        .iter()
        .filter(|f| f.def.required)
        .map(|f| f.id())
        .collect();
    let mut fields = object_of(&schema_fields, lang);
    steps::collection(&mut fields, reg, lang, c);
    actions::collection(&mut fields, reg, lang, c);
    let mut create = json!({
        "type": "object", "additionalProperties": false,
        "properties": {
            "id": { "type": "string", "format": "uuid", "description": "Optional: a UUIDv7 made by the client (to work offline). Its time may be at most a day ahead; an ID in use is 409 id_taken." },
            "fields": reference(&format!("Fields.{key}")), "extra": reference(&format!("Extra.{key}")),
        },
        "example": { "fields": example_of(&schema_fields) },
    });
    if !required.is_empty() {
        create["required"] = json!(["fields"]);
        fields["x-required-on-create"] = json!(required);
    }
    let update = json!({
        "type": "object", "additionalProperties": false, "required": ["revision"],
        "properties": { "revision": { "type": "integer" }, "fields": reference(&format!("Fields.{key}")), "extra": reference(&format!("Extra.{key}")) },
    });
    let mut record = objects::record_base();
    record["properties"]["fields"] = reference(&format!("Fields.{key}"));
    record["properties"]["extra"] = reference(&format!("Extra.{key}"));
    let schemas = &mut doc["components"]["schemas"];
    schemas[format!("Fields.{key}")] = fields;
    schemas[format!("Extra.{key}")] = object_of(&user_fields, lang);
    schemas[format!("Create.{key}")] = create;
    schemas[format!("Update.{key}")] = update;
    schemas[format!("Record.{key}")] = record;
    schemas[format!("RecordPage.{key}")] = json!({
        "type": "object",
        "properties": { "items": { "type": "array", "items": reference(&format!("Record.{key}")) }, "next_cursor": { "type": ["string", "null"] }, "count": { "type": "integer" } },
    });

    let mut params = vec![
        query_param(
            "sort",
            "Field to sort on; `-field` for descending. Also `created_at`, `updated_at`.",
            json!({ "type": "string" }),
        ),
        query_param(
            "limit",
            "1..500, default 50.",
            json!({ "type": "integer", "minimum": 1, "maximum": 500 }),
        ),
        query_param(
            "cursor",
            "`next_cursor` of the previous page.",
            json!({ "type": "string" }),
        ),
        query_param(
            "deleted",
            "Deleted records: exclude (default), include, only.",
            json!({ "enum": ["exclude", "include", "only"] }),
        ),
        query_param(
            "fields",
            "Comma-separated field IDs to return.",
            json!({ "type": "string" }),
        ),
        query_param(
            "count",
            "`true`: also count all matching records.",
            json!({ "type": "boolean" }),
        ),
    ];
    for f in &schema_fields {
        let ops = field_json(f)["ops"].clone();
        // Words the list counts for the caller (docs/056).
        let words = match f.def.type_id.as_str() {
            "core.date" => format!(
                " Instead of a date: {}, in your time zone.",
                relative::DAYS.join(", ")
            ),
            "core.member" => " `me`: you.".to_string(),
            _ => String::new(),
        };
        params.push(query_param(
            &format!("f.{}", f.id()),
            &format!(
                "Filter on «{}»: `<op>:<value>`; ops: {}.{words}",
                f.def.title.get(lang),
                ops.as_array()
                    .map(|a| a
                        .iter()
                        .filter_map(Json::as_str)
                        .collect::<Vec<_>>()
                        .join(", "))
                    .unwrap_or_default()
            ),
            json!({ "type": "string" }),
        ));
    }
    let path = format!("/workspaces/{}/collections/{key}/records", ws.id);
    doc["paths"][&path] = json!({
        "get": op(&format!("list.{key}"), tag, &format!("List «{}»", c.name), params, None, vec![ok("200", "A page of records", reference(&format!("RecordPage.{key}")))]),
    });
    if reach.create {
        doc["paths"][&path]["post"] = op(
            &format!("create.{key}"),
            tag,
            &format!("Create in «{}»", c.name),
            vec![objects::idempotency_key()],
            Some(reference(&format!("Create.{key}"))),
            vec![ok(
                "201",
                "The new record",
                reference(&format!("Record.{key}")),
            )],
        );
    }
}

pub fn build(reg: &Registry, public_url: &str, caller: &Caller, scope: &Scope) -> Json {
    let lang = caller.user.lang.as_deref().unwrap_or("ru");
    let mut doc = json!({
        "openapi": "3.1.0",
        "info": {
            "title": "crm API",
            "version": "1",
            "description": format!(
                "Personal reference of {} ({}): the platform methods and the collections you can reach, with their real fields. \
                 Changes are commands: send `Idempotency-Key` to make a retry safe. Errors: `{{code, message, field?, details?}}`.",
                caller.user.username, caller.user.public_id
            ),
        },
        "servers": [{ "url": format!("{public_url}/api/v1") }],
        "security": [{ "bearer": [] }, { "session": [] }],
        "paths": {},
        "components": objects::components(),
    });
    let mut tags = vec![
        json!({ "name": "platform", "description": "Account, tokens, workspaces, structure, journal, catalog." }),
        json!({ "name": "access", "description": "Members, invitations, positions, roles, grants and visibility." }),
        json!({ "name": "market", "description": "The marketplace: directions, builds, your collection, installs, publishers." }),
    ];
    let mut tree = Vec::new();
    platform::add(&mut doc);
    builder::add(&mut doc);
    steps::add(&mut doc);
    actions::add(&mut doc);
    metrics::add(&mut doc);
    today::add(&mut doc);
    files::add(&mut doc);
    transfer::add(&mut doc);
    market::add(&mut doc);
    stopwatch::add(&mut doc);
    rules::add(&mut doc);
    own_logic::add(&mut doc);
    people::add(&mut doc);
    for more in [
        people::schemas(),
        builder::schemas(),
        steps::schemas(),
        actions::schemas(),
        metrics::schemas(),
        today::schemas(),
        stopwatch::schemas(),
        rules::schemas(),
        own_logic::schemas(),
    ] {
        if let (Some(all), Json::Object(more)) =
            (doc["components"]["schemas"].as_object_mut(), more)
        {
            all.extend(more);
        }
    }
    for (ws, sections, collections) in &scope.workspaces {
        let mut ws_sections = Vec::new();
        for s in sections.iter().filter(|s| s.archived_at.is_none()) {
            let mut items = Vec::new();
            for r in collections
                .iter()
                .filter(|r| r.coll.section_id == s.id && r.coll.archived_at.is_none())
            {
                let c = &r.coll;
                let tag = format!("{} / {} / {}", ws.name, s.name, c.name);
                let description = reg
                    .wiki
                    .get(&c.schema_id)
                    .map(|w| if lang == "en" { &w.en } else { &w.ru })
                    .cloned()
                    .unwrap_or_default();
                tags.push(json!({ "name": tag, "description": description }));
                collection_api(&mut doc, reg, lang, ws, r, &tag);
                items
                    .push(json!({ "id": c.id, "name": c.name, "schema": c.schema_id, "tag": tag }));
            }
            ws_sections.push(json!({ "id": s.id, "name": s.name, "parent_id": s.parent_id, "kind": s.kind, "collections": items }));
        }
        tree.push(json!({ "id": ws.id, "name": ws.name, "sections": ws_sections }));
    }
    doc["tags"] = json!(tags);
    doc["x-crm-tree"] = json!(tree);
    doc
}

#[cfg(test)]
pub(crate) mod tests;
