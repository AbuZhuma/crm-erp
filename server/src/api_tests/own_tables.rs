//! Own tables (docs/056): an empty table and its structure made field by field.

use serde_json::{json, Value as Json};

use crate::testkit::{Client, TestApp};

pub(super) fn id(v: &Json) -> String {
    v["id"].as_str().unwrap().to_string()
}

/// An own table named `name` in a new section of `ws`.
pub(super) async fn table(u: &Client<'_>, ws: &str, sec: &str, name: &str) -> Json {
    let r = u
        .post(
            &format!("/workspaces/{ws}/collections"),
            json!({ "section_id": sec, "name": name }),
        )
        .await;
    assert_eq!(r.status, 201, "{}", r.body);
    r.body
}

/// Add a field; the table as it is after.
pub(super) async fn field(u: &Client<'_>, ws: &str, t: &Json, f: Json) -> Json {
    let path = format!("/workspaces/{ws}/collections/{}/fields", id(t));
    let now = u
        .get(&format!("/workspaces/{ws}/collections/{}", id(t)))
        .await
        .ok();
    let r = u
        .post(&path, json!({ "revision": now["revision"], "field": f }))
        .await;
    assert_eq!(r.status, 201, "{}", r.body);
    r.body
}

pub(super) async fn start(app: &TestApp) -> (Client<'_>, String, String) {
    let u = app.user("AZ-00000001").await;
    let ws = u.post("/workspaces", json!({ "name": "W" })).await.ok()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let sec = u
        .post(
            &format!("/workspaces/{ws}/sections"),
            json!({ "name": "S" }),
        )
        .await
        .ok();
    (u, ws, id(&sec))
}

#[tokio::test]
async fn an_empty_table_gets_its_fields_one_by_one() {
    let app = TestApp::new("own-fields").await;
    let (u, ws, sec) = start(&app).await;
    let people = table(&u, &ws, &sec, "People").await;
    assert!(people["schema"].as_str().unwrap().starts_with("own.t"));
    assert_eq!(people["own"]["fields"], json!([]));
    let r = u
        .post(
            &format!("/workspaces/{ws}/collections"),
            json!({ "section_id": sec }),
        )
        .await;
    assert_eq!(r.status, 422, "an own table needs a name: {}", r.body);

    let t = field(
        &u,
        &ws,
        &people,
        json!({ "type": "core.text", "title": "Name", "required": true }),
    )
    .await;
    assert_eq!(t["own"]["fields"][0]["id"], "f1");
    let t = field(
        &u,
        &ws,
        &people,
        json!({ "type": "core.choice", "title": "Group", "options": [{ "id": "a", "title": "A" }, { "id": "b", "title": "B" }] }),
    )
    .await;
    assert_eq!(t["own"]["fields"][1]["id"], "f2");
    field(
        &u,
        &ws,
        &people,
        json!({ "type": "core.date", "title": "Sent" }),
    )
    .await;

    // Records go into real columns; lists filter and sort on them.
    let recs = format!("/workspaces/{ws}/collections/{}/records", id(&people));
    for (name, group, sent) in [
        ("Bo", "b", Json::Null),
        ("Al", "a", json!("2026-12-01")),
        ("Cy", "a", Json::Null),
    ] {
        let r = u
            .post(
                &recs,
                json!({ "fields": { "f1": name, "f2": group, "f3": sent } }),
            )
            .await;
        assert_eq!(r.status, 201, "{}", r.body);
    }
    let names = |v: &Json| -> Vec<String> {
        v["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["fields"]["f1"].as_str().unwrap().to_string())
            .collect()
    };
    let list = u.get(&format!("{recs}?f.f2=eq:a&sort=f1")).await.ok();
    assert_eq!(names(&list), ["Al", "Cy"]);
    let list = u.get(&format!("{recs}?f.f3=empty&sort=-f1")).await.ok();
    assert_eq!(names(&list), ["Cy", "Bo"]);
    let r = u.post(&recs, json!({ "fields": { "f2": "a" } })).await;
    assert_eq!(r.status, 422, "Name is required: {}", r.body);

    // Rename, move, options.
    let base = format!("/workspaces/{ws}/collections/{}/fields", id(&people));
    let rev = |t: &Json| t["revision"].clone();
    let now = u
        .get(&format!("/workspaces/{ws}/collections/{}", id(&people)))
        .await
        .ok();
    let t = u
        .patch(
            &format!("{base}/f1"),
            json!({ "revision": rev(&now), "title": "Full name" }),
        )
        .await
        .ok();
    assert_eq!(t["own"]["fields"][0]["title"], "Full name");
    let t = u
        .post(
            &format!("{base}/f3/move"),
            json!({ "revision": rev(&t), "position": 0 }),
        )
        .await
        .ok();
    let order: Vec<&str> = t["own"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["id"].as_str().unwrap())
        .collect();
    assert_eq!(order, ["f3", "f1", "f2"]);
    let r = u
        .patch(
            &format!("{base}/f2"),
            json!({ "revision": rev(&t), "options": [{ "id": "a", "title": "A" }, { "title": "C" }] }),
        )
        .await;
    assert_eq!(r.status, 409, "option b is held by Bo: {}", r.body);
    assert_eq!(r.code(), "option_in_use");
    let t = u
        .patch(
            &format!("{base}/f2"),
            json!({ "revision": rev(&t), "options": [{ "id": "a", "title": "A" }, { "id": "b", "title": "Bee" }, { "title": "C" }] }),
        )
        .await
        .ok();
    assert_eq!(t["own"]["fields"][2]["options"][2]["id"], "o1");

    // Removed: gone from records, data kept; restored: back with it.
    let t = u
        .delete(&format!("{base}/f2"), json!({ "revision": rev(&t) }))
        .await
        .ok();
    assert_eq!(t["own"]["removed"][0]["id"], "f2");
    let list = u.get(&format!("{recs}?sort=f1")).await.ok();
    assert!(list["items"][0]["fields"].get("f2").is_none());
    let t = u
        .post(
            &format!("{base}/f2/restore"),
            json!({ "revision": rev(&t) }),
        )
        .await
        .ok();
    assert_eq!(t["own"]["removed"], json!([]));
    let list = u.get(&format!("{recs}?sort=f1")).await.ok();
    assert_eq!(list["items"][0]["fields"]["f2"], "a");
    let next = field(
        &u,
        &ws,
        &people,
        json!({ "type": "core.text", "title": "Note" }),
    )
    .await;
    assert_eq!(
        next["own"]["fields"][3]["id"], "f4",
        "IDs are not used twice"
    );
}

#[tokio::test]
async fn own_tables_refer_to_each_other() {
    let app = TestApp::new("own-refs").await;
    let (u, ws, sec) = start(&app).await;
    let people = table(&u, &ws, &sec, "People").await;
    field(
        &u,
        &ws,
        &people,
        json!({ "type": "core.text", "title": "Name" }),
    )
    .await;
    let posts = table(&u, &ws, &sec, "Posts").await;
    field(
        &u,
        &ws,
        &posts,
        json!({ "type": "core.ref", "title": "Person", "target": people["schema"] }),
    )
    .await;
    let r = u
        .post(
            &format!("/workspaces/{ws}/collections/{}/fields", id(&posts)),
            json!({ "revision": 99, "field": { "type": "core.ref", "title": "X", "target": "own.tnope" } }),
        )
        .await;
    assert!(r.status == 409 || r.status == 422, "{}", r.body);
    let al = u
        .post(
            &format!("/workspaces/{ws}/collections/{}/records", id(&people)),
            json!({ "fields": { "f1": "Al" } }),
        )
        .await
        .ok();
    let post = u
        .post(
            &format!("/workspaces/{ws}/collections/{}/records", id(&posts)),
            json!({ "fields": { "f1": al["id"] } }),
        )
        .await;
    assert_eq!(post.status, 201, "{}", post.body);
    let wrong = u
        .post(
            &format!("/workspaces/{ws}/collections/{}/records", id(&posts)),
            json!({ "fields": { "f1": post.body["id"] } }),
        )
        .await;
    assert_eq!(wrong.status, 422, "a post is not a person: {}", wrong.body);
}

#[tokio::test]
async fn pages_forms_and_counts_work_on_an_own_table() {
    let app = TestApp::new("own-pages").await;
    let (u, ws, sec) = start(&app).await;
    let posts = table(&u, &ws, &sec, "Posts").await;
    field(
        &u,
        &ws,
        &posts,
        json!({ "type": "core.text", "title": "Text" }),
    )
    .await;
    field(
        &u,
        &ws,
        &posts,
        json!({ "type": "core.choice", "title": "Net", "options": [{ "id": "x", "title": "X" }, { "id": "y", "title": "Y" }] }),
    )
    .await;
    field(
        &u,
        &ws,
        &posts,
        json!({ "type": "core.date", "title": "Sent" }),
    )
    .await;
    let coll = id(&posts);
    let recs = format!("/workspaces/{ws}/collections/{coll}/records");
    for (net, sent) in [
        ("x", "2026-12-01"),
        ("x", "2026-12-02"),
        ("y", "2026-12-09"),
    ] {
        u.post(
            &recs,
            json!({ "fields": { "f1": "p", "f2": net, "f3": sent } }),
        )
        .await
        .ok();
    }
    u.post(&recs, json!({ "fields": { "f1": "draft", "f2": "y" } }))
        .await
        .ok();

    // A page: the core table view, with the block's own filter and sort.
    let block = json!({ "view": "core.any_table", "collection": coll, "columns": ["f1", "f3"],
                        "sort": { "field": "f3", "dir": "desc" }, "filters": [{ "field": "f3", "op": "empty" }] });
    let page = u
        .post(
            &format!("/workspaces/{ws}/sections/{sec}/pages"),
            json!({ "name": "Invite", "blocks": [block] }),
        )
        .await;
    assert_eq!(page.status, 201, "{}", page.body);
    let cards = json!({ "view": "core.any_cards", "collection": coll });
    let r = u
        .post(
            &format!("/workspaces/{ws}/sections/{sec}/pages"),
            json!({ "name": "Cards", "blocks": [cards] }),
        )
        .await;
    assert_eq!(r.status, 201, "{}", r.body);

    // A field a page shows is not removed unseen.
    let now = u
        .get(&format!("/workspaces/{ws}/collections/{coll}"))
        .await
        .ok();
    let r = u
        .delete(
            &format!("/workspaces/{ws}/collections/{coll}/fields/f3"),
            json!({ "revision": now["revision"] }),
        )
        .await;
    assert_eq!(r.code(), "field_in_use", "{}", r.body);

    // An own form of the table.
    let form = u
        .post(
            &format!("/workspaces/{ws}/collections/{coll}/forms"),
            json!({ "name": "Quick", "groups": [{ "title": "Main", "fields": ["f1", "f2"] }] }),
        )
        .await;
    assert_eq!(form.status, 201, "{}", form.body);

    // Counted by weeks, split by the choice.
    let q = u
        .post(
            &format!("/workspaces/{ws}/collections/{coll}/query"),
            json!({ "op": "count", "date": "f3", "split": "f2", "from": "2026-11-30", "to": "2026-12-13" }),
        )
        .await;
    assert_eq!(q.status, 200, "{}", q.body);
    let total: f64 = q.body["series"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["points"].as_array().unwrap().iter())
        .map(|p| p["v"].as_str().unwrap_or("0").parse::<f64>().unwrap_or(0.0))
        .sum();
    assert_eq!(total, 3.0, "{}", q.body);
}
