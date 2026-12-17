//! Workspaces, sections and collections.

use serde_json::json;

use crate::testkit::TestApp;

#[tokio::test]
async fn workspace_lifecycle() {
    let app = TestApp::new("st-ws").await;
    let u = app.user("AZ-00000001").await;
    let ws = u.post("/workspaces", json!({ "name": " Shop " })).await;
    assert_eq!(ws.status, 201);
    let ws = ws.body;
    assert_eq!(ws["name"], "Shop");
    assert_eq!(ws["owner"], "AZ-00000001");
    let id = ws["id"].as_str().unwrap();
    let renamed = u
        .patch(
            &format!("/workspaces/{id}"),
            json!({ "revision": ws["revision"], "name": "Store" }),
        )
        .await
        .ok();
    assert_eq!(renamed["revision"], ws["revision"].as_i64().unwrap() + 1);
    let members = u.get(&format!("/workspaces/{id}/members")).await.ok();
    assert_eq!(members.as_array().unwrap().len(), 1);
    assert_eq!(u.get("/workspaces").await.ok()[0]["name"], "Store");
    let me = u.get("/me").await.ok();
    assert_eq!(me["via"], "ui");
}

#[tokio::test]
async fn sections_form_a_tree() {
    let app = TestApp::new("st-sections").await;
    let u = app.user("AZ-00000001").await;
    let ws = u.post("/workspaces", json!({ "name": "W" })).await.ok()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let base = format!("/workspaces/{ws}/sections");
    let a = u.post(&base, json!({ "name": "A" })).await.ok();
    let b = u
        .post(&base, json!({ "name": "B", "position": 0 }))
        .await
        .ok();
    let a1 = u
        .post(&base, json!({ "name": "A1", "parent_id": a["id"] }))
        .await
        .ok();
    let list = u.get(&base).await.ok();
    let names: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["parent_id"].is_null())
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["B", "A"]);

    // A section cannot move under itself or its own child.
    let path = |s: &serde_json::Value| format!("{base}/{}", s["id"].as_str().unwrap());
    let r = u
        .patch(
            &path(&a),
            json!({ "revision": a["revision"], "parent_id": a1["id"] }),
        )
        .await;
    assert_eq!(r.status, 422, "{}", r.body);
    let moved = u
        .patch(
            &path(&a1),
            json!({ "revision": a1["revision"], "parent_id": null }),
        )
        .await
        .ok();
    assert!(moved["parent_id"].is_null());
    let r = u
        .post(&base, json!({ "name": "X", "parent_id": "nope" }))
        .await;
    assert_eq!(r.status, 422, "{}", r.body);
    u.post(&format!("{}/archive", path(&b)), json!({}))
        .await
        .ok();
    assert!(u.get(&path(&b)).await.ok()["archived_at"].is_string());
    let restored = u
        .post(&format!("{}/restore", path(&b)), json!({}))
        .await
        .ok();
    assert!(restored["archived_at"].is_null());
}

#[tokio::test]
async fn collections_from_schemas() {
    let app = TestApp::new("st-coll").await;
    let u = app.user("AZ-00000001").await;
    let (ws, sec, coll) = u.notes(&["notes.welcome"]).await;
    let c = u
        .get(&format!("/workspaces/{ws}/collections/{coll}"))
        .await
        .ok();
    assert_eq!(c["schema"], "notes.note");
    assert_eq!(c["section_id"], sec.as_str());
    assert!(!c["name"].as_str().unwrap().is_empty());
    let recs = u
        .get(&format!("/workspaces/{ws}/collections/{coll}/records"))
        .await
        .ok();
    assert_eq!(recs["items"].as_array().unwrap().len(), 1);
    assert_eq!(recs["items"][0]["fields"]["pinned"], true);

    let r = u
        .post(
            &format!("/workspaces/{ws}/collections"),
            json!({ "section_id": sec, "schema": "notes.nope" }),
        )
        .await;
    assert_eq!(r.status, 422, "{}", r.body);
    let renamed = u
        .patch(
            &format!("/workspaces/{ws}/collections/{coll}"),
            json!({ "revision": c["revision"], "name": "Ideas" }),
        )
        .await
        .ok();
    assert_eq!(renamed["name"], "Ideas");
    u.post(
        &format!("/workspaces/{ws}/collections/{coll}/archive"),
        json!({}),
    )
    .await
    .ok();
    let r = u
        .post(
            &format!("/workspaces/{ws}/collections/{coll}/records"),
            json!({ "fields": { "title": "x" } }),
        )
        .await;
    assert_eq!(r.status, 409);
    let restored = u
        .post(
            &format!("/workspaces/{ws}/collections/{coll}/restore"),
            json!({}),
        )
        .await
        .ok();
    assert!(restored["archived_at"].is_null());
}

#[tokio::test]
async fn catalog_and_discovery() {
    let app = TestApp::new("st-catalog").await;
    let u = app.user("AZ-00000001").await;
    let cat = u.get("/catalog").await.ok();
    assert!(cat.to_string().contains("notes.note"));
    let detail = u.get("/catalog/notes.note").await.ok();
    assert!(detail.to_string().contains("title"));
    assert_eq!(u.get("/catalog/notes.nope").await.status, 404);

    let (_, _, coll) = u.notes(&[]).await;
    let doc = u.get("/discovery").await.ok();
    let problems = crate::discovery::tests::check(&doc);
    assert!(problems.is_empty(), "{problems:#?}");
    assert!(
        doc["components"]["schemas"]
            .get(format!("Record.{coll}"))
            .is_some(),
        "{}",
        doc["components"]["schemas"]
    );
}
