//! User fields of a collection: add, use, change, remove.

use serde_json::json;

use crate::testkit::TestApp;

#[tokio::test]
async fn user_fields_flow() {
    let app = TestApp::new("uf-flow").await;
    let u = app.user("AZ-00000001").await;
    let (ws, _, coll) = u.notes(&[]).await;
    let cpath = format!("/workspaces/{ws}/collections/{coll}");
    let rpath = format!("{cpath}/records");
    let rev = |c: &serde_json::Value| c["revision"].clone();

    let c = u.get(&cpath).await.ok();
    let r = u.post(&format!("{cpath}/fields"), json!({ "revision": rev(&c), "field": { "id": "title", "type": "core.text", "title": "T" } })).await;
    assert_eq!(r.code(), "field_exists");
    let r = u.post(&format!("{cpath}/fields"), json!({ "revision": rev(&c), "field": { "id": "x", "type": "core.nope", "title": "X" } })).await;
    assert_eq!(r.status, 422);
    let c = u
        .post(&format!("{cpath}/fields"), json!({ "revision": rev(&c), "field": { "id": "price", "type": "core.money", "title": { "ru": "Цена", "en": "Price" }, "currencies": ["KGS", "USD"] } }))
        .await;
    assert_eq!(c.status, 201, "{}", c.body);
    let c = c.body;
    assert_eq!(c["fields"][0]["id"], "price");

    let r = u.post(&rpath, json!({ "fields": { "title": "A" }, "extra": { "price": { "amount": "10.5", "currency": "EUR" } } })).await;
    assert_eq!(r.body["field"], "extra.price", "{}", r.body);
    let rec = u.post(&rpath, json!({ "fields": { "title": "A" }, "extra": { "price": { "amount": "10.5", "currency": "KGS" } } })).await.ok();
    assert_eq!(
        rec["extra"]["price"],
        json!({ "amount": "10.50", "currency": "KGS" })
    );
    u.post(&rpath, json!({ "fields": { "title": "B" } }))
        .await
        .ok();

    // Making it required needs every record to have a value.
    let r = u
        .patch(
            &format!("{cpath}/fields/price"),
            json!({ "revision": rev(&c), "required": true }),
        )
        .await;
    assert_eq!(r.code(), "field_has_gaps");
    let c = u
        .patch(
            &format!("{cpath}/fields/price"),
            json!({ "revision": rev(&c), "title": "Cost" }),
        )
        .await
        .ok();
    assert_eq!(c["fields"][0]["title"], "Cost");

    // A field with data stays; once cleared it can go.
    let r = u
        .delete(
            &format!("{cpath}/fields/price"),
            json!({ "revision": rev(&c) }),
        )
        .await;
    assert_eq!(
        (r.code(), &r.body["details"]["records"]),
        ("field_has_data", &json!(1))
    );
    let rec_path = format!("/workspaces/{ws}/records/{}", rec["id"].as_str().unwrap());
    let cleared = u
        .patch(
            &rec_path,
            json!({ "revision": rec["revision"], "extra": { "price": null } }),
        )
        .await
        .ok();
    assert!(cleared["extra"].get("price").is_none_or(|v| v.is_null()));
    let c = u
        .delete(
            &format!("{cpath}/fields/price"),
            json!({ "revision": rev(&c) }),
        )
        .await
        .ok();
    assert_eq!(c["fields"], json!([]));
}
