//! What no one gets around: a token has at most its owner's rights, and `explain`
//! about others needs `access.manage` (docs/013).

use serde_json::json;

use super::rights::{id, sees_owner, EDITOR, VIEWER};
use crate::testkit::{Auth, TestApp};

#[tokio::test]
async fn a_token_never_has_more_than_its_owner() {
    let app = TestApp::new("rights-token").await;
    let a = app.user("AZ-00000001").await;
    let (ws, _, coll) = a.notes(&["notes.welcome"]).await;
    let (b, b_id) = app.join(&a, &ws, "AZ-00000002", &[VIEWER], &[]).await;
    sees_owner(&a, &ws, &b_id).await;
    let t = b.post("/tokens", json!({ "name": "full" })).await.ok();
    let tok = app.client(Auth::Token(t["token"].as_str().unwrap().into()));
    let list = format!("/workspaces/{ws}/collections/{coll}/records");
    assert!(!tok.get(&list).await.ok()["items"]
        .as_array()
        .unwrap()
        .is_empty());
    let r = tok.post(&list, json!({ "fields": { "title": "x" } })).await;
    assert_eq!((r.status.as_u16(), r.code()), (403, "no_permission"));
    let r = tok
        .post(
            &format!("/workspaces/{ws}/sections"),
            json!({ "name": "S" }),
        )
        .await;
    assert_eq!(r.status, 403);
}

#[tokio::test]
async fn explain_about_others_needs_access_manage() {
    let app = TestApp::new("rights-explain").await;
    let a = app.user("AZ-00000001").await;
    let (ws, _, coll) = a.notes(&[]).await;
    let owner = id(&a.get(&format!("/workspaces/{ws}/members")).await.ok()[0]);
    let (b, b_id) = app.join(&a, &ws, "AZ-00000002", &[EDITOR], &[]).await;
    let ask = |m: &str| {
        format!("/workspaces/{ws}/access/explain?member={m}&permission=records.update&scope=collection:{coll}")
    };
    let why = a.get(&ask(&b_id)).await.ok();
    assert_eq!(
        (why["allowed"].as_bool(), why["reason"].as_str()),
        (Some(true), Some("grant"))
    );
    assert_eq!(why["winner"]["role"], EDITOR);
    let r = b.get(&ask(&owner)).await;
    assert_eq!((r.status.as_u16(), r.code()), (403, "no_permission"));
    let mine = b
        .get(&format!(
            "/workspaces/{ws}/access/explain?permission=members.invite"
        ))
        .await
        .ok();
    assert_eq!(
        (mine["allowed"].as_bool(), mine["reason"].as_str()),
        (Some(false), Some("nothing"))
    );
    let r = a
        .get(&format!(
            "/workspaces/{ws}/access/explain?permission=no.such"
        ))
        .await;
    assert!(r.status.is_client_error());
}
