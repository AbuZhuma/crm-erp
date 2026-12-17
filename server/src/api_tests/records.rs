//! Records: values, lists with filters, sorting and cursors.

use serde_json::{json, Value as Json};

use crate::testkit::{enc, Client, TestApp};

fn titles(page: &Json) -> Vec<String> {
    page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["fields"]["title"].as_str().unwrap().to_string())
        .collect()
}

/// Every page of a list, following `next_cursor`.
async fn all_pages(u: &Client<'_>, path: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut url = path.to_string();
    loop {
        let page = u.get(&url).await.ok();
        out.extend(titles(&page));
        match page["next_cursor"].as_str() {
            Some(c) => url = format!("{path}&cursor={c}"),
            None => return out,
        }
    }
}

#[tokio::test]
async fn values_are_checked_and_normalised() {
    let app = TestApp::new("rec-values").await;
    let u = app.user("AZ-00000001").await;
    let (ws, _, coll) = u.notes(&[]).await;
    let path = format!("/workspaces/{ws}/collections/{coll}/records");

    let r = u.post(&path, json!({ "fields": {} })).await;
    assert_eq!(
        (r.status.as_u16(), r.code(), r.body["field"].as_str()),
        (422, "required", Some("fields.title"))
    );
    let r = u
        .post(
            &path,
            json!({ "fields": { "title": "x", "status": "maybe" } }),
        )
        .await;
    assert_eq!(r.body["field"], "fields.status", "{}", r.body);
    let r = u
        .post(
            &path,
            json!({ "fields": { "title": "x", "day": "2026-02-30" } }),
        )
        .await;
    assert_eq!(r.body["field"], "fields.day");
    let r = u
        .post(&path, json!({ "fields": { "title": "x", "nope": 1 } }))
        .await;
    assert_eq!(r.body["field"], "fields.nope");
    let r = u
        .post(&path, json!({ "fields": { "title": "x".repeat(201) } }))
        .await;
    assert_eq!(r.status, 422);

    let rec = u.post(&path, json!({ "fields": { "title": "  Hello ", "day": "2026-12-17", "pinned": true, "body": "" } })).await.ok();
    let f = &rec["fields"];
    assert_eq!(f["day"], "2026-12-17");
    assert_eq!(f["pinned"], true);
    assert_eq!(f["body"], Json::Null);
    assert_eq!(f["status"], Json::Null);
    assert_eq!(rec["revision"], 1);
    assert!(rec["deleted_at"].is_null());
}

async fn seed(u: &Client<'_>, path: &str) {
    let rows = [
        ("a", Some("2026-01-03"), Some("open")),
        ("b", None, Some("done")),
        ("c", Some("2026-01-01"), None),
        ("d", Some("2026-01-02"), Some("open")),
        ("e", None, None),
        ("Ёжик", Some("2026-01-02"), Some("done")),
    ];
    for (title, day, status) in rows {
        u.post(
            path,
            json!({ "fields": { "title": title, "day": day, "status": status } }),
        )
        .await
        .ok();
    }
}

#[tokio::test]
async fn filters_sorting_and_cursors() {
    let app = TestApp::new("rec-list").await;
    let u = app.user("AZ-00000001").await;
    let (ws, _, coll) = u.notes(&[]).await;
    let path = format!("/workspaces/{ws}/collections/{coll}/records");
    seed(&u, &path).await;

    let q = |s: &str| format!("{path}?{s}");
    assert_eq!(
        titles(&u.get(&q("f.status=eq:open&sort=title")).await.ok()),
        ["a", "d"]
    );
    assert_eq!(
        titles(&u.get(&q("f.status=empty&sort=title")).await.ok()),
        ["c", "e"]
    );
    assert_eq!(
        titles(&u.get(&q("f.day=gte:2026-01-02&sort=title")).await.ok()),
        ["a", "d", "Ёжик"]
    );
    assert_eq!(
        titles(
            &u.get(&q(&format!("f.title=contains:{}", enc("ёЖ"))))
                .await
                .ok()
        ),
        ["Ёжик"]
    );
    let page = u.get(&q("f.day=notempty&count=true&limit=1")).await.ok();
    assert_eq!(page["count"], 4);

    // Sorting by a field with empty values: empty is the smallest value (first going up,
    // last going down), ties go by creation; cursors walk every record exactly once.
    let asc = all_pages(&u, &q("sort=day&limit=2")).await;
    assert_eq!(asc, ["b", "e", "c", "d", "Ёжик", "a"]);
    let desc = all_pages(&u, &q("sort=-day&limit=2")).await;
    assert_eq!(desc, ["a", "Ёжик", "d", "c", "e", "b"]);
    let by_created = all_pages(&u, &q("sort=-created_at&limit=4")).await;
    assert_eq!(by_created, ["Ёжик", "e", "d", "c", "b", "a"]);

    // Only asked fields.
    let page = u.get(&q("fields=title&limit=1&sort=title")).await.ok();
    assert_eq!(page["items"][0]["fields"], json!({ "title": "a" }));

    // Bad parameters are named.
    for (bad, param) in [
        ("f.nope=eq:1", "f.nope"),
        ("f.day=contains:1", "f.day"),
        ("sort=nope", "sort"),
        ("limit=0", "limit"),
        ("cursor=zz", "cursor"),
        ("what=1", "what"),
    ] {
        let r = u.get(&q(bad)).await;
        assert_eq!(
            (r.status.as_u16(), r.body["field"].as_str()),
            (400, Some(param)),
            "{bad}: {}",
            r.body
        );
    }
}

#[tokio::test]
async fn deleted_records() {
    let app = TestApp::new("rec-deleted").await;
    let u = app.user("AZ-00000001").await;
    let (ws, _, coll) = u.notes(&["notes.welcome"]).await;
    let path = format!("/workspaces/{ws}/collections/{coll}/records");
    u.post(&path, json!({ "fields": { "title": "keep" } }))
        .await
        .ok();
    let welcome = u
        .get(&format!("{path}?f.title=eq:{}", enc("Добро пожаловать")))
        .await
        .ok();
    let id = welcome["items"][0]["id"].as_str().unwrap().to_string();
    u.delete(&format!("/workspaces/{ws}/records/{id}"), json!({}))
        .await
        .ok();
    assert_eq!(titles(&u.get(&path).await.ok()), ["keep"]);
    assert_eq!(
        titles(&u.get(&format!("{path}?deleted=only")).await.ok()),
        ["Добро пожаловать"]
    );
    assert_eq!(
        u.get(&format!("{path}?deleted=include&count=true"))
            .await
            .ok()["count"],
        2
    );
    let rec = u.get(&format!("/workspaces/{ws}/records/{id}")).await.ok();
    assert!(rec["deleted_at"].is_string());
    let r = u
        .patch(
            &format!("/workspaces/{ws}/records/{id}"),
            json!({ "revision": rec["revision"], "fields": { "title": "x" } }),
        )
        .await;
    assert_eq!(r.status, 409);
}
