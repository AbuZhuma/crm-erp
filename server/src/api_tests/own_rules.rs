//! Own actions and rules (docs/058): a button and a rule made through the API, run by the
//! same engines as package ones, and stepping an own process.

use serde_json::{json, Value as Json};
use std::time::Duration;

use super::own_processes::{coll, make, step, tasks, work};
use super::own_tables::{field, id, start, table};
use crate::testkit::{Client, TestApp};

fn both(s: &str) -> Json {
    json!({ "ru": s, "en": s })
}

async fn log_items(u: &Client<'_>, ws: &str, log: &Json) -> Vec<String> {
    let list = u
        .get(&format!(
            "/workspaces/{ws}/collections/{}/records?sort=created_at",
            id(log)
        ))
        .await
        .ok();
    list["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["fields"]["f1"].as_str().unwrap_or_default().to_string())
        .collect()
}

#[tokio::test]
async fn own_buttons_and_rules_step_an_own_process() {
    let app = TestApp::new("own-rules").await;
    let (u, ws, sec) = start(&app).await;
    let t = tasks(&u, &ws, &sec).await;
    let p = make(&u, &ws, &t, work()).await;
    let log = table(&u, &ws, &sec, "Log").await;
    field(
        &u,
        &ws,
        &log,
        json!({ "type": "core.text", "title": "Note" }),
    )
    .await;

    // A button: a note into the log, then the first step.
    let button = json!({
        "title": both("Start with a note"),
        "on": "record",
        "input": [{ "id": "note", "type": "core.text", "title": both("Note"), "required": true }],
        "do": [
            { "create": "log", "fields": { "f1": "@input.note" } },
            { "transition": { "process": p, "id": "start" }, "record": "@record" },
        ],
    });
    let c = coll(&u, &ws, &t).await;
    let actions = format!("/workspaces/{ws}/collections/{}/own-actions", id(&t));
    let r = u
        .post(
            &actions,
            json!({ "revision": c["revision"], "action": button.clone(), "targets": {} }),
        )
        .await;
    assert_eq!(
        r.code(),
        "invalid_definition",
        "the log is not bound: {}",
        r.body
    );
    let r = u
        .post(
            &actions,
            json!({ "revision": c["revision"], "action": button, "targets": { "log": id(&log) } }),
        )
        .await;
    assert_eq!(r.status, 201, "{}", r.body);
    let a = r.body["actions"][0]["action"].as_str().unwrap().to_string();
    assert!(a.starts_with("own.a"), "{a}");

    let recs = format!("/workspaces/{ws}/collections/{}/records", id(&t));
    let rec = u
        .post(&recs, json!({ "fields": { "f1": "Paint" } }))
        .await
        .ok();
    let r = u
        .post(
            &format!("/workspaces/{ws}/records/{}/actions/{a}", id(&rec)),
            json!({ "revision": rec["revision"], "input": { "note": "begun" } }),
        )
        .await;
    assert_eq!(r.status, 200, "{}", r.body);
    let rec = u
        .get(&format!("/workspaces/{ws}/records/{}", id(&rec)))
        .await
        .ok();
    assert_eq!(rec["fields"]["f2"], "doing");
    assert_eq!(log_items(&u, &ws, &log).await, ["begun"]);

    // The process stays while the button steps it.
    let c = coll(&u, &ws, &t).await;
    let r = u
        .delete(
            &format!("/workspaces/{ws}/collections/{}/processes/{p}", id(&t)),
            json!({ "revision": c["revision"] }),
        )
        .await;
    assert_eq!(r.code(), "process_in_use", "{}", r.body);

    // A rule: a finished task leaves a line in the log.
    let rule = json!({
        "title": both("Finished into the log"),
        "on": { "event": "process.transitioned", "target": "tasks", "process": p, "transition": "finish" },
        "do": [{ "create": "log", "fields": { "f1": "Done: {record.f1}" } }],
    });
    let targets = json!({ "tasks": id(&t), "log": id(&log) });
    let r = u
        .post(
            &format!("/workspaces/{ws}/sections/{sec}/own-rules"),
            json!({ "rule": rule, "targets": targets }),
        )
        .await;
    assert_eq!(r.status, 201, "{}", r.body);
    let row = r.body;
    assert!(row["rule"].as_str().unwrap().starts_with("own.r"));
    step(&u, &ws, &rec, &p, "finish").await;
    let mut seen = Vec::new();
    for _ in 0..100 {
        seen = log_items(&u, &ws, &log).await;
        if seen.len() == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    assert_eq!(seen, ["begun", "Done: Paint"]);

    // A new definition, then gone; a field it reads cannot go meanwhile.
    let rule_path = format!("/workspaces/{ws}/rules/{}", id(&row));
    let mut renamed = rule.clone();
    renamed["title"] = both("Log of finished");
    renamed["do"][0]["fields"]["f1"] = json!("{record.f9}");
    let r = u
        .patch(
            &rule_path,
            json!({ "revision": row["revision"], "rule": renamed.clone() }),
        )
        .await;
    assert_eq!(r.code(), "invalid_definition", "{}", r.body);
    renamed["do"][0]["fields"]["f1"] = json!("Finished {record.f1}");
    let r = u
        .patch(
            &rule_path,
            json!({ "revision": row["revision"], "rule": renamed }),
        )
        .await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert_eq!(r.body["def"]["def"]["title"]["en"], "Log of finished");
    let row = r.body;
    let l = coll(&u, &ws, &log).await;
    let r = u
        .delete(
            &format!("/workspaces/{ws}/collections/{}/fields/f1", id(&log)),
            json!({ "revision": l["revision"] }),
        )
        .await;
    assert_eq!(r.code(), "field_in_use", "{}", r.body);
    let r = u
        .delete(&rule_path, json!({ "revision": row["revision"] }))
        .await;
    assert_eq!(r.status, 200, "{}", r.body);
    let rules = u.get(&format!("/workspaces/{ws}/rules")).await.ok();
    assert_eq!(rules, json!([]));
}
