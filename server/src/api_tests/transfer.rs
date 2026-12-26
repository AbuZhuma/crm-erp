//! A workspace into a file and back (docs/046): the copy has the same structure and
//! values under new IDs, people's values go to whoever loads it, files come along,
//! timed steps are put back, rules do not answer what was loaded, and a bad file is
//! refused without a trace.

use serde_json::{json, Value as Json};

use super::rights::{id, EDITOR};
use super::rules::{approved, setup, until, Setup};
use crate::testkit::{Client, Resp, TestApp};

pub(super) const PDF: &[u8] = b"%PDF-1.4\n% a scan\n";
pub(super) const IMPORT: &str = "/api/v1/workspaces/import";

pub(super) async fn export(c: &Client<'_>, ws: &str) -> Vec<u8> {
    let r = c.get(&format!("/workspaces/{ws}/export")).await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert_eq!(r.headers["content-type"], "application/zip");
    r.raw
}

pub(super) async fn import(c: &Client<'_>, bytes: &[u8], name: &str) -> Resp {
    c.multipart(IMPORT, "w.crm", bytes, &[("name", name)]).await
}

pub(super) fn items(v: &Json) -> Vec<Json> {
    v.get("items").unwrap_or(v).as_array().unwrap().clone()
}

pub(super) async fn records(c: &Client<'_>, ws: &str, coll: &str) -> Vec<Json> {
    items(
        &c.get(&format!("/workspaces/{ws}/collections/{coll}/records"))
            .await
            .ok(),
    )
}

/// The collection of the copy with the schema of `schema`.
pub(super) async fn coll_of(c: &Client<'_>, ws: &str, schema: &str) -> String {
    let list = c.get(&format!("/workspaces/{ws}/collections")).await.ok();
    id(items(&list).iter().find(|x| x["schema"] == schema).unwrap())
}

/// Every ID a workspace has, and all it keeps as text.
pub(super) async fn filled(app: &TestApp, a: &Client<'_>) -> (Setup, String) {
    let s = setup(a).await;
    let (b, b_member) = app.join(a, &s.ws, "AZ-00000002", &[EDITOR], &[]).await;
    let cpath = format!("/workspaces/{}/collections/{}", s.ws, s.requests);
    let c = a.get(&cpath).await.ok();
    let c = a
        .post(&format!("{cpath}/fields"), json!({ "revision": c["revision"], "field": { "id": "who", "type": "core.member", "title": "Кто" } }))
        .await
        .ok();
    a.post(&format!("{cpath}/fields"), json!({ "revision": c["revision"], "field": { "id": "scan", "type": "core.file", "title": "Скан" } }))
        .await
        .ok();
    let up = b
        .upload(&format!("/workspaces/{}/files", s.ws), "scan.pdf", PDF)
        .await;
    assert_eq!(up.status, 201, "{}", up.body);
    b.post(
        &format!("{cpath}/records"),
        json!({ "fields": { "title": "Черновик" }, "extra": { "who": b_member, "scan": [up.body["id"]] } }),
    )
    .await
    .ok();
    let paid = approved(a, &s, "Оплачено").await;
    a.post(
        &format!("/workspaces/{}/collections/{}/records", s.ws, s.payments),
        json!({ "fields": { "request": id(&paid), "amount": { "amount": "100", "currency": "KGS" }, "paid_on": "2026-12-19" } }),
    )
    .await
    .ok();
    until(a, &s.ws, &id(&paid), |r| r["fields"]["status"] == "paid").await;
    let gone = a
        .post(
            &format!("{cpath}/records"),
            json!({ "fields": { "title": "В корзине" } }),
        )
        .await
        .ok();
    a.delete(
        &format!("/workspaces/{}/records/{}", s.ws, id(&gone)),
        json!({}),
    )
    .await
    .ok();
    (s, b_member)
}

#[tokio::test]
async fn copying_needs_the_right_and_makes_a_workspace_at_once() {
    let app = TestApp::new("transfer-copy").await;
    let a = app.user("AZ-00000001").await;
    let s = setup(&a).await;
    let (b, _) = app.join(&a, &s.ws, "AZ-00000002", &[EDITOR], &[]).await;
    let refused = b.get(&format!("/workspaces/{}/export", s.ws)).await;
    assert_eq!(
        (refused.status.as_u16(), refused.code()),
        (403, "no_permission")
    );
    let refused = b
        .post(&format!("/workspaces/{}/copy", s.ws), json!({}))
        .await;
    assert_eq!(
        (refused.status.as_u16(), refused.code()),
        (403, "no_permission")
    );

    let made = a
        .post(
            &format!("/workspaces/{}/copy", s.ws),
            json!({ "name": "Вторая", "files": false }),
        )
        .await;
    assert_eq!(made.status, 201, "{}", made.body);
    assert_eq!(made.body["workspace"]["name"], "Вторая");
    let ws = id(&made.body["workspace"]);
    let rules = a.get(&format!("/workspaces/{ws}/rules")).await.ok();
    assert_eq!(items(&rules)[0]["rule"], "requests.paid");
    let all = a.get("/workspaces").await.ok();
    assert_eq!(items(&all).len(), 2);
}

#[tokio::test]
async fn rules_of_a_copy_answer_new_changes_only() {
    let app = TestApp::new("transfer-rules").await;
    let a = app.user("AZ-00000001").await;
    let s = setup(&a).await;
    let rule = format!("/workspaces/{}/rules/{}", s.ws, id(&s.rule));
    let off = a
        .patch(
            &rule,
            json!({ "revision": s.rule["revision"], "enabled": false }),
        )
        .await
        .ok();
    let waiting = approved(&a, &s, "Ждёт").await;
    a.post(
        &format!("/workspaces/{}/collections/{}/records", s.ws, s.payments),
        json!({ "fields": { "request": id(&waiting), "amount": { "amount": "100", "currency": "KGS" }, "paid_on": "2026-12-19" } }),
    )
    .await
    .ok();
    a.patch(
        &rule,
        json!({ "revision": off["revision"], "enabled": true }),
    )
    .await
    .ok();

    let done = import(&a, &export(&a, &s.ws).await, "Копия").await;
    assert_eq!(done.status, 201, "{}", done.body);
    let ws = id(&done.body["workspace"]);
    let requests = coll_of(&a, &ws, "requests.request").await;
    let payments = coll_of(&a, &ws, "requests.payment").await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let list = records(&a, &ws, &requests).await;
    assert_eq!(
        list[0]["fields"]["status"], "approved",
        "a loaded payment sets nothing off"
    );

    // A new payment in the copy is answered.
    let copy = Setup {
        ws: ws.clone(),
        section: String::new(),
        requests: requests.clone(),
        payments: payments.clone(),
        rule: Json::Null,
    };
    let fresh = approved(&a, &copy, "Новая").await;
    a.post(
        &format!("/workspaces/{ws}/collections/{payments}/records"),
        json!({ "fields": { "request": id(&fresh), "amount": { "amount": "100", "currency": "KGS" }, "paid_on": "2026-12-20" } }),
    )
    .await
    .ok();
    until(&a, &ws, &id(&fresh), |r| r["fields"]["status"] == "paid").await;
}
