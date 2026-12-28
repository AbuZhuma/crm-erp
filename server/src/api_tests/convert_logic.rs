//! A workspace leaves the packages (docs/076): package processes, actions and rules
//! become its own and keep working; every template and space of the packages moves and
//! reads the same.

use serde_json::json;

use super::convert::{collections, convert, left_the_packages, same, seen};
use super::rights::id;
use super::rules::{approved, setup, until};
use crate::testkit::TestApp;

#[tokio::test]
async fn processes_actions_and_rules_become_the_workspaces() {
    let app = TestApp::new("convert-rules").await;
    let a = app.user("AZ-00000001").await;
    let s = setup(&a).await;
    let ws = &s.ws;
    let waiting = approved(&a, &s, "Chairs").await;
    let grants = format!("/workspaces/{ws}/grants");
    let pos = a
        .post(
            &format!("/workspaces/{ws}/positions"),
            json!({ "name": "Cashier" }),
        )
        .await
        .ok();
    a.post(
        &grants,
        json!({ "subject": format!("position:{}", id(&pos)), "permission": "process.requests.approval.pay", "scope": format!("collection:{}", s.requests), "effect": "deny" }),
    )
    .await
    .ok();

    let done = convert(&a, ws, "W", false).await;
    assert_eq!(
        (
            done["processes"].clone(),
            done["actions"].clone(),
            done["rules"].clone()
        ),
        (json!(1), json!(1), json!(1)),
        "{done}"
    );
    left_the_packages(&a, ws).await;
    let req = a
        .get(&format!("/workspaces/{ws}/collections/{}", s.requests))
        .await
        .ok();
    let action = req["actions"][0]["action"].as_str().unwrap().to_string();
    assert!(action.starts_with("own.a"), "{action}");
    assert_eq!(
        req["actions"][0]["targets"]["payments"],
        s.payments.as_str()
    );
    let granted = a.get(&grants).await.ok();
    let own = req["processes"][0]["process"].as_str().unwrap();
    assert_eq!(granted[0]["permission"], format!("process.{own}.pay"));
    let rules = a.get(&format!("/workspaces/{ws}/rules")).await.ok();
    assert!(
        rules[0]["rule"].as_str().unwrap().starts_with("own.r"),
        "{rules}"
    );

    // The button makes a payment; the rule answers it by a step of the own process.
    a.post(
        &format!("/workspaces/{ws}/records/{}/actions/{action}", id(&waiting)),
        json!({ "input": { "paid_on": "2026-12-19" } }),
    )
    .await
    .ok();
    until(&a, ws, &id(&waiting), |r| r["fields"]["status"] == "paid").await;
}

#[tokio::test]
async fn every_template_and_space_moves() {
    let app = TestApp::new("convert-all").await;
    let a = app.user("AZ-00000001").await;
    let templates: Vec<String> = app.state.registry.templates.keys().cloned().collect();
    let spaces: Vec<String> = app.state.registry.spaces.keys().cloned().collect();
    let mut made = Vec::new();
    for t in &templates {
        let ws = id(&a.post("/workspaces", json!({ "name": t })).await.ok());
        a.post(
            &format!("/workspaces/{ws}/sections/from-template"),
            json!({ "template": t }),
        )
        .await
        .ok();
        made.push((ws, t.clone()));
    }
    for s in &spaces {
        let ws = id(&a
            .post("/workspaces", json!({ "name": s, "template": s }))
            .await
            .ok());
        made.push((ws, s.clone()));
    }
    for (ws, name) in &made {
        let before = seen(&a, ws).await;
        let tables = collections(&a, ws).await.len();
        let done = convert(&a, ws, name, false).await;
        assert_eq!(done["tables"], tables, "{name}: {done}");
        left_the_packages(&a, ws).await;
        same(&before, &seen(&a, ws).await, name);
        // A copy loads it back through the checks of own structures.
        let copy = a
            .post(&format!("/workspaces/{ws}/copy"), json!({ "name": name }))
            .await
            .ok();
        a.delete(
            &format!("/workspaces/{}", id(&copy["workspace"])),
            json!({}),
        )
        .await
        .ok();
    }
}
