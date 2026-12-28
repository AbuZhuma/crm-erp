//! The marketplace in the reference (docs/072).

use serde_json::{json, Value as Json};

use super::{ok, op, path_param, query_param};

const TAG: &str = "market";

fn words(what: &str) -> Json {
    json!({ "type": "object", "description": format!("{what}: Russian and English; one is enough, the other takes its text"), "properties": {
        "ru": { "type": "string" }, "en": { "type": "string" },
    } })
}

fn source() -> Json {
    json!({ "type": "object", "required": ["workspace"], "description": "What the build is made from: a workspace (kind space, needs workspace.export), one of its sections (kind section, needs section.configure) or blocks of a page (kind blocks)", "properties": {
        "workspace": { "type": "string", "format": "uuid" },
        "section": { "type": "string", "format": "uuid" },
        "page": { "type": "string", "format": "uuid" },
        "blocks": { "type": "array", "items": { "type": "integer" }, "description": "Indexes of the page's blocks; all when left out" },
        "data": { "type": "boolean", "description": "With `section`: a data package (kind data) of the section's records" },
        "records": { "type": "array", "items": { "type": "string", "format": "uuid" }, "description": "Data: records of the workspace's other tables to take too (exams, duties, goals); found again by their table's interface" },
    } })
}

fn answers() -> Json {
    json!({ "type": "object", "description": "Data: answers to the package's form by question ID; a missing one takes its default", "additionalProperties": true })
}

fn build() -> Json {
    json!({ "type": "object", "properties": {
        "id": { "type": "string", "format": "uuid" },
        "kind": { "type": "string", "enum": ["space", "section", "blocks", "data"] },
        "category_id": { "type": ["string", "null"] },
        "title": words("Title"),
        "description": words("Description, markdown"),
        "preview": { "type": "object", "description": "Summary for the card: sections with pages and blocks, tables with fields, counts" },
        "author_user_id": { "type": ["string", "null"], "description": "Null: a build of the system" },
        "author_name": { "type": ["string", "null"] },
        "status": { "type": "string", "enum": ["draft", "published", "hidden"] },
        "version": { "type": "integer", "description": "Last published version; 0 before the first" },
        "installs": { "type": "integer" },
        "collected": { "type": "boolean", "description": "In the caller's collection" },
    } })
}

fn builds() -> Json {
    json!({ "type": "array", "items": build() })
}

fn category() -> Json {
    json!({ "type": "object", "properties": {
        "id": { "type": "string" }, "slug": { "type": "string" }, "title": words("Title"),
        "position": { "type": "integer" }, "archived_at": { "type": ["string", "null"] },
    } })
}

fn publishers() -> Json {
    json!({ "type": "array", "items": { "type": "object", "properties": {
        "user_id": { "type": "string" }, "username": { "type": ["string", "null"] },
        "granted_by": { "type": "string" }, "granted_at": { "type": "string" },
    } } })
}

pub fn add(doc: &mut Json) {
    let id = || path_param("id", "Build ID");
    let p = &mut doc["paths"];
    p["/market/me"] = json!({ "get": op("market.me", TAG, "What you may do in the marketplace: administer it, publish", vec![], None,
        vec![ok("200", "Your rights", json!({ "type": "object", "properties": { "admin": { "type": "boolean" }, "publisher": { "type": "boolean" } } }))]) });
    p["/market/categories"] = json!({
        "get": op("market.categories", TAG, "Directions in their order; administrators see archived ones too", vec![], None, vec![ok("200", "Directions", json!({ "type": "array", "items": category() }))]),
        "post": op("market.categories.create", TAG, "A new direction (administrator)", vec![],
            Some(json!({ "type": "object", "required": ["slug", "title"], "properties": { "slug": { "type": "string" }, "title": words("Title"), "position": { "type": "integer" } } })),
            vec![ok("201", "The direction", category())]),
    });
    p["/market/categories/{id}"] = json!({
        "patch": op("market.categories.update", TAG, "Change or archive a direction (administrator)", vec![path_param("id", "Direction ID")],
            Some(json!({ "type": "object", "properties": { "slug": { "type": "string" }, "title": words("Title"), "position": { "type": "integer" }, "archived": { "type": "boolean" } } })),
            vec![ok("200", "The direction", category())]),
    });
    p["/market/builds"] = json!({
        "get": op("market.builds", TAG, "Published builds, newest first", vec![
            query_param("category", "Direction ID", json!({ "type": "string" })),
            query_param("kind", "space, section or blocks", json!({ "type": "string" })),
            query_param("q", "Words of the title or description", json!({ "type": "string" })),
        ], None, vec![ok("200", "Builds", builds())]),
        "post": op("market.builds.create", TAG, "A new draft taken from your workspace, section or blocks, without records, people or journal (publisher)", vec![],
            Some(json!({ "type": "object", "required": ["from", "title"], "properties": {
                "from": source(), "title": words("Title"), "description": words("Description, markdown"), "category": { "type": "string" },
            } })),
            vec![ok("201", "The draft", build())]),
    });
    p["/market/mine"] = json!({ "get": op("market.mine", TAG, "Your builds, drafts and hidden ones too", vec![
        query_param("all", "Everyone's (administrator)", json!({ "type": "boolean" })),
    ], None, vec![ok("200", "Builds", builds())]) });
    p["/market/builds/{id}"] = json!({
        "get": op("market.builds.get", TAG, "A build with its versions", vec![id()], None, vec![ok("200", "The build", build())]),
        "patch": op("market.builds.update", TAG, "Title, description and direction (author or administrator)", vec![id()],
            Some(json!({ "type": "object", "properties": { "title": words("Title"), "description": words("Description, markdown"), "category": { "type": ["string", "null"] }, "system": { "type": "boolean", "description": "true: the build becomes the system's, with no author (administrators only; no way back)" } } })),
            vec![ok("200", "The build", build())]),
        "delete": op("market.builds.delete", TAG, "Delete a build: it leaves the marketplace and every collection; what was installed stays", vec![id()], None,
            vec![ok("200", "Deleted", json!({ "type": "object" }))]),
    });
    p["/market/builds/{id}/content"] = json!({ "put": op("market.builds.retake", TAG, "Take the draft again from a source of the same kind", vec![id()],
        Some(json!({ "type": "object", "required": ["from"], "properties": { "from": source() } })), vec![ok("200", "The build", build())]) });
    for (path, op_id, summary) in [
        (
            "publish",
            "market.builds.publish",
            "Publish the draft as the next version; a direction is needed",
        ),
        (
            "hide",
            "market.builds.hide",
            "Hide the build from the marketplace",
        ),
        ("show", "market.builds.show", "Show a hidden build again"),
    ] {
        p[format!("/market/builds/{{id}}/{path}")] = json!({ "post": op(op_id, TAG, summary, vec![id()], None, vec![ok("200", "The build", build())]) });
    }
    p["/market/builds/{id}/install"] = json!({ "post": op("market.builds.install", TAG,
        "Install the last version as your own structures, with no link back. A space becomes a new workspace; a section goes into `workspace` (workspace.configure); blocks go onto `page` of `workspace` (section.configure), with `targets` naming your table for each table of the build (see fit). The build joins your collection",
        vec![id()],
        Some(json!({ "type": "object", "properties": {
            "workspace": { "type": "string", "format": "uuid" }, "page": { "type": "string", "format": "uuid" },
            "name": { "type": "string", "description": "Name of the new workspace or section; the build's title by default" },
            "parent": { "type": "string", "format": "uuid", "description": "A section goes under this section of `workspace`; at the top level by default" },
            "position": { "type": "integer", "description": "A section's place among its siblings; last by default" },
            "targets": { "type": "object", "additionalProperties": { "type": "string" }, "description": "Blocks: table of the build → your table" },
            "section": { "type": "string", "format": "uuid", "description": "Data: the section of `workspace` whose empty tables take the records" },
            "answers": answers(),
            "data": { "type": "array", "description": "A section: data packages installed with it", "items": { "type": "object", "required": ["build"], "properties": { "build": { "type": "string", "format": "uuid" }, "answers": answers() } } },
        } })),
        vec![ok("201", "Where it went", json!({ "type": "object", "properties": {
            "kind": { "type": "string" }, "workspace": { "type": "string" }, "section": { "type": "string" }, "page": { "type": "string" },
        } }))]) });
    p["/market/builds/{id}/plan"] = json!({ "put": op("market.builds.plan", TAG,
        "Data package (author): the form asked at install and how its answers move the data — `start` (Monday of the sample's week 1), `segments` ({from, to, mode: start|exam}), `reserve` ({field, order}), `week_fields`, `fixed` (records with real dates), `form` (questions of kind date, number, choice, multi or bool, each with an action: start, deadline, hours, include, skip_track, set), `section_build`",
        vec![id()], Some(json!({ "type": "object", "required": ["start"] })), vec![ok("200", "The build", build())]) });
    p["/market/builds/{id}/preview"] = json!({ "post": op("market.builds.preview", TAG,
        "Data package: what it becomes with these answers — the plan's dates, hours a day, topics sent to the reserve, records by table; with `workspace` and `section` also the weeks added, workspace tables missing and what stands in the way. Writes nothing",
        vec![id()], Some(json!({ "type": "object", "properties": { "workspace": { "type": "string" }, "section": { "type": "string" }, "answers": answers() } })),
        vec![ok("200", "The preview", json!({ "type": "object" }))]) });
    p["/market/builds/{id}/fit"] = json!({ "get": op("market.builds.fit", TAG, "Blocks: each table the build reads, with the fields it needs and your tables that have them", vec![
        id(),
        query_param("workspace", "Your workspace", json!({ "type": "string" })),
        query_param("page", "The page the blocks go onto", json!({ "type": "string" })),
    ], None, vec![ok("200", "Tables", json!({ "type": "array", "items": { "type": "object" } }))]) });
    p["/market/collection"] = json!({ "get": op("market.collection", TAG, "Your collection: builds you keep to install", vec![], None, vec![ok("200", "Builds", builds())]) });
    p["/market/collection/{id}"] = json!({
        "put": op("market.collection.add", TAG, "Add a build to your collection", vec![id()], None, vec![ok("200", "Your collection", builds())]),
        "delete": op("market.collection.remove", TAG, "Take a build out of your collection", vec![id()], None, vec![ok("200", "Your collection", builds())]),
    });
    p["/market/publishers"] = json!({ "get": op("market.publishers", TAG, "Accounts that may publish (administrator)", vec![], None, vec![ok("200", "Publishers", publishers())]) });
    p["/market/publishers/{user}"] = json!({
        "put": op("market.publishers.grant", TAG, "Let an account publish (administrator); it must have signed in here once", vec![path_param("user", "Account ID, AZ-…")], None, vec![ok("200", "Publishers", publishers())]),
        "delete": op("market.publishers.revoke", TAG, "Take the right to publish away (administrator)", vec![path_param("user", "Account ID, AZ-…")], None, vec![ok("200", "Publishers", publishers())]),
    });
}
