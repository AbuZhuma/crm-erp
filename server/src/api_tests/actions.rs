//! Actions through the API (docs/023): a button over a record with a dialog, its steps in
//! one command with the presser's rights, the rule that answers it, the permission and
//! the conditions, attaching and detaching.

use serde_json::json;

use super::rights::{id, EDITOR};
use super::rules::{approved, setup, until, APPROVAL};
use crate::testkit::TestApp;

const ACTION: &str = "requests.make_payment";
const ACTION_ATOM: &str = "action.requests.make_payment";

#[tokio::test]
async fn make_payment_from_an_approved_request() {
    let app = TestApp::new("act-pay").await;
    let a = app.user("AZ-00000001").await;
    let s = setup(&a).await;
    let ws = &s.ws;
    let coll = a
        .get(&format!("/workspaces/{ws}/collections/{}", s.requests))
        .await
        .ok();
    assert_eq!(
        coll["actions"][0]["action"], ACTION,
        "the template attached it"
    );
    assert_eq!(
        coll["actions"][0]["targets"]["payments"],
        s.payments.as_str()
    );

    // A draft does not meet it.
    let draft = a
        .post(
            &format!("/workspaces/{ws}/collections/{}/records", s.requests),
            json!({ "fields": { "title": "Desk" } }),
        )
        .await
        .ok();
    let run = |rec: &str| format!("/workspaces/{ws}/records/{rec}/actions/{ACTION}");
    let r = a
        .post(
            &run(&id(&draft)),
            json!({ "input": { "paid_on": "2026-12-19" } }),
        )
        .await;
    assert_eq!(r.code(), "action_blocked", "{}", r.body);
    let reasons = &r.body["details"]["reasons"];
    assert!(
        reasons
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["reason"] == "needs" && x["field"] == "amount"),
        "{reasons}"
    );
    let list = a
        .get(&format!(
            "/workspaces/{ws}/collections/{}/actions?record={}",
            s.requests,
            id(&draft)
        ))
        .await
        .ok();
    assert_eq!(list[0]["allowed"], false);

    // Approved: the dialog's date is required, then a payment is made and the rule
    // answers it.
    let req = approved(&a, &s, "Chairs").await;
    let r = a.post(&run(&id(&req)), json!({})).await;
    assert_eq!(
        (r.code(), r.body["field"].as_str()),
        ("required", Some("input.paid_on"))
    );
    let r = a
        .post(
            &run(&id(&req)),
            json!({ "input": { "paid_on": "2026-12-20", "x": 1 } }),
        )
        .await;
    assert_eq!(r.code(), "unknown_field");
    let done = a
        .post(
            &run(&id(&req)),
            json!({ "input": { "paid_on": "2026-12-20" }, "revision": req["revision"] }),
        )
        .await
        .ok();
    assert_eq!(done["changes"], 1);
    let payments = a
        .get(&format!(
            "/workspaces/{ws}/collections/{}/records",
            s.payments
        ))
        .await
        .ok();
    let p = &payments["items"][0];
    assert_eq!(p["fields"]["request"], id(&req).as_str());
    assert_eq!(p["fields"]["amount"], req["fields"]["amount"]);
    assert_eq!(p["fields"]["paid_on"], "2026-12-20");
    let history = a
        .get(&format!("/workspaces/{ws}/records/{}/history", id(p)))
        .await
        .ok();
    assert_eq!(history[0]["meta"]["action"], ACTION, "{history}");
    until(&a, ws, &id(&req), |r| r["fields"]["status"] == "paid").await;

    // Paid now: it no longer meets the action.
    let r = a
        .post(
            &run(&id(&req)),
            json!({ "input": { "paid_on": "2026-12-20" } }),
        )
        .await;
    assert_eq!(r.code(), "action_blocked");
    // A record action is not a table action.
    let r = a
        .post(
            &format!(
                "/workspaces/{ws}/collections/{}/actions/{ACTION}",
                s.requests
            ),
            json!({}),
        )
        .await;
    assert_eq!(r.code(), "wrong_target");
}

/// An editor's own request, taken to "approved" by them.
async fn approved_by(c: &crate::testkit::Client<'_>, ws: &str, coll: &str) -> serde_json::Value {
    let mut r = c
        .post(&format!("/workspaces/{ws}/collections/{coll}/records"), json!({ "fields": { "title": "Lamp", "amount": { "amount": "5", "currency": "KGS" } } }))
        .await
        .ok();
    for step in ["submit", "approve"] {
        r = c
            .post(
                &format!("/workspaces/{ws}/records/{}/transitions", id(&r)),
                json!({ "process": APPROVAL, "transition": step, "revision": r["revision"] }),
            )
            .await
            .ok();
    }
    r
}

#[tokio::test]
async fn the_permission_and_the_steps_rights_both_count() {
    let app = TestApp::new("act-rights").await;
    let a = app.user("AZ-00000001").await;
    let s = setup(&a).await;
    let ws = &s.ws;
    let (e1, e1_id) = app.join(&a, ws, "AZ-00000002", &[EDITOR], &[]).await;
    let (e2, e2_id) = app.join(&a, ws, "AZ-00000003", &[EDITOR], &[]).await;
    let grants = format!("/workspaces/{ws}/grants");
    let body = json!({ "input": { "paid_on": "2026-12-19" } });
    let run =
        |r: &serde_json::Value| format!("/workspaces/{ws}/records/{}/actions/{ACTION}", id(r));

    // Without the action's permission: refused before anything runs.
    a.post(&grants, json!({ "subject": format!("member:{e1_id}"), "permission": ACTION_ATOM, "scope": format!("collection:{}", s.requests), "effect": "deny" }))
        .await
        .ok();
    let r1 = approved_by(&e1, ws, &s.requests).await;
    let refused = e1.post(&run(&r1), body.clone()).await;
    assert_eq!(
        (refused.status.as_u16(), refused.code()),
        (403, "no_permission"),
        "{}",
        refused.body
    );
    let list = e1
        .get(&format!(
            "/workspaces/{ws}/collections/{}/actions?record={}",
            s.requests,
            id(&r1)
        ))
        .await
        .ok();
    assert_eq!(list[0]["reasons"][0]["reason"], "no_permission");

    // With it, but a step the member may not take: the action does nothing at all.
    a.post(&grants, json!({ "subject": format!("member:{e2_id}"), "permission": "records.create", "scope": format!("collection:{}", s.payments), "effect": "deny" }))
        .await
        .ok();
    let r2 = approved_by(&e2, ws, &s.requests).await;
    let refused = e2.post(&run(&r2), body.clone()).await;
    assert_eq!(refused.status, 403, "{}", refused.body);
    let payments = a
        .get(&format!(
            "/workspaces/{ws}/collections/{}/records",
            s.payments
        ))
        .await
        .ok();
    assert_eq!(payments["items"], json!([]));
}

#[tokio::test]
async fn attach_and_detach() {
    let app = TestApp::new("act-attach").await;
    let a = app.user("AZ-00000001").await;
    let s = setup(&a).await;
    let ws = &s.ws;
    let cpath = format!("/workspaces/{ws}/collections/{}", s.requests);
    let c = a.get(&cpath).await.ok();
    let c = a
        .delete(
            &format!("{cpath}/actions/{ACTION}"),
            json!({ "revision": c["revision"] }),
        )
        .await
        .ok();
    assert_eq!(c["actions"], json!([]));
    let r = a
        .post(
            &format!("{cpath}/actions"),
            json!({ "action": ACTION, "revision": c["revision"] }),
        )
        .await;
    assert_eq!(r.code(), "targets_mismatch");
    let r = a
        .post(&format!("{cpath}/actions"), json!({ "action": ACTION, "targets": { "payments": s.requests }, "revision": c["revision"] }))
        .await;
    assert_eq!(r.code(), "target_does_not_fit");
    let r = a
        .post(
            &format!("/workspaces/{ws}/collections/{}/actions", s.payments),
            json!({ "action": ACTION, "targets": { "payments": s.payments }, "revision": 1 }),
        )
        .await;
    assert_eq!(r.code(), "action_does_not_fit");
    let c = a
        .post(&format!("{cpath}/actions"), json!({ "action": ACTION, "targets": { "payments": s.payments }, "revision": c["revision"] }))
        .await
        .ok();
    assert_eq!(c["actions"][0]["action"], ACTION);
    let r = a
        .post(&format!("{cpath}/actions"), json!({ "action": ACTION, "targets": { "payments": s.payments }, "revision": c["revision"] }))
        .await;
    assert_eq!(r.code(), "already_attached");
}
