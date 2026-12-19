//! Processes through the API (docs/021): steps with their checks, the state field kept
//! by steps only, what a state lets edit, rights per step, attaching and detaching.

use serde_json::{json, Value as Json};

use super::rights::{id, sees_owner, EDITOR, VIEWER};
use crate::testkit::{Client, TestApp};

const APPROVAL: &str = "requests.approval";

/// A workspace with the "Requests" section: `(ws, requests collection, payments)`.
async fn requests(c: &Client<'_>) -> (String, String, String) {
    let ws = id(&c.post("/workspaces", json!({ "name": "W" })).await.ok());
    let made = c
        .post(
            &format!("/workspaces/{ws}/sections/from-template"),
            json!({ "template": "requests.requests" }),
        )
        .await
        .ok();
    let colls = &made["collections"];
    assert_eq!(colls[0]["processes"][0]["process"], APPROVAL);
    (ws, id(&colls[0]), id(&colls[1]))
}

async fn mine(c: &Client<'_>, ws: &str) -> Json {
    c.get(&format!("/workspaces/{ws}/access/mine")).await.ok()
}

fn step(r: &Json, name: &str, comment: Option<&str>) -> Json {
    let mut body = json!({ "process": APPROVAL, "transition": name, "revision": r["revision"] });
    if let Some(c) = comment {
        body["comment"] = json!(c);
    }
    body
}

#[tokio::test]
async fn a_request_goes_through_its_steps() {
    let app = TestApp::new("proc-steps").await;
    let a = app.user("AZ-00000001").await;
    let (ws, coll, _) = requests(&a).await;
    let records = format!("/workspaces/{ws}/collections/{coll}/records");

    // A new record starts in the initial state; another one is refused.
    let r = a
        .post(
            &records,
            json!({ "fields": { "title": "Laptop", "status": "approved" } }),
        )
        .await;
    assert_eq!((r.status.as_u16(), r.code()), (422, "field_managed"));
    assert_eq!(r.body["field"], "fields.status");
    let rec = a
        .post(&records, json!({ "fields": { "title": "Laptop" } }))
        .await
        .ok();
    assert_eq!(rec["fields"]["status"], "draft");
    let path = format!("/workspaces/{ws}/records/{}", id(&rec));
    let steps = format!("{path}/transitions");

    // What can be taken now, and why not.
    let now = a.get(&steps).await.ok();
    let submit = now
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["transition"] == "submit")
        .unwrap();
    assert_eq!(submit["allowed"], false);
    assert_eq!(
        submit["reasons"][0],
        json!({ "reason": "needs", "field": "amount" })
    );
    let approve = now
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["transition"] == "approve")
        .unwrap();
    assert_eq!(approve["reasons"][0]["reason"], "wrong_state");
    assert!(!now
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s["transition"] == "expire"));

    let r = a.post(&steps, step(&rec, "submit", None)).await;
    assert_eq!((r.status.as_u16(), r.code()), (422, "transition_blocked"));
    let r = a.post(&steps, step(&rec, "approve", None)).await;
    assert_eq!((r.status.as_u16(), r.code()), (409, "wrong_state"));
    let r = a.post(&steps, step(&rec, "expire", None)).await;
    assert_eq!(r.code(), "unknown_transition");
    // The state is not changed by hand.
    let r = a
        .patch(
            &path,
            json!({ "revision": rec["revision"], "fields": { "status": "review" } }),
        )
        .await;
    assert_eq!(r.code(), "field_managed");

    let amount = json!({ "amount": "1500", "currency": "KGS" });
    let rec = a
        .patch(
            &path,
            json!({ "revision": rec["revision"], "fields": { "amount": amount } }),
        )
        .await
        .ok();
    let r = a.post(&steps, step(&rec, "submit", Some("please"))).await;
    assert_eq!(r.code(), "comment_not_taken");
    let r = a
        .post(
            &steps,
            json!({ "process": APPROVAL, "transition": "submit", "revision": 1 }),
        )
        .await;
    assert_eq!(r.code(), "revision_conflict");
    let rec = a.post(&steps, step(&rec, "submit", None)).await.ok();
    assert_eq!(rec["fields"]["status"], "review");

    // In review only the purpose and the date change; nothing is deleted.
    let r = a
        .patch(
            &path,
            json!({ "revision": rec["revision"], "fields": { "title": "Phone" } }),
        )
        .await;
    assert_eq!((r.status.as_u16(), r.code()), (422, "state_forbids_edit"));
    assert_eq!(r.body["details"]["state"], "review");
    let rec = a
        .patch(
            &path,
            json!({ "revision": rec["revision"], "fields": { "purpose": "work" } }),
        )
        .await
        .ok();
    let r = a
        .delete(&path, json!({ "revision": rec["revision"] }))
        .await;
    assert_eq!(r.code(), "state_forbids_edit");

    // Rejecting needs a comment; going back and again; approving sets the date.
    let r = a.post(&steps, step(&rec, "reject", None)).await;
    assert_eq!(r.code(), "comment_required");
    let rec = a
        .post(&steps, step(&rec, "reject", Some("too much")))
        .await
        .ok();
    let rec = a.post(&steps, step(&rec, "rework", None)).await.ok();
    let rec = a.post(&steps, step(&rec, "submit", None)).await.ok();
    let rec = a.post(&steps, step(&rec, "approve", Some("ok"))).await.ok();
    assert_eq!(rec["fields"]["status"], "approved");
    let today = chrono::Utc::now()
        .with_timezone(&chrono_tz::Asia::Bishkek)
        .date_naive()
        .to_string();
    assert_eq!(rec["fields"]["approved_on"], today);
    let r = a
        .patch(
            &path,
            json!({ "revision": rec["revision"], "fields": { "purpose": "x" } }),
        )
        .await;
    assert_eq!(r.code(), "state_forbids_edit");

    // The history tells each step with its comment.
    let hist = a.get(&format!("{path}/history")).await.ok();
    let steps_done: Vec<&Json> = hist
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["op"] == "transition")
        .collect();
    assert_eq!(steps_done.len(), 5);
    let reject = steps_done[1];
    assert_eq!(
        reject["meta"],
        json!({ "process": APPROVAL, "transition": "reject", "comment": "too much" })
    );
    assert_eq!(reject["before"]["fields"]["status"], "review");
    assert_eq!(reject["after"]["fields"]["status"], "rejected");
    assert_eq!(steps_done[4]["after"]["fields"]["approved_on"], today);
}

#[tokio::test]
async fn each_step_needs_its_permission() {
    let app = TestApp::new("proc-rights").await;
    let a = app.user("AZ-00000001").await;
    let (ws, coll, _) = requests(&a).await;
    let (approver, ap_id) = app
        .join(&a, &ws, "AZ-00000002", &["requests.approver"], &[])
        .await;
    let (editor, ed_id) = app.join(&a, &ws, "AZ-00000003", &[EDITOR], &[]).await;
    let (viewer, vi_id) = app.join(&a, &ws, "AZ-00000004", &[VIEWER], &[]).await;
    for who in [&ap_id, &ed_id, &vi_id] {
        sees_owner(&a, &ws, who).await;
    }
    let rec = a
        .post(
            &format!("/workspaces/{ws}/collections/{coll}/records"),
            json!({ "fields": { "title": "Desk", "amount": { "amount": "90", "currency": "KGS" } } }),
        )
        .await
        .ok();
    let steps = format!("/workspaces/{ws}/records/{}/transitions", id(&rec));

    // The approver may not submit, the viewer takes no step, the editor takes all.
    let r = approver.post(&steps, step(&rec, "submit", None)).await;
    assert_eq!((r.status.as_u16(), r.code()), (403, "no_permission"));
    assert_eq!(
        r.body["details"]["permission"],
        "process.requests.approval.submit"
    );
    let r = viewer.post(&steps, step(&rec, "submit", None)).await;
    assert_eq!(r.status, 403);
    let rec = editor.post(&steps, step(&rec, "submit", None)).await.ok();

    // What each one may take, for the interface.
    let ap = mine(&approver, &ws).await;
    assert_eq!(
        ap["collections"][&coll]["steps"],
        json!([
            "process.requests.approval.approve",
            "process.requests.approval.reject"
        ])
    );
    assert!(mine(&viewer, &ws).await["collections"][&coll]["steps"].is_null());
    assert_eq!(
        mine(&editor, &ws).await["collections"][&coll]["steps"]
            .as_array()
            .unwrap()
            .len(),
        6
    );

    // A deny of the whole process beats the editor's role.
    a.post(
        &format!("/workspaces/{ws}/grants"),
        json!({ "subject": format!("member:{ed_id}"), "permission": "process.requests.approval.*", "scope": format!("collection:{coll}"), "effect": "deny" }),
    )
    .await
    .ok();
    let r = editor.post(&steps, step(&rec, "approve", None)).await;
    assert_eq!(r.code(), "no_permission");
    let why = a
        .get(&format!(
            "/workspaces/{ws}/access/explain?member={ed_id}&permission=process.requests.approval.approve&scope=collection:{coll}"
        ))
        .await
        .ok();
    assert_eq!(why["allowed"], false, "{why}");
    assert_eq!(why["winner"]["scope"], format!("collection:{coll}"));

    // The approver approves; the record itself stays theirs to read only.
    let rec = approver
        .post(&steps, step(&rec, "approve", None))
        .await
        .ok();
    assert_eq!(rec["fields"]["status"], "approved");
    let r = approver
        .patch(
            &format!("/workspaces/{ws}/records/{}", id(&rec)),
            json!({ "revision": rec["revision"], "fields": { "title": "x" } }),
        )
        .await;
    assert_eq!(r.status, 403);
}

#[tokio::test]
async fn a_held_record_takes_no_step_from_others() {
    let app = TestApp::new("proc-lock").await;
    let a = app.user("AZ-00000001").await;
    let (ws, coll, _) = requests(&a).await;
    let (e, e_id) = app.join(&a, &ws, "AZ-00000002", &[EDITOR], &[]).await;
    sees_owner(&a, &ws, &e_id).await;
    let rec = a
        .post(
            &format!("/workspaces/{ws}/collections/{coll}/records"),
            json!({ "fields": { "title": "Chair", "amount": { "amount": "5", "currency": "KGS" } } }),
        )
        .await
        .ok();
    e.post(
        &format!("/workspaces/{ws}/locks"),
        json!({ "entity": "record", "id": id(&rec) }),
    )
    .await
    .ok();
    let steps = format!("/workspaces/{ws}/records/{}/transitions", id(&rec));
    let r = a.post(&steps, step(&rec, "submit", None)).await;
    assert_eq!((r.status.as_u16(), r.code()), (423, "locked"));
    let now = a.get(&steps).await.ok();
    assert!(now[0]["reasons"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["reason"] == "locked"));
    e.post(&steps, step(&rec, "submit", None)).await.ok();
}

#[tokio::test]
async fn attaching_starts_records_and_detaching_frees_the_field() {
    let app = TestApp::new("proc-attach").await;
    let a = app.user("AZ-00000001").await;
    let ws = id(&a.post("/workspaces", json!({ "name": "W" })).await.ok());
    let sec = id(&a
        .post(
            &format!("/workspaces/{ws}/sections"),
            json!({ "name": "S" }),
        )
        .await
        .ok());
    let make = |schema: &str| {
        let body = json!({ "section_id": sec, "schema": schema });
        let path = format!("/workspaces/{ws}/collections");
        let a = &a;
        async move { a.post(&path, body).await.ok() }
    };
    let coll = make("requests.request").await;
    let payments = make("requests.payment").await;
    let records = format!("/workspaces/{ws}/collections/{}/records", id(&coll));
    let early = a
        .post(&records, json!({ "fields": { "title": "Early" } }))
        .await
        .ok();
    assert!(early["fields"]["status"].is_null());
    let free = a
        .post(
            &records,
            json!({ "fields": { "title": "Own", "status": "paid" } }),
        )
        .await
        .ok();

    let attach = |c: &Json| format!("/workspaces/{ws}/collections/{}/processes", id(c));
    let r = a
        .post(
            &attach(&payments),
            json!({ "process": APPROVAL, "revision": payments["revision"] }),
        )
        .await;
    assert_eq!(r.code(), "process_does_not_fit");
    let coll = a
        .post(
            &attach(&coll),
            json!({ "process": APPROVAL, "revision": coll["revision"] }),
        )
        .await
        .ok();
    assert_eq!(coll["processes"][0]["process"], APPROVAL);
    let r = a
        .post(
            &attach(&coll),
            json!({ "process": APPROVAL, "revision": coll["revision"] }),
        )
        .await;
    assert_eq!(r.code(), "already_attached");

    // The empty state became the initial one, journaled; a set one stayed.
    let rec = |r: &Json| format!("/workspaces/{ws}/records/{}", id(r));
    let early = a.get(&rec(&early)).await.ok();
    assert_eq!(early["fields"]["status"], "draft");
    let hist = a.get(&format!("{}/history", rec(&early))).await.ok();
    assert_eq!(
        hist[1]["meta"],
        json!({ "process": APPROVAL, "started": true })
    );
    assert_eq!(a.get(&rec(&free)).await.ok()["fields"]["status"], "paid");

    // Detached, the field is an ordinary one again.
    let r = a
        .delete(
            &format!("{}/{APPROVAL}", attach(&coll)),
            json!({ "revision": coll["revision"] }),
        )
        .await
        .ok();
    assert_eq!(r["processes"], json!([]));
    let r = a
        .patch(
            &rec(&early),
            json!({ "revision": early["revision"], "fields": { "status": "paid" } }),
        )
        .await
        .ok();
    assert_eq!(r["fields"]["status"], "paid");
}
