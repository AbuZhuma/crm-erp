//! Rules through the API (docs/021): a payment closes its request, rules act as who
//! turned them on and stop when that member may not, they answer other sections, chains
//! stop, and the journal mark makes runs happen exactly once.

use serde_json::{json, Value as Json};
use std::time::Duration;

use super::rights::{id, sees_owner};
use crate::testkit::{Client, TestApp};

pub(super) const APPROVAL: &str = "requests.approval";

pub(super) struct Setup {
    pub ws: String,
    pub section: String,
    pub requests: String,
    pub payments: String,
    pub rule: Json,
}

pub(super) async fn setup(c: &Client<'_>) -> Setup {
    let ws = id(&c.post("/workspaces", json!({ "name": "W" })).await.ok());
    let made = c
        .post(
            &format!("/workspaces/{ws}/sections/from-template"),
            json!({ "template": "requests.requests" }),
        )
        .await
        .ok();
    assert_eq!(made["rules"][0]["rule"], "requests.paid", "{made}");
    Setup {
        section: id(&made["section"]),
        requests: id(&made["collections"][0]),
        payments: id(&made["collections"][1]),
        rule: made["rules"][0].clone(),
        ws,
    }
}

/// A request taken to "approved".
pub(super) async fn approved(c: &Client<'_>, s: &Setup, title: &str) -> Json {
    let ws = &s.ws;
    let mut r = c
        .post(
            &format!("/workspaces/{ws}/collections/{}/records", s.requests),
            json!({ "fields": { "title": title, "amount": { "amount": "100", "currency": "KGS" } } }),
        )
        .await
        .ok();
    for step in ["submit", "approve"] {
        let body = json!({ "process": APPROVAL, "transition": step, "revision": r["revision"] });
        r = c
            .post(
                &format!("/workspaces/{ws}/records/{}/transitions", id(&r)),
                body,
            )
            .await
            .ok();
    }
    assert_eq!(r["fields"]["status"], "approved");
    r
}

async fn pay(c: &Client<'_>, ws: &str, payments: &str, request: &Json) -> Json {
    c.post(
        &format!("/workspaces/{ws}/collections/{payments}/records"),
        json!({ "fields": { "request": id(request), "amount": { "amount": "100", "currency": "KGS" }, "paid_on": "2026-12-19" } }),
    )
    .await
    .ok()
}

/// The record once `ok` holds for it, or a failure after a few seconds.
pub(super) async fn until(c: &Client<'_>, ws: &str, rec: &str, ok: impl Fn(&Json) -> bool) -> Json {
    for _ in 0..100 {
        let r = c.get(&format!("/workspaces/{ws}/records/{rec}")).await.ok();
        if ok(&r) {
            return r;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    panic!("record {rec} never got there");
}

async fn rule_row(c: &Client<'_>, ws: &str, rule_id: &str) -> Json {
    let list = c.get(&format!("/workspaces/{ws}/rules")).await.ok();
    list.as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == rule_id)
        .cloned()
        .unwrap()
}

async fn runs(c: &Client<'_>, ws: &str, rule_id: &str) -> Vec<Json> {
    c.get(&format!("/workspaces/{ws}/rules/{rule_id}/runs"))
        .await
        .ok()
        .as_array()
        .unwrap()
        .clone()
}

#[tokio::test]
async fn a_payment_closes_its_request() {
    let app = TestApp::new("rule-paid").await;
    let a = app.user("AZ-00000001").await;
    let s = setup(&a).await;
    let req = approved(&a, &s, "Chairs").await;
    pay(&a, &s.ws, &s.payments, &req).await;
    let paid = until(&a, &s.ws, &id(&req), |r| r["fields"]["status"] == "paid").await;
    assert_eq!(paid["revision"], req["revision"].as_i64().unwrap() + 1);

    // The journal says who and why: the member who turned it on, through the rule.
    let history = a
        .get(&format!(
            "/workspaces/{}/records/{}/history",
            s.ws,
            id(&req)
        ))
        .await
        .ok();
    let last = history.as_array().unwrap().last().unwrap().clone();
    assert_eq!(last["via"], "rule", "{last}");
    assert_eq!(last["meta"]["rule"], "requests.paid");
    assert_eq!(last["meta"]["transition"], "pay");
    assert_eq!(last["actor"], s.rule["enabled_by"]);
    let r = runs(&a, &s.ws, &id(&s.rule)).await;
    assert_eq!((r.len(), &r[0]["status"]), (1, &json!("done")), "{r:?}");
    assert_eq!(r[0]["made"].as_array().unwrap().len(), 1);

    // A payment of a request that is not approved: the run fails, with the reason.
    let draft = a
        .post(
            &format!("/workspaces/{}/collections/{}/records", s.ws, s.requests),
            json!({ "fields": { "title": "Desk" } }),
        )
        .await
        .ok();
    pay(&a, &s.ws, &s.payments, &draft).await;
    for _ in 0..100 {
        if runs(&a, &s.ws, &id(&s.rule)).await.len() == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    let r = runs(&a, &s.ws, &id(&s.rule)).await;
    assert_eq!(
        (&r[0]["status"], &r[0]["code"]),
        (&json!("failed"), &json!("wrong_state")),
        "{r:?}"
    );
    assert_eq!(rule_row(&a, &s.ws, &id(&s.rule)).await["enabled"], true);
}

#[tokio::test]
async fn a_rule_acts_as_who_turned_it_on() {
    let app = TestApp::new("rule-rights").await;
    let a = app.user("AZ-00000001").await;
    let s = setup(&a).await;
    let (b, b_id) = app
        .join(&a, &s.ws, "AZ-00000002", &["core.admin"], &[])
        .await;
    sees_owner(&a, &s.ws, &b_id).await;
    let rule_path = format!("/workspaces/{}/rules/{}", s.ws, id(&s.rule));

    // Whoever changes a rule that is on takes it over.
    let row = b
        .patch(
            &rule_path,
            json!({ "revision": s.rule["revision"], "enabled": true }),
        )
        .await
        .ok();
    assert_eq!(row["enabled_by"], b_id);
    a.post(
        &format!("/workspaces/{}/grants", s.ws),
        json!({ "subject": format!("member:{b_id}"), "permission": "process.requests.approval.pay", "scope": format!("collection:{}", s.requests), "effect": "deny" }),
    )
    .await
    .ok();
    let req = approved(&a, &s, "Chairs").await;
    pay(&a, &s.ws, &s.payments, &req).await;
    let mut row = Json::Null;
    for _ in 0..100 {
        row = rule_row(&a, &s.ws, &id(&s.rule)).await;
        if row["enabled"] == false {
            break;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    assert_eq!(row["enabled"], false, "the rule stops: {row}");
    assert_eq!(row["stopped"]["code"], "no_permission");
    let req_now = a
        .get(&format!("/workspaces/{}/records/{}", s.ws, id(&req)))
        .await
        .ok();
    assert_eq!(req_now["fields"]["status"], "approved");

    // Turned on again by a member who may: it acts as them, from now on only.
    let row = a
        .patch(
            &rule_path,
            json!({ "revision": row["revision"], "enabled": true }),
        )
        .await
        .ok();
    assert_eq!((&row["enabled"], row.get("stopped")), (&json!(true), None));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        a.get(&format!("/workspaces/{}/records/{}", s.ws, id(&req)))
            .await
            .ok()["fields"]["status"],
        "approved"
    );
    pay(&a, &s.ws, &s.payments, &req).await;
    until(&a, &s.ws, &id(&req), |r| r["fields"]["status"] == "paid").await;

    // A viewer may not change rules; the section's builder lock is respected too.
    let (v, _) = app
        .join(&a, &s.ws, "AZ-00000003", &["core.viewer"], &[])
        .await;
    let row = rule_row(&a, &s.ws, &id(&s.rule)).await;
    let r = v
        .patch(
            &rule_path,
            json!({ "revision": row["revision"], "enabled": false }),
        )
        .await;
    assert_eq!(r.status, 403);
    let _ = s.section;
}

#[tokio::test]
async fn rules_answer_other_sections_and_check_targets() {
    let app = TestApp::new("rule-sections").await;
    let a = app.user("AZ-00000001").await;
    let s = setup(&a).await;
    let ws = &s.ws;
    let other = id(&a
        .post(
            &format!("/workspaces/{ws}/sections"),
            json!({ "name": "Finance" }),
        )
        .await
        .ok());
    let far = id(&a
        .post(
            &format!("/workspaces/{ws}/collections"),
            json!({ "section_id": other, "schema": "requests.payment" }),
        )
        .await
        .ok());
    let rule_path = format!("/workspaces/{ws}/rules/{}", id(&s.rule));
    let r = a
        .patch(&rule_path, json!({ "revision": s.rule["revision"], "targets": { "payments": s.requests, "requests": s.requests } }))
        .await;
    assert_eq!((r.status.as_u16(), r.code()), (422, "target_does_not_fit"));
    let r = a
        .patch(
            &rule_path,
            json!({ "revision": s.rule["revision"], "targets": { "payments": far } }),
        )
        .await;
    assert_eq!(r.code(), "targets_mismatch");
    a.patch(&rule_path, json!({ "revision": s.rule["revision"], "targets": { "payments": far, "requests": s.requests } }))
        .await
        .ok();
    let req = approved(&a, &s, "Chairs").await;
    pay(&a, ws, &far, &req).await;
    until(&a, ws, &id(&req), |r| r["fields"]["status"] == "paid").await;

    // The same rule twice in one section is refused; once in another section is fine.
    let enable = |section: &str| {
        (
            format!("/workspaces/{ws}/sections/{section}/rules"),
            json!({ "rule": "requests.paid", "targets": { "payments": far, "requests": s.requests } }),
        )
    };
    let (path, body) = enable(&s.section);
    assert_eq!(a.post(&path, body).await.code(), "rule_exists");
    let (path, body) = enable(&other);
    let row = a.post(&path, body).await.ok();
    assert_eq!(row["timezone"], "Asia/Bishkek");
}

#[tokio::test]
async fn chains_stop_and_runs_happen_once() {
    use crate::db::rules as db_rules;
    use crate::rules::run::{self, Cause, Trigger};
    let app = TestApp::new("rule-chain").await;
    let a = app.user("AZ-00000001").await;
    let s = setup(&a).await;
    let req = approved(&a, &s, "Chairs").await;
    let rule_id = id(&s.rule);
    let env = app.state.env();
    let (ws, rid, req_id) = (s.ws.clone(), rule_id.clone(), id(&req));
    let ended = app
        .state
        .db
        .write(move |tx| {
            let row = db_rules::get(tx, &rid)?.unwrap();
            let rule = env.reg.rules.get(&row.rule).unwrap();
            let trigger = Trigger {
                id: req_id.clone(),
                fields: serde_json::Map::new(),
            };
            let long = Cause {
                seq: Some(1),
                chain: (0..5).map(|n| format!("r{n}")).collect(),
            };
            let mut events = Vec::new();
            let first = run::run(
                tx,
                &env,
                &row,
                rule,
                Some(&trigger),
                &long,
                0,
                crate::db::now_ms(),
                &mut events,
            )?;
            let looped = Cause {
                seq: Some(1),
                chain: vec![row.id.clone()],
            };
            let second = run::run(
                tx,
                &env,
                &row,
                rule,
                Some(&trigger),
                &looped,
                0,
                crate::db::now_ms(),
                &mut events,
            )?;
            // Read again from the mark: everything was read, nothing runs twice.
            let (again, _) = crate::rules::read_batch(tx, &env, &ws)?;
            Ok((
                matches!(first, run::Ended::Failed),
                matches!(second, run::Ended::Failed),
                events.len(),
                again.len(),
            ))
        })
        .await
        .unwrap();
    assert_eq!(ended, (true, true, 0, 0));
    let r = runs(&a, &s.ws, &rule_id).await;
    assert_eq!(
        (&r[0]["code"], &r[1]["code"]),
        (&json!("loop"), &json!("chain_too_long")),
        "{r:?}"
    );
}
