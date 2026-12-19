//! Field types added in docs/023: a member of the workspace (with `me` in filters) and
//! several options from a list.

use serde_json::json;

use super::rights::{id, EDITOR};
use crate::testkit::TestApp;

#[tokio::test]
async fn member_and_multi_fields() {
    let app = TestApp::new("ft-member").await;
    let a = app.user("AZ-00000001").await;
    let ws = id(&a.post("/workspaces", json!({ "name": "W" })).await.ok());
    let made = a
        .post(
            &format!("/workspaces/{ws}/sections/from-template"),
            json!({ "template": "requests.requests" }),
        )
        .await
        .ok();
    let coll = id(&made["collections"][0]);
    let (b, b_member) = app.join(&a, &ws, "AZ-00000002", &[EDITOR], &[]).await;
    let records = format!("/workspaces/{ws}/collections/{coll}/records");

    // Only a member of this workspace who is in it.
    let r = a
        .post(&records, json!({ "fields": { "title": "X", "assignee": "0193d2a4-7c1e-7b3a-9f00-3c2d1e0f4a5b" } }))
        .await;
    assert_eq!(
        (r.code(), r.body["field"].as_str()),
        ("invalid_member", Some("fields.assignee"))
    );
    // An editor sees their own records only, so the editor makes them.
    let rec = b
        .post(&records, json!({ "fields": { "title": "Laptop", "assignee": b_member, "tags": ["equipment", "urgent"] } }))
        .await
        .ok();
    assert_eq!(
        rec["fields"]["tags"],
        json!(["urgent", "equipment"]),
        "in the order of the options"
    );
    b.post(
        &records,
        json!({ "fields": { "title": "Trip", "tags": ["travel"] } }),
    )
    .await
    .ok();

    // `me` is whoever asks.
    let mine = format!("{records}?f.assignee=eq:me");
    assert_eq!(
        b.get(&mine).await.ok()["items"].as_array().unwrap().len(),
        1
    );
    assert_eq!(
        a.get(&mine).await.ok()["items"].as_array().unwrap().len(),
        0
    );

    let urgent = a
        .get(&format!("{records}?f.tags=contains:urgent"))
        .await
        .ok();
    assert_eq!(urgent["items"].as_array().unwrap().len(), 1);
    let r = a.get(&format!("{records}?f.tags=contains:nope")).await;
    assert_eq!(r.code(), "invalid_filter");
    let r = a.get(&format!("{records}?f.tags=eq:urgent")).await;
    assert_eq!(r.code(), "invalid_filter");
}
