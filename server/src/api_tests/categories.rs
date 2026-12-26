//! Categories of sections (docs/053): top-level headings that hold only sections.

use serde_json::{json, Value as Json};

use crate::testkit::TestApp;

fn id(v: &Json) -> &str {
    v["id"].as_str().unwrap()
}

#[tokio::test]
async fn a_category_holds_sections_only() {
    let app = TestApp::new("cat-holds").await;
    let u = app.user("AZ-00000001").await;
    let (ws, sec, coll) = u.notes(&[]).await;
    let base = format!("/workspaces/{ws}/sections");
    let cat = u
        .post(&base, json!({ "name": "Sales", "kind": "category" }))
        .await
        .ok();
    assert_eq!(cat["kind"], "category");
    let plain = u.post(&base, json!({ "name": "Plain" })).await.ok();
    assert_eq!(plain["kind"], "section");
    let r = u
        .post(&base, json!({ "name": "X", "kind": "folder" }))
        .await;
    assert_eq!(r.status, 422, "{}", r.body);

    // Sections go in, by creation or by a move.
    let inside = u
        .post(&base, json!({ "name": "Leads", "parent_id": cat["id"] }))
        .await
        .ok();
    assert_eq!(inside["parent_id"], cat["id"]);
    let old = u.get(&format!("{base}/{sec}")).await.ok();
    let moved = u
        .patch(
            &format!("{base}/{sec}"),
            json!({ "revision": old["revision"], "parent_id": cat["id"] }),
        )
        .await
        .ok();
    assert_eq!(moved["parent_id"], cat["id"]);

    // A category stands at the top level only.
    let r = u
        .post(
            &base,
            json!({ "name": "Deep", "kind": "category", "parent_id": plain["id"] }),
        )
        .await;
    assert_eq!(r.status, 422, "{}", r.body);
    let r = u
        .patch(
            &format!("{base}/{}", id(&cat)),
            json!({ "revision": cat["revision"], "parent_id": plain["id"] }),
        )
        .await;
    assert_eq!(r.status, 422, "{}", r.body);

    // No collections or pages in it.
    let r = u
        .post(
            &format!("/workspaces/{ws}/collections"),
            json!({ "section_id": cat["id"], "schema": "notes.note" }),
        )
        .await;
    assert_eq!(r.status, 422, "{}", r.body);
    let r = u
        .patch(
            &format!("/workspaces/{ws}/collections/{coll}"),
            json!({ "revision": 1, "section_id": cat["id"] }),
        )
        .await;
    assert_eq!(r.status, 422, "{}", r.body);
    let table = json!({ "view": "notes.table", "collection": coll });
    let r = u
        .post(
            &format!("{base}/{}/pages", id(&cat)),
            json!({ "name": "P", "blocks": [table] }),
        )
        .await;
    assert_eq!(r.status, 422, "{}", r.body);
}

#[tokio::test]
async fn only_an_empty_category_is_archived() {
    let app = TestApp::new("cat-archive").await;
    let u = app.user("AZ-00000001").await;
    let ws = u.post("/workspaces", json!({ "name": "W" })).await.ok()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let base = format!("/workspaces/{ws}/sections");
    let cat = u
        .post(&base, json!({ "name": "Sales", "kind": "category" }))
        .await
        .ok();
    let leads = u
        .post(&base, json!({ "name": "Leads", "parent_id": cat["id"] }))
        .await
        .ok();
    let r = u
        .post(&format!("{base}/{}/archive", id(&cat)), json!({}))
        .await;
    assert_eq!(r.status, 409, "{}", r.body);
    assert_eq!(r.code(), "category_not_empty");
    u.post(&format!("{base}/{}/archive", id(&leads)), json!({}))
        .await
        .ok();
    let archived = u
        .post(&format!("{base}/{}/archive", id(&cat)), json!({}))
        .await
        .ok();
    assert!(archived["archived_at"].is_string());
}
