//! The section builder: sections from templates, pages, own forms, compatibility.

use serde_json::{json, Value as Json};

use super::rights::{EDITOR, VIEWER};
use crate::testkit::TestApp;

fn id(v: &Json) -> String {
    v["id"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn a_template_makes_a_whole_section() {
    let app = TestApp::new("b-template").await;
    let u = app.user("AZ-00000001").await;
    let ws = id(&u.post("/workspaces", json!({ "name": "W" })).await.ok());
    let made = u
        .post(
            &format!("/workspaces/{ws}/sections/from-template"),
            json!({ "template": "notes.notes" }),
        )
        .await;
    assert_eq!(made.status, 201, "{}", made.body);
    let made = made.body;
    assert_eq!(made["section"]["name"], "Заметки");
    assert_eq!(made["section"]["template_id"], "notes.notes");
    let coll = id(&made["collections"][0]);
    let pages = made["pages"].as_array().unwrap();
    assert_eq!(pages.len(), 2);
    assert_eq!(pages[0]["name"], "Все");
    // The ready view and form are copied into the block (docs/070); its own filters stay.
    let cards = &pages[1]["blocks"][0];
    assert_eq!(cards["view"], "core.any_cards");
    assert_eq!(cards["collection"], coll.as_str());
    assert_eq!(cards["filters"][0]["field"], "pinned");
    assert_eq!(cards["columns"], json!(["title", "day", "body"]));
    assert_eq!(cards["badge"], "status");
    assert_eq!(cards["sort"]["field"], "updated_at");
    assert_eq!(cards.get("form"), None);
    assert!(cards["groups"][0]["fields"].is_array(), "{cards}");
    // The dataset came with it.
    let records = u
        .get(&format!("/workspaces/{ws}/collections/{coll}/records"))
        .await
        .ok();
    assert_eq!(records["items"].as_array().unwrap().len(), 1);
    // One command: the journal has the section, the collection, the record and pages.
    let changes = u.get(&format!("/workspaces/{ws}/changes")).await.ok();
    let kinds: Vec<&str> = changes["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["entity"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        [
            "workspace",
            "section",
            "collection",
            "record",
            "page",
            "page"
        ]
    );

    let r = u
        .post(
            &format!("/workspaces/{ws}/sections/from-template"),
            json!({ "template": "notes.nope" }),
        )
        .await;
    assert_eq!((r.status.as_u16(), r.code()), (422, "unknown_template"));
}

#[tokio::test]
async fn a_failing_template_leaves_nothing() {
    let app = TestApp::new("b-atomic").await;
    let u = app.user("AZ-00000001").await;
    let ws = id(&u.post("/workspaces", json!({ "name": "W" })).await.ok());
    // An archived parent refuses the place, after nothing was written yet; a missing
    // right refuses it the same way. Either way no section, collection or page remains.
    let parent = u
        .post(
            &format!("/workspaces/{ws}/sections"),
            json!({ "name": "P" }),
        )
        .await
        .ok();
    u.post(
        &format!("/workspaces/{ws}/sections/{}/archive", id(&parent)),
        json!({}),
    )
    .await
    .ok();
    let r = u
        .post(
            &format!("/workspaces/{ws}/sections/from-template"),
            json!({ "template": "notes.notes", "parent_id": id(&parent) }),
        )
        .await;
    assert_eq!(r.status, 422, "{}", r.body);
    let (viewer, _) = app.join(&u, &ws, "AZ-00000002", &[VIEWER], &[]).await;
    let r = viewer
        .post(
            &format!("/workspaces/{ws}/sections/from-template"),
            json!({ "template": "notes.notes" }),
        )
        .await;
    assert_eq!(r.status, 403, "{}", r.body);
    let sections = u.get(&format!("/workspaces/{ws}/sections")).await.ok();
    assert_eq!(sections.as_array().unwrap().len(), 1);
    let collections = u.get(&format!("/workspaces/{ws}/collections")).await.ok();
    assert!(collections.as_array().unwrap().is_empty());
}

#[tokio::test]
async fn pages_and_blocks_are_checked() {
    let app = TestApp::new("b-pages").await;
    let u = app.user("AZ-00000001").await;
    let (ws, sec, coll) = u.notes(&[]).await;
    let base = format!("/workspaces/{ws}/sections/{sec}/pages");
    let block = |extra: Json| {
        let mut b = json!({ "view": "notes.table", "collection": coll });
        b.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        b
    };
    let page = u
        .post(&base, json!({ "name": "Все", "blocks": [block(json!({ "columns": ["title", "@owner"], "sort": { "field": "day", "dir": "desc" } }))] }))
        .await;
    assert_eq!(page.status, 201, "{}", page.body);
    let page = page.body;
    for (bad, field) in [
        (
            json!({ "view": "notes.nope", "collection": coll }),
            "blocks.0.view",
        ),
        (
            json!({ "view": "notes.table", "collection": "x" }),
            "blocks.0.collection",
        ),
        (block(json!({ "columns": ["ghost"] })), "blocks.0"),
        (
            block(json!({ "filters": [{ "field": "status", "op": "eq", "value": "lost" }] })),
            "blocks.0",
        ),
        (block(json!({ "form": "nope" })), "blocks.0.form"),
    ] {
        let r = u.post(&base, json!({ "name": "X", "blocks": [bad] })).await;
        assert_eq!(
            (r.status.as_u16(), r.body["field"].as_str()),
            (422, Some(field)),
            "{}",
            r.body
        );
    }
    // A second page goes first; the first one moves to position 1.
    let second = u
        .post(&base, json!({ "name": "Карточки", "position": 0, "blocks": [{ "view": "notes.cards", "collection": coll, "form": "notes.note_form" }] }))
        .await
        .ok();
    let list = u.get(&base).await.ok();
    let names: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Карточки", "Все"]);
    // Changes need the revision read.
    let path = format!("/workspaces/{ws}/pages/{}", id(&page));
    let r = u.patch(&path, json!({ "revision": 99, "name": "Y" })).await;
    assert_eq!((r.status.as_u16(), r.code()), (409, "revision_conflict"));
    let renamed = u
        .patch(
            &path,
            json!({ "revision": page["revision"], "name": "Таблица", "blocks": [] }),
        )
        .await
        .ok();
    assert_eq!(renamed["blocks"], json!([]));
    u.post(&format!("{path}/archive"), json!({})).await.ok();
    let restored = u.post(&format!("{path}/restore"), json!({})).await.ok();
    assert!(restored["archived_at"].is_null());
    // The workspace page carries live pages and opens a page on its first block.
    let html = u
        .page(
            axum::http::Method::GET,
            &format!("/w/{ws}/s/{sec}?page={}", id(&second)),
        )
        .await;
    assert!(
        html.body
            .as_str()
            .unwrap()
            .contains(&format!("\"block\":\"{}:0\"", id(&second))),
        "{}",
        html.body
    );
}

#[tokio::test]
async fn pages_need_configure_rights() {
    let app = TestApp::new("b-page-rights").await;
    let u = app.user("AZ-00000001").await;
    let (ws, sec, coll) = u.notes(&[]).await;
    let base = format!("/workspaces/{ws}/sections/{sec}/pages");
    let page = u
        .post(
            &base,
            json!({ "name": "A", "blocks": [{ "view": "notes.table", "collection": coll }] }),
        )
        .await
        .ok();
    let (editor, _) = app.join(&u, &ws, "AZ-00000002", &[EDITOR], &[]).await;
    assert_eq!(editor.get(&base).await.ok().as_array().unwrap().len(), 1);
    let r = editor.post(&base, json!({ "name": "B" })).await;
    assert_eq!(r.status, 403, "{}", r.body);
    let r = editor
        .patch(
            &format!("/workspaces/{ws}/pages/{}", id(&page)),
            json!({ "revision": 1, "name": "C" }),
        )
        .await;
    assert_eq!(r.status, 403, "{}", r.body);
    // Someone else's workspace does not exist.
    let other = app.user("AZ-00000003").await;
    assert_eq!(other.get(&base).await.status, 404);
    assert_eq!(
        other
            .get(&format!("/workspaces/{ws}/pages/{}", id(&page)))
            .await
            .status,
        404
    );
}

#[tokio::test]
async fn own_forms() {
    let app = TestApp::new("b-forms").await;
    let u = app.user("AZ-00000001").await;
    let (ws, sec, coll) = u.notes(&[]).await;
    let coll_path = format!("/workspaces/{ws}/collections/{coll}");
    let c = u.get(&coll_path).await.ok();
    u.post(
        &format!("{coll_path}/fields"),
        json!({ "revision": c["revision"], "field": { "id": "phone", "type": "core.text", "title": "Телефон" } }),
    )
    .await
    .ok();
    let base = format!("{coll_path}/forms");
    let groups = json!([
        { "title": " Главное ", "columns": 2, "fields": ["title", "phone"] },
        { "title": "Текст", "fields": ["body"] },
    ]);
    let form = u
        .post(&base, json!({ "name": "Короткая", "groups": groups }))
        .await;
    assert_eq!(form.status, 201, "{}", form.body);
    let form = form.body;
    assert_eq!(form["groups"][0]["title"], "Главное");
    assert_eq!(form["groups"][1]["columns"], 1);
    for bad in [
        json!([{ "title": "A", "fields": ["ghost"] }]),
        json!([{ "title": "A", "fields": ["title"] }, { "title": "B", "fields": ["title"] }]),
        json!([{ "title": "A", "columns": 5, "fields": ["title"] }]),
        json!([]),
    ] {
        let r = u.post(&base, json!({ "name": "X", "groups": bad })).await;
        assert_eq!(
            (r.status.as_u16(), r.code()),
            (422, "invalid_groups"),
            "{}",
            r.body
        );
    }
    // A block may use the collection's own form, not another collection's.
    let pages = format!("/workspaces/{ws}/sections/{sec}/pages");
    let r = u
        .post(&pages, json!({ "name": "P", "blocks": [{ "view": "notes.table", "collection": coll, "form": id(&form) }] }))
        .await;
    assert_eq!(r.status, 201, "{}", r.body);
    let other = u
        .post(
            &format!("/workspaces/{ws}/collections"),
            json!({ "section_id": sec, "schema": "notes.note" }),
        )
        .await
        .ok();
    let r = u
        .post(&pages, json!({ "name": "Q", "blocks": [{ "view": "notes.table", "collection": id(&other), "form": id(&form) }] }))
        .await;
    assert_eq!(r.status, 422, "{}", r.body);
    let path = format!("/workspaces/{ws}/forms/{}", id(&form));
    let changed = u
        .patch(
            &path,
            json!({ "revision": form["revision"], "name": "Длинная" }),
        )
        .await
        .ok();
    assert_eq!(changed["name"], "Длинная");
    assert_eq!(u.get(&base).await.ok().as_array().unwrap().len(), 1);
    let (editor, _) = app.join(&u, &ws, "AZ-00000002", &[EDITOR], &[]).await;
    let r = editor
        .post(
            &base,
            json!({ "name": "E", "groups": [{ "title": "A", "fields": ["title"] }] }),
        )
        .await;
    assert_eq!(r.status, 403, "{}", r.body);
}

#[tokio::test]
async fn compatible_details_say_why_not() {
    let app = TestApp::new("b-compat").await;
    let u = app.user("AZ-00000001").await;
    let ws = id(&u.post("/workspaces", json!({ "name": "W" })).await.ok());
    let sec = id(&u
        .post(
            &format!("/workspaces/{ws}/sections"),
            json!({ "name": "S" }),
        )
        .await
        .ok());
    let path = format!("/workspaces/{ws}/sections/{sec}/compatible");
    let find = |list: &Json, id: &str| {
        list.as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == id)
            .cloned()
            .unwrap()
    };
    let list = u.get(&path).await.ok();
    let view = find(&list, "notes.table");
    assert_eq!(view["fits"], false);
    assert_eq!(view["missing"][0]["needs"], "notes.note");
    assert_eq!(view["missing"][0]["given_by"], json!(["notes.note"]));
    assert_eq!(find(&list, "notes.note")["fits"], true);
    assert_eq!(find(&list, "notes.notes")["kind"], "template");
    let coll = u
        .post(
            &format!("/workspaces/{ws}/collections"),
            json!({ "section_id": sec, "schema": "notes.note" }),
        )
        .await
        .ok();
    let list = u.get(&path).await.ok();
    let view = find(&list, "notes.table");
    assert_eq!(view["fits"], true);
    assert_eq!(view["collections"], json!([id(&coll)]));
    assert!(view.get("missing").is_none());
    let catalog = u.get("/catalog").await.ok();
    assert_eq!(catalog["views"][0]["kind"], "view");
    assert_eq!(catalog["view_kinds"].as_array().unwrap().len(), 3);
    assert!(u.get("/catalog/notes.notes").await.ok()["wiki"]["ru"].is_string());
}
