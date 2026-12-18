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

/// User fields filter and sort like schema fields: by the stored value, so money and
/// date-times compare as numbers, not as text.
#[tokio::test]
async fn user_fields_filter_and_sort() {
    let app = TestApp::new("uf-filter").await;
    let u = app.user("AZ-00000001").await;
    let (ws, _, coll) = u.notes(&[]).await;
    let cpath = format!("/workspaces/{ws}/collections/{coll}");
    let rpath = format!("{cpath}/records");
    let mut c = u.get(&cpath).await.ok();
    for field in [
        json!({ "id": "price", "type": "core.money", "title": "Price" }),
        json!({ "id": "due", "type": "core.datetime", "title": "Due" }),
        json!({ "id": "kind", "type": "core.choice", "title": "Kind", "options": [{ "id": "a", "title": "A" }, { "id": "b", "title": "B" }] }),
    ] {
        c = u
            .post(
                &format!("{cpath}/fields"),
                json!({ "revision": c["revision"], "field": field }),
            )
            .await
            .ok();
    }
    // As text "9.00" > "10.00" > "100.00"; as money the order is the other way.
    for (title, amount, due, kind) in [
        ("nine", "9", "2026-03-01T10:00:00Z", "a"),
        ("ten", "10", "2026-01-01T10:00:00.5Z", "b"),
        ("hundred", "100", "2026-02-01T10:00:00Z", "a"),
    ] {
        u.post(&rpath, json!({ "fields": { "title": title }, "extra": { "price": { "amount": amount, "currency": "KGS" }, "due": due, "kind": kind } }))
            .await
            .ok();
    }
    u.post(&rpath, json!({ "fields": { "title": "empty" } }))
        .await
        .ok();
    let titles = |page: &serde_json::Value| -> Vec<String> {
        page["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["fields"]["title"].as_str().unwrap().to_string())
            .collect()
    };

    let page = u.get(&format!("{rpath}?sort=-price")).await.ok();
    assert_eq!(titles(&page), ["hundred", "ten", "nine", "empty"]);
    let page = u.get(&format!("{rpath}?f.price=gte:10")).await.ok();
    assert_eq!(titles(&page), ["ten", "hundred"]);
    let page = u
        .get(&format!("{rpath}?sort=due&f.due=notempty"))
        .await
        .ok();
    assert_eq!(titles(&page), ["ten", "hundred", "nine"]);
    let page = u
        .get(&format!("{rpath}?f.kind=eq:a&sort=-price&count=true"))
        .await
        .ok();
    assert_eq!(
        (titles(&page), &page["count"]),
        (vec!["hundred".to_string(), "nine".to_string()], &json!(2))
    );
    let page = u.get(&format!("{rpath}?f.kind=empty")).await.ok();
    assert_eq!(titles(&page), ["empty"]);

    // The cursor walks a user-field sort exactly once over every record.
    let mut seen = Vec::new();
    let mut next = format!("{rpath}?sort=price&limit=1");
    loop {
        let page = u.get(&next).await.ok();
        seen.extend(titles(&page));
        match page["next_cursor"].as_str() {
            Some(cur) => next = format!("{rpath}?sort=price&limit=1&cursor={cur}"),
            None => break,
        }
    }
    assert_eq!(seen, ["empty", "nine", "ten", "hundred"]);

    let r = u.get(&format!("{rpath}?f.kind=lt:a")).await;
    assert_eq!(r.code(), "invalid_filter");
}
