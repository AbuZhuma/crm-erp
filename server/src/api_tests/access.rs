//! Who may call what: sessions, tokens, foreign workspaces, limits.

use serde_json::json;

use crate::testkit::{config, Auth, TestApp};

#[tokio::test]
async fn no_auth_is_401_and_unknown_method_is_404() {
    let app = TestApp::new("access-anon").await;
    let anon = app.client(Auth::None);
    assert_eq!(anon.get("/me").await.status, 401);
    assert_eq!(
        app.client(Auth::Token("crm_nope".into()))
            .get("/me")
            .await
            .status,
        401
    );
    let u = app.user("AZ-00000001").await;
    let r = u.get("/no/such/thing").await;
    assert_eq!((r.status.as_u16(), r.code()), (404, "not_found"));
}

#[tokio::test]
async fn a_foreign_workspace_does_not_exist() {
    let app = TestApp::new("access-foreign").await;
    let a = app.user("AZ-00000001").await;
    let b = app.user("AZ-00000002").await;
    let (ws, _, coll) = a.notes(&["notes.welcome"]).await;
    let rec = &a
        .get(&format!("/workspaces/{ws}/collections/{coll}/records"))
        .await
        .ok()["items"][0];
    let rec_id = rec["id"].as_str().unwrap();
    for path in [
        format!("/workspaces/{ws}"),
        format!("/workspaces/{ws}/collections/{coll}/records"),
        format!("/workspaces/{ws}/records/{rec_id}"),
    ] {
        assert_eq!(b.get(&path).await.status, 404, "{path}");
    }
    let r = b
        .patch(
            &format!("/workspaces/{ws}"),
            json!({ "revision": 1, "name": "Mine" }),
        )
        .await;
    assert_eq!(r.status, 404);
    assert_eq!(b.get("/workspaces").await.ok().as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn tokens_read_only_and_scoped() {
    let app = TestApp::new("access-tokens").await;
    let u = app.user("AZ-00000001").await;
    let (ws, _, coll) = u.notes(&[]).await;
    let (other, _, _) = u.notes(&[]).await;

    let ro = u
        .post("/tokens", json!({ "name": "reader", "read_only": true }))
        .await;
    assert_eq!(ro.status, 201);
    let ro = app.client(Auth::Token(ro.body["token"].as_str().unwrap().into()));
    assert_eq!(ro.get("/me").await.ok()["read_only"], true);
    let records = format!("/workspaces/{ws}/collections/{coll}/records");
    ro.get(&records).await.ok();
    let r = ro
        .post(&records, json!({ "fields": { "title": "x" } }))
        .await;
    assert_eq!((r.status.as_u16(), r.code()), (403, "read_only_token"));
    // Tokens are managed from a session only.
    assert_eq!(
        ro.post("/tokens", json!({ "name": "more" })).await.status,
        403
    );

    let scoped = u
        .post("/tokens", json!({ "name": "one", "workspaces": [ws] }))
        .await
        .ok();
    let id = scoped["id"].as_str().unwrap().to_string();
    let scoped = app.client(Auth::Token(scoped["token"].as_str().unwrap().into()));
    scoped
        .post(&records, json!({ "fields": { "title": "x" } }))
        .await
        .ok();
    assert_eq!(
        scoped.get(&format!("/workspaces/{other}")).await.status,
        404
    );
    assert_eq!(
        scoped
            .get("/workspaces")
            .await
            .ok()
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        scoped
            .post("/workspaces", json!({ "name": "New" }))
            .await
            .status,
        403
    );

    // The list never shows secrets; a revoked token stops working.
    let list = u.get("/tokens").await.ok();
    assert!(list
        .as_array()
        .unwrap()
        .iter()
        .all(|t| t.get("token").is_none()));
    assert_eq!(
        u.delete(&format!("/tokens/{id}"), json!({})).await.status,
        204
    );
    assert_eq!(scoped.get("/me").await.status, 401);
}

#[tokio::test]
async fn own_workspace_limit() {
    let mut cfg = config("access-limit");
    cfg.max_own_workspaces = 3;
    let app = TestApp::with(cfg).await;
    let u = app.user("AZ-00000001").await;
    let mut ids = Vec::new();
    for i in 0..3 {
        ids.push(
            u.post("/workspaces", json!({ "name": format!("W{i}") }))
                .await
                .ok()["id"]
                .as_str()
                .unwrap()
                .to_string(),
        );
    }
    let r = u.post("/workspaces", json!({ "name": "W3" })).await;
    assert_eq!((r.status.as_u16(), r.code()), (409, "limit_reached"));
    // An archived workspace does not count; restoring it over the limit is refused.
    u.post(&format!("/workspaces/{}/archive", ids[0]), json!({}))
        .await
        .ok();
    u.post("/workspaces", json!({ "name": "W3" })).await.ok();
    let r = u
        .post(&format!("/workspaces/{}/restore", ids[0]), json!({}))
        .await;
    assert_eq!(r.code(), "limit_reached");
}

#[tokio::test]
async fn archived_workspace_is_read_only() {
    let app = TestApp::new("access-archived").await;
    let u = app.user("AZ-00000001").await;
    let (ws, _, coll) = u.notes(&[]).await;
    u.post(&format!("/workspaces/{ws}/archive"), json!({}))
        .await
        .ok();
    let records = format!("/workspaces/{ws}/collections/{coll}/records");
    u.get(&records).await.ok();
    let r = u
        .post(&records, json!({ "fields": { "title": "x" } }))
        .await;
    assert_eq!((r.status.as_u16(), r.code()), (409, "archived"));
    u.post(&format!("/workspaces/{ws}/restore"), json!({}))
        .await
        .ok();
    u.post(&records, json!({ "fields": { "title": "x" } }))
        .await
        .ok();
}

#[tokio::test]
async fn bodies_must_be_json() {
    let app = TestApp::new("access-json").await;
    let u = app.user("AZ-00000001").await;
    let r = u
        .post("/workspaces", json!({ "name": "A", "extra": 1 }))
        .await;
    assert_eq!((r.status.as_u16(), r.code()), (400, "invalid_body"));
    let r = u.post("/workspaces", json!({ "name": "  " })).await;
    assert_eq!((r.status.as_u16(), r.code()), (422, "invalid_name"));
}
