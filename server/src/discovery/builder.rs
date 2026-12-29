//! Methods of the section builder (docs/015): pages, own forms, sections from templates,
//! what fits a section. The same for every caller.

use serde_json::{json, Value as Json};

use super::objects::idempotency_key;
use super::{ok, op, path_param, reference};

const TAG: &str = "platform";

fn arr(name: &str) -> Json {
    json!({ "type": "array", "items": reference(name) })
}

pub fn add(doc: &mut Json) {
    let ws = || path_param("ws", "Workspace ID");
    let id = |what: &str| path_param("id", &format!("{what} ID"));
    let key = idempotency_key;
    let paths = &mut doc["paths"];
    paths["/workspaces/{ws}/sections/from-template"] = json!({ "post": op("sections.from_template", TAG, "New section from a template: the section, its collections and pages in one go", vec![ws(), key()], Some(reference("FromTemplate")), vec![ok("201", "What was made", reference("TemplateResult"))]) });
    paths["/workspaces/{ws}/sections/{id}/compatible"] = json!({ "get": op("sections.compatible", TAG, "Schemas, views, forms and templates: which fit the section and, if not, what they need", vec![ws(), id("Section")], None, vec![ok("200", "Details", arr("Compatible"))]) });
    paths["/workspaces/{ws}/sections/{id}/pages"] = json!({
        "get": op("pages.list", TAG, "Pages of a section, archived ones too", vec![ws(), id("Section")], None, vec![ok("200", "Pages", arr("Page"))]),
        "post": op("pages.create", TAG, "New page", vec![ws(), id("Section"), key()], Some(reference("PageInput")), vec![ok("201", "The page", reference("Page"))]),
    });
    paths["/workspaces/{ws}/pages/{id}"] = json!({
        "get": op("pages.get", TAG, "A page", vec![ws(), id("Page")], None, vec![ok("200", "The page", reference("Page"))]),
        "patch": op("pages.update", TAG, "Rename, move, change blocks", vec![ws(), id("Page"), key()], Some(reference("PageUpdate")), vec![ok("200", "The page", reference("Page"))]),
    });
    paths["/workspaces/{ws}/pages/{id}/blocks/{n}/move"] = json!({ "post": op("pages.move_block", TAG, "Move block `n` to another page of the same section; both pages change together", vec![ws(), id("Page"), path_param("n", "Block number on the page, from 0"), key()], Some(reference("BlockMove")), vec![ok("200", "Both pages", reference("BlockMoved"))]) });
    paths["/workspaces/{ws}/collections/{id}/forms"] = json!({
        "get": op("forms.list", TAG, "Own forms of a collection, archived ones too", vec![ws(), id("Collection")], None, vec![ok("200", "Forms", arr("Form"))]),
        "post": op("forms.create", TAG, "New own form", vec![ws(), id("Collection"), key()], Some(reference("FormInput")), vec![ok("201", "The form", reference("Form"))]),
    });
    paths["/workspaces/{ws}/forms/{id}"] = json!({
        "get": op("forms.get", TAG, "An own form", vec![ws(), id("Form")], None, vec![ok("200", "The form", reference("Form"))]),
        "patch": op("forms.update", TAG, "Rename, change groups", vec![ws(), id("Form"), key()], Some(reference("FormUpdate")), vec![ok("200", "The form", reference("Form"))]),
    });
    for (plural, one) in [("pages", "Page"), ("forms", "Form")] {
        for (verb, summary) in [
            ("archive", "Archive (can be restored)"),
            ("restore", "Restore from the archive"),
        ] {
            paths[format!("/workspaces/{{ws}}/{plural}/{{id}}/{verb}")] = json!({ "post": op(&format!("{plural}.{verb}"), TAG, summary, vec![ws(), id(one), key()], None, vec![ok("200", one, reference(one))]) });
        }
    }
}

pub fn schemas() -> Json {
    let s = || json!({ "type": "string" });
    let int = || json!({ "type": "integer" });
    let time = || json!({ "type": "string", "format": "date-time" });
    let time_null = || json!({ "type": ["string", "null"], "format": "date-time" });
    let strings = || json!({ "type": "array", "items": { "type": "string" } });
    let filter = json!({ "type": "object", "properties": { "field": s(), "op": s(), "value": s() }, "required": ["field", "op"] });
    let sort = json!({ "type": "object", "properties": { "field": s(), "dir": { "enum": ["asc", "desc"] } }, "required": ["field", "dir"] });
    let group = json!({ "type": "object", "properties": { "title": s(), "columns": { "type": "integer", "minimum": 1, "maximum": 3 }, "fields": strings() }, "required": ["title", "fields"] });
    json!({
        "Block": { "type": "object", "description": "A view over a collection of the section; a notebook (`core.notebook`) may show a collection of another section. `columns`, `sort` and `filters` replace the view's own; `form`: an own form of the collection, or `groups`: a form the block keeps. A ready view or form of a package placed in a new or changed block is copied into it: the block names a view of the core and keeps the settings.",
            "properties": { "view": s(), "collection": s(), "form": s(), "columns": strings(), "sort": sort, "filters": { "type": "array", "items": filter },
                "badge": { "type": "string", "description": "Cards: a choice field shown as the card's status" },
                "text": { "type": "string", "description": "Notebook: the long text it shows" },
                "group_by": { "type": "string", "description": "Notebook: the choice field it is parted by" },
                "export": { "type": "object", "description": "Its own CSV format: title {ru, en}, columns, header (true), separator (`,`, `;` or a tab)" },
                "groups": { "type": "array", "description": "Groups of its own form: title, columns (1 to 3), fields", "items": { "type": "object" } } }, "required": ["view", "collection"] },
        "Page": { "type": "object", "properties": { "id": s(), "section_id": s(), "name": s(), "position": int(), "blocks": { "type": "array", "items": { "oneOf": [reference("Block"), reference("WidgetBlock")] } }, "revision": int(), "created_at": time(), "archived_at": time_null() }, "required": ["id", "section_id", "name", "blocks", "revision"] },
        "PageInput": { "type": "object", "properties": { "name": s(), "position": int(), "blocks": { "type": "array", "items": { "oneOf": [reference("Block"), reference("WidgetBlock")] } } }, "required": ["name"] },
        "PageUpdate": { "type": "object", "properties": { "revision": int(), "name": s(), "position": int(), "blocks": { "type": "array", "items": { "oneOf": [reference("Block"), reference("WidgetBlock")] } } }, "required": ["revision"] },
        "BlockMove": { "type": "object", "description": "`revision` of this page and `to_revision` of the other, as read; `at`: the block's place there, the end by default.",
            "properties": { "revision": int(), "to": s(), "to_revision": int(), "at": int() }, "required": ["revision", "to", "to_revision"] },
        "BlockMoved": { "type": "object", "properties": { "from": reference("Page"), "to": reference("Page") }, "required": ["from", "to"] },
        "FormGroup": group,
        "Form": { "type": "object", "properties": { "id": s(), "collection_id": s(), "name": s(), "groups": arr("FormGroup"), "revision": int(), "created_at": time(), "archived_at": time_null() }, "required": ["id", "collection_id", "name", "groups", "revision"] },
        "FormInput": { "type": "object", "properties": { "name": s(), "groups": arr("FormGroup") }, "required": ["name", "groups"] },
        "FormUpdate": { "type": "object", "properties": { "revision": int(), "name": s(), "groups": arr("FormGroup") }, "required": ["revision"] },
        "FromTemplate": { "type": "object", "properties": { "template": s(), "name": s(), "parent_id": { "type": ["string", "null"] }, "position": int() }, "required": ["template"] },
        "TemplateResult": { "type": "object", "properties": { "section": reference("Section"), "collections": arr("Collection"), "pages": arr("Page") }, "required": ["section", "collections", "pages"] },
        "Compatible": { "type": "object", "properties": {
            "id": s(), "kind": { "enum": ["schema", "view", "form", "process", "action", "widget", "rule", "template"] }, "fits": { "type": "boolean" },
            "collections": strings(),
            "missing": { "type": "array", "items": { "type": "object", "properties": { "needs": s(), "given_by": strings() }, "required": ["needs", "given_by"] } },
        }, "required": ["id", "kind", "fits"] },
    })
}
