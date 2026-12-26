//! A new type for a field of an own table (docs/056): every value converted, or a refusal
//! that says how many records do not fit and changes nothing.

use serde_json::{json, Value as Json};

use super::own_tables::{field, id, start, table};

#[tokio::test]
async fn a_field_takes_a_new_type_when_every_value_fits() {
    let app = crate::testkit::TestApp::new("own-retype").await;
    let (u, ws, sec) = start(&app).await;
    let posts = table(&u, &ws, &sec, "Posts").await;
    field(
        &u,
        &ws,
        &posts,
        json!({ "type": "core.text", "title": "Likes" }),
    )
    .await;
    field(
        &u,
        &ws,
        &posts,
        json!({ "type": "core.text", "title": "Net" }),
    )
    .await;
    let recs = format!("/workspaces/{ws}/collections/{}/records", id(&posts));
    for (likes, net) in [("12", "Telegram"), ("7", "instagram"), ("x", "Telegram")] {
        let r = u
            .post(&recs, json!({ "fields": { "f1": likes, "f2": net } }))
            .await;
        assert_eq!(r.status, 201, "{}", r.body);
    }
    let base = format!("/workspaces/{ws}/collections/{}/fields", id(&posts));
    let rev = || async {
        u.get(&format!("/workspaces/{ws}/collections/{}", id(&posts)))
            .await
            .ok()["revision"]
            .clone()
    };

    // "x" is not a number: refused with the count, nothing changes.
    let r = u
        .post(
            &format!("{base}/f1/type"),
            json!({ "revision": rev().await, "field": { "type": "core.integer" } }),
        )
        .await;
    assert_eq!(r.status, 409, "{}", r.body);
    assert_eq!(r.code(), "type_mismatch");
    assert_eq!(r.body["details"]["records"], 1);
    let list = u.get(&format!("{recs}?sort=created_at")).await.ok();
    assert_eq!(list["items"][2]["fields"]["f1"], "x");

    // Fixed, it goes through: numbers sort as numbers now.
    let x = list["items"][2].clone();
    u.patch(
        &format!("/workspaces/{ws}/records/{}", id(&x)),
        json!({ "revision": x["revision"], "fields": { "f1": "3" } }),
    )
    .await
    .ok();
    let t = u
        .post(
            &format!("{base}/f1/type"),
            json!({ "revision": rev().await, "field": { "type": "core.integer" } }),
        )
        .await
        .ok();
    assert_eq!(t["own"]["fields"][0]["type"], "core.integer");
    let likes = |v: &Json| -> Vec<Json> {
        v["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["fields"]["f1"].clone())
            .collect()
    };
    assert_eq!(
        likes(&u.get(&format!("{recs}?sort=f1")).await.ok()),
        [json!(3), json!(7), json!(12)]
    );
    assert_eq!(
        likes(&u.get(&format!("{recs}?f.f1=gt:5&sort=f1")).await.ok()),
        [json!(7), json!(12)]
    );

    // Text into a choice: each value by an option's title.
    let opts = json!([{ "id": "tg", "title": "Telegram" }, { "id": "ig", "title": "Instagram" }]);
    let t = u
        .post(
            &format!("{base}/f2/type"),
            json!({ "revision": rev().await, "field": { "type": "core.choice", "options": opts } }),
        )
        .await
        .ok();
    assert_eq!(t["own"]["fields"][1]["type"], "core.choice");
    let nets: Vec<Json> = u.get(&format!("{recs}?sort=created_at")).await.ok()["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["fields"]["f2"].clone())
        .collect();
    assert_eq!(nets, [json!("tg"), json!("ig"), json!("tg")]);
    assert_eq!(t["own"]["fields"][1]["title"], "Net", "the title stays");

    // A page filter reads the values: the type is not changed under it.
    let block = json!({ "view": "core.any_table", "collection": id(&posts),
                        "filters": [{ "field": "f1", "op": "gt", "value": "5" }] });
    u.post(
        &format!("/workspaces/{ws}/sections/{sec}/pages"),
        json!({ "name": "Popular", "blocks": [block] }),
    )
    .await
    .ok();
    let r = u
        .post(
            &format!("{base}/f1/type"),
            json!({ "revision": rev().await, "field": { "type": "core.text" } }),
        )
        .await;
    assert_eq!(r.code(), "field_in_use", "{}", r.body);
    let r = u
        .post(
            &format!("{base}/f9/type"),
            json!({ "revision": rev().await, "field": { "type": "core.text" } }),
        )
        .await;
    assert_eq!(r.status, 404, "{}", r.body);
}
