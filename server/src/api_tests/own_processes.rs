//! Own processes (docs/058): made on an own table through the API, led like a package
//! process, guarded against changes of the table that would break them.

use serde_json::{json, Value as Json};

use super::own_tables::{field, id, start, table};
use crate::testkit::{Client, TestApp};

/// A table of tasks: `f1` title, `f2` state with one option no state uses (`x`).
pub(super) async fn tasks(u: &Client<'_>, ws: &str, sec: &str) -> Json {
    let t = table(u, ws, sec, "Tasks").await;
    field(u, ws, &t, json!({ "type": "core.text", "title": "Title" })).await;
    field(
        u,
        ws,
        &t,
        json!({ "type": "core.choice", "title": "State", "options": [
            { "id": "new", "title": "New" }, { "id": "doing", "title": "Doing" },
            { "id": "done", "title": "Done" }, { "id": "x", "title": "Spare" }] }),
    )
    .await
}

pub(super) fn work() -> Json {
    let both = |s: &str| json!({ "ru": s, "en": s });
    json!({
        "title": both("Work"),
        "field": "f2",
        "initial": "new",
        "states": [{ "id": "new" }, { "id": "doing" }, { "id": "done", "final": true, "edit": false }],
        "transitions": [
            { "id": "start", "title": both("Start"), "from": ["new"], "to": "doing" },
            { "id": "finish", "title": both("Finish"), "from": ["doing"], "to": "done", "needs": ["f1"] },
        ],
    })
}

pub(super) async fn coll(u: &Client<'_>, ws: &str, t: &Json) -> Json {
    u.get(&format!("/workspaces/{ws}/collections/{}", id(t)))
        .await
        .ok()
}

/// Make the process on the table; its ID.
pub(super) async fn make(u: &Client<'_>, ws: &str, t: &Json, file: Json) -> String {
    let now = coll(u, ws, t).await;
    let r = u
        .post(
            &format!("/workspaces/{ws}/collections/{}/own-processes", id(t)),
            json!({ "revision": now["revision"], "process": file }),
        )
        .await;
    assert_eq!(r.status, 201, "{}", r.body);
    r.body["processes"][0]["process"]
        .as_str()
        .unwrap()
        .to_string()
}

pub(super) async fn step(u: &Client<'_>, ws: &str, rec: &Json, p: &str, s: &str) -> Json {
    let r = u
        .get(&format!("/workspaces/{ws}/records/{}", id(rec)))
        .await
        .ok();
    let r = u
        .post(
            &format!("/workspaces/{ws}/records/{}/transitions", id(rec)),
            json!({ "process": p, "transition": s, "revision": r["revision"] }),
        )
        .await;
    assert_eq!(r.status, 200, "{}", r.body);
    r.body
}

#[tokio::test]
async fn an_own_process_leads_an_own_table() {
    let app = TestApp::new("own-process").await;
    let (u, ws, sec) = start(&app).await;
    let t = tasks(&u, &ws, &sec).await;
    let recs = format!("/workspaces/{ws}/collections/{}/records", id(&t));
    let early = u
        .post(&recs, json!({ "fields": { "f1": "Early" } }))
        .await
        .ok();

    let mut bad = work();
    bad["states"][0]["id"] = json!("zzz");
    let now = coll(&u, &ws, &t).await;
    let r = u
        .post(
            &format!("/workspaces/{ws}/collections/{}/own-processes", id(&t)),
            json!({ "revision": now["revision"], "process": bad }),
        )
        .await;
    assert_eq!(r.status, 422, "{}", r.body);
    assert_eq!(r.code(), "invalid_definition");

    let p = make(&u, &ws, &t, work()).await;
    assert!(p.starts_with("own.p"), "{p}");
    let c = coll(&u, &ws, &t).await;
    assert_eq!(c["processes"][0]["def"]["def"]["initial"], "new");
    assert_eq!(
        c["processes"][0]["def"]["def"]["transitions"][0]["permission"],
        format!("{p}.start").replacen("own.", "process.own.", 1),
        "shown as the catalog shows a process"
    );
    assert_eq!(
        c["processes"][0]["def"]["file"]["requires"],
        json!([c["schema"]])
    );

    // A record made before starts in the initial state, a new one too.
    let early = u
        .get(&format!("/workspaces/{ws}/records/{}", id(&early)))
        .await
        .ok();
    assert_eq!(early["fields"]["f2"], "new");
    let rec = u
        .post(&recs, json!({ "fields": { "f1": "Write" } }))
        .await
        .ok();
    assert_eq!(rec["fields"]["f2"], "new");
    let r = u
        .patch(
            &format!("/workspaces/{ws}/records/{}", id(&rec)),
            json!({ "revision": rec["revision"], "fields": { "f2": "done" } }),
        )
        .await;
    assert_eq!(r.status, 422, "only steps change the state: {}", r.body);
    let rec = step(&u, &ws, &rec, &p, "start").await;
    assert_eq!(rec["fields"]["f2"], "doing");

    // The table cannot lose what the process reads.
    let fields = format!("/workspaces/{ws}/collections/{}/fields", id(&t));
    let c = coll(&u, &ws, &t).await;
    let r = u
        .patch(
            &format!("{fields}/f2"),
            json!({ "revision": c["revision"], "options": [
                { "id": "new", "title": "New" }, { "id": "doing", "title": "Doing" }, { "id": "x", "title": "Spare" }] }),
        )
        .await;
    assert_eq!(r.status, 409, "done is a state: {}", r.body);
    assert_eq!(r.code(), "field_in_use");
    let r = u
        .delete(
            &format!("{fields}/f1"),
            json!({ "revision": c["revision"] }),
        )
        .await;
    assert_eq!(r.status, 409, "finish needs f1: {}", r.body);
    let r = u
        .patch(
            &format!("{fields}/f2"),
            json!({ "revision": c["revision"], "options": [
                { "id": "new", "title": "New" }, { "id": "doing", "title": "In work" },
                { "id": "done", "title": "Done" }, { "id": "x", "title": "Spare" }] }),
        )
        .await;
    assert_eq!(r.status, 200, "a new title of a state is fine: {}", r.body);

    // A new definition: a state with a record in it stays.
    let path = format!("/workspaces/{ws}/collections/{}/processes/{p}", id(&t));
    let mut fewer = work();
    fewer["states"] = json!([{ "id": "new" }, { "id": "done", "final": true }]);
    fewer["transitions"] = json!([{ "id": "finish", "title": { "ru": "Готово", "en": "Done" }, "from": ["new"], "to": "done" }]);
    let c = coll(&u, &ws, &t).await;
    let r = u
        .put(
            &path,
            json!({ "revision": c["revision"], "process": fewer }),
        )
        .await;
    assert_eq!(r.status, 409, "{}", r.body);
    assert_eq!(r.code(), "state_in_use");
    let mut renamed = work();
    renamed["title"] = json!({ "ru": "Дела", "en": "Tasks" });
    renamed["field"] = json!("f1");
    let r = u
        .put(
            &path,
            json!({ "revision": c["revision"], "process": renamed.clone() }),
        )
        .await;
    assert_eq!(r.code(), "field_fixed", "{}", r.body);
    renamed["field"] = json!("f2");
    let r = u
        .put(
            &path,
            json!({ "revision": c["revision"], "process": renamed }),
        )
        .await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert_eq!(r.body["processes"][0]["def"]["def"]["title"]["ru"], "Дела");
    let rec = step(&u, &ws, &rec, &p, "finish").await;
    assert_eq!(rec["fields"]["f2"], "done");

    // It goes like a package process.
    let c = coll(&u, &ws, &t).await;
    let r = u.delete(&path, json!({ "revision": c["revision"] })).await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert_eq!(r.body["processes"], json!([]));
}

#[tokio::test]
async fn a_table_of_a_schema_takes_no_own_process() {
    let app = TestApp::new("own-process-schema").await;
    let u = app.user("AZ-00000001").await;
    let (ws, _, notes) = u.notes(&[]).await;
    let now = u
        .get(&format!("/workspaces/{ws}/collections/{notes}"))
        .await
        .ok();
    let r = u
        .post(
            &format!("/workspaces/{ws}/collections/{notes}/own-processes"),
            json!({ "revision": now["revision"], "process": work() }),
        )
        .await;
    assert_eq!(r.code(), "not_own_table", "{}", r.body);
}
