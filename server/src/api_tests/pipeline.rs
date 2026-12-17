//! The command pipeline: idempotency, revisions, the journal.

use serde_json::{json, Value as Json};

use crate::testkit::TestApp;

fn seqs(page: &Json) -> Vec<i64> {
    page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["seq"].as_i64().unwrap())
        .collect()
}

#[tokio::test]
async fn a_repeated_key_runs_once() {
    let app = TestApp::new("pipe-idem").await;
    let u = app.user("AZ-00000001").await;
    let (ws, _, coll) = u.notes(&[]).await;
    let path = format!("/workspaces/{ws}/collections/{coll}/records");
    let body = json!({ "fields": { "title": "Once" } });
    let first = u
        .send(
            axum::http::Method::POST,
            &path,
            Some(body.clone()),
            Some("k-1"),
        )
        .await;
    assert_eq!(first.status, 201);
    assert!(first.headers.get("idempotent-replayed").is_none());
    let again = u
        .send(axum::http::Method::POST, &path, Some(body), Some("k-1"))
        .await;
    assert_eq!(again.status, 201);
    assert_eq!(again.headers["idempotent-replayed"], "true");
    assert_eq!(again.body, first.body);
    let list = u.get(&format!("{path}?count=true")).await.ok();
    assert_eq!(list["count"], 1);

    // The same key for another request is refused.
    let other = u
        .send(
            axum::http::Method::POST,
            &path,
            Some(json!({ "fields": { "title": "Twice" } })),
            Some("k-1"),
        )
        .await;
    assert_eq!(
        (other.status.as_u16(), other.code()),
        (422, "command_id_reused")
    );
    // Keys belong to their user.
    let v = app.user("AZ-00000002").await;
    v.send(
        axum::http::Method::POST,
        "/workspaces",
        Some(json!({ "name": "B" })),
        Some("k-1"),
    )
    .await
    .ok();
    // The key is written to the journal.
    let changes = u.get(&format!("/workspaces/{ws}/changes")).await.ok();
    assert!(changes["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["command_id"] == "k-1"));
}

#[tokio::test]
async fn stale_revision_is_a_conflict() {
    let app = TestApp::new("pipe-rev").await;
    let u = app.user("AZ-00000001").await;
    let (ws, _, coll) = u.notes(&[]).await;
    let rec = u
        .post(
            &format!("/workspaces/{ws}/collections/{coll}/records"),
            json!({ "fields": { "title": "A" } }),
        )
        .await
        .ok();
    let path = format!("/workspaces/{ws}/records/{}", rec["id"].as_str().unwrap());
    assert_eq!(rec["revision"], 1);
    let r2 = u
        .patch(&path, json!({ "revision": 1, "fields": { "title": "B" } }))
        .await
        .ok();
    assert_eq!(r2["revision"], 2);
    let stale = u
        .patch(&path, json!({ "revision": 1, "fields": { "title": "C" } }))
        .await;
    assert_eq!(
        (stale.status.as_u16(), stale.code()),
        (409, "revision_conflict")
    );
    assert_eq!(stale.body["details"]["revision"], 2);
    assert_eq!(u.get(&path).await.ok()["fields"]["title"], "B");
    // A patch that changes nothing keeps the revision and writes no journal entry.
    let last = u.get(&format!("/workspaces/{ws}")).await.ok()["last_seq"].clone();
    let same = u
        .patch(&path, json!({ "revision": 2, "fields": { "title": "B" } }))
        .await
        .ok();
    assert_eq!(same["revision"], 2);
    assert_eq!(
        u.get(&format!("/workspaces/{ws}")).await.ok()["last_seq"],
        last
    );
}

#[tokio::test]
async fn journal_has_no_gaps_and_failures_leave_nothing() {
    let app = TestApp::new("pipe-journal").await;
    let u = app.user("AZ-00000001").await;
    let (ws, sec, _) = u.notes(&[]).await;
    let before = u.get(&format!("/workspaces/{ws}/changes")).await.ok();
    let last = before["last_seq"].as_i64().unwrap();
    assert_eq!(seqs(&before), (1..=last).collect::<Vec<_>>());

    // The collection is written before the unknown dataset is found: all of it rolls back.
    let r = u
        .post(
            &format!("/workspaces/{ws}/collections"),
            json!({ "section_id": sec, "schema": "notes.note", "datasets": ["notes.nope"] }),
        )
        .await;
    assert_eq!(r.status, 422, "{}", r.body);
    let after = u.get(&format!("/workspaces/{ws}/changes")).await.ok();
    assert_eq!(after["last_seq"], last);
    assert_eq!(
        u.get(&format!("/workspaces/{ws}/collections"))
            .await
            .ok()
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // The next change takes the next number.
    u.post(
        &format!("/workspaces/{ws}/sections"),
        json!({ "name": "Second" }),
    )
    .await
    .ok();
    let page = u
        .get(&format!("/workspaces/{ws}/changes?since={last}"))
        .await
        .ok();
    assert_eq!(seqs(&page), vec![last + 1]);
    assert_eq!(page["items"][0]["op"], "create");
    assert_eq!(page["items"][0]["via"], "ui");
}

#[tokio::test]
async fn history_of_a_record() {
    let app = TestApp::new("pipe-history").await;
    let u = app.user("AZ-00000001").await;
    let (ws, _, coll) = u.notes(&[]).await;
    let rec = u
        .post(
            &format!("/workspaces/{ws}/collections/{coll}/records"),
            json!({ "fields": { "title": "A", "status": "open" } }),
        )
        .await
        .ok();
    let path = format!("/workspaces/{ws}/records/{}", rec["id"].as_str().unwrap());
    u.patch(
        &path,
        json!({ "revision": 1, "fields": { "status": "done" } }),
    )
    .await
    .ok();
    u.delete(&path, json!({ "revision": 2 })).await.ok();
    let r = u.delete(&path, json!({})).await;
    assert_eq!(r.code(), "already_deleted");
    u.post(&format!("{path}/restore"), json!({})).await.ok();
    let h = u.get(&format!("{path}/history")).await.ok();
    let ops: Vec<&str> = h
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["op"].as_str().unwrap())
        .collect();
    assert_eq!(ops, ["create", "update", "delete", "restore"]);
    assert_eq!(h[1]["before"]["fields"], json!({ "status": "open" }));
    assert_eq!(h[1]["after"]["fields"], json!({ "status": "done" }));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn parallel_writes_number_without_gaps() {
    let app = TestApp::new("pipe-parallel").await;
    let u = app.user("AZ-00000001").await;
    let (ws, _, coll) = u.notes(&[]).await;
    let start = u.get(&format!("/workspaces/{ws}")).await.ok()["last_seq"]
        .as_i64()
        .unwrap();
    let path = format!("/workspaces/{ws}/collections/{coll}/records");
    let mut tasks = tokio::task::JoinSet::new();
    for i in 0..40 {
        let (app, auth, path) = (app.clone(), u.auth.clone(), path.clone());
        tasks.spawn(async move {
            app.client(auth)
                .post(&path, json!({ "fields": { "title": format!("n{i}") } }))
                .await
                .status
        });
    }
    while let Some(status) = tasks.join_next().await {
        assert_eq!(status.unwrap(), 201);
    }
    let page = u
        .get(&format!("/workspaces/{ws}/changes?since={start}"))
        .await
        .ok();
    assert_eq!(seqs(&page), (start + 1..=start + 40).collect::<Vec<_>>());
    assert_eq!(page["last_seq"], start + 40);
}
