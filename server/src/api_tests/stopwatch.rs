//! The stopwatch through the API (docs/027): one per member, stopped into a session and,
//! if asked, a report of the day in one command; thrown away without a trace.

use serde_json::json;

use super::rights::id;
use super::today::{add, prep};
use crate::testkit::TestApp;

/// Move a running stopwatch's start back, as if it had run so long.
async fn ran(app: &TestApp, ws: &str, seconds: i64) {
    let ws = ws.to_string();
    app.state
        .db
        .write(move |tx| {
            tx.execute(
                "UPDATE stopwatches SET started_at = started_at - ?1 WHERE workspace_id = ?2",
                rusqlite::params![seconds * 1000, ws],
            )?;
            Ok(())
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn a_stopwatch_stops_into_a_session_and_a_report() {
    let app = TestApp::new("stopwatch").await;
    let a = app.user("AZ-00000001").await;
    let s = prep(&a).await;
    let ws = &s.ws;
    let tasks = s.coll("Расписание", "study.task");
    let sessions = s.coll("Расписание", "study.session");
    let math = add(
        &a,
        ws,
        &tasks,
        json!({ "title": "Математика", "direction": "ort", "repeat": "day" }),
    )
    .await;
    let path = format!("/workspaces/{ws}/stopwatch");

    let sw = a.post(&path, json!({ "task": id(&math) })).await.ok();
    assert_eq!(sw["collection_id"], sessions.as_str());
    assert_eq!(sw["fields"]["direction"], "ort", "taken from the task");
    assert_eq!(sw["label"]["ru"], "ОРТ · Математика");
    assert_eq!(a.post(&path, json!({})).await.code(), "stopwatch_running");
    assert_eq!(a.get(&path).await.ok()["stopwatch"]["revision"], 1);
    let all = a.get("/me/stopwatches").await.ok();
    assert_eq!(all["items"].as_array().unwrap().len(), 1);

    // Nothing to write yet, nor more than it ran.
    let stop = format!("{path}/stop");
    let r = a.post(&stop, json!({ "revision": 1 })).await;
    assert_eq!(r.code(), "invalid_duration");
    ran(&app, ws, 2 * 3600).await;
    let r = a
        .post(&stop, json!({ "revision": 1, "duration": 3 * 3600 }))
        .await;
    assert_eq!(r.code(), "invalid_duration");
    assert_eq!(
        a.post(&stop, json!({ "revision": 7 })).await.code(),
        "stale_revision"
    );
    let r = a
        .post(&stop, json!({ "revision": 1, "fields": { "start": "x" } }))
        .await;
    assert_eq!(r.code(), "invalid_field");

    let done = a
        .post(&stop, json!({ "revision": 1, "duration": 5400, "fields": { "note": "Дроби" }, "done": true, "fact": "20 задач" }))
        .await
        .ok();
    let session = &done["session"]["record"]["fields"];
    assert_eq!(session["duration"], 5400);
    assert_eq!(session["direction"], "ort");
    assert_eq!(session["note"], "Дроби");
    assert_eq!(session["task"], math["id"]);
    assert_eq!(done["report"]["record"]["fields"]["done"], true);
    assert_eq!(done["report"]["record"]["fields"]["fact"], "20 задач");
    assert!(a.get(&path).await.ok()["stopwatch"].is_null());

    // Time is counted from sessions, in seconds, and said to be time.
    let metric = a
        .get(&format!(
            "/workspaces/{ws}/collections/{sessions}/metrics/study.minutes_ort"
        ))
        .await
        .ok();
    assert_eq!(metric["unit"], "duration");
    // Summed over the points: started two hours ago, the session may fall on yesterday.
    let total: i64 = metric["series"][0]["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["v"].as_str().unwrap().parse::<i64>().unwrap())
        .sum();
    assert_eq!(total, 5400);
}

#[tokio::test]
async fn a_stopwatch_without_a_task_changes_and_is_thrown_away() {
    let app = TestApp::new("stopwatch-free").await;
    let a = app.user("AZ-00000001").await;
    let s = prep(&a).await;
    let ws = &s.ws;
    let tasks = s.coll("Расписание", "study.task");
    let sessions = s.coll("Расписание", "study.session");
    let path = format!("/workspaces/{ws}/stopwatch");

    let sw = a
        .post(&path, json!({ "fields": { "direction": "ielts" } }))
        .await
        .ok();
    assert_eq!(sw["collection_id"], sessions.as_str());
    assert_eq!(sw["label"]["en"], "IELTS");
    // Done needs a task.
    ran(&app, ws, 600).await;
    let r = a
        .post(
            &format!("{path}/stop"),
            json!({ "revision": 1, "done": true }),
        )
        .await;
    assert_eq!(r.code(), "no_task");

    let anki = add(
        &a,
        ws,
        &tasks,
        json!({ "title": "Anki", "direction": "ielts", "repeat": "day" }),
    )
    .await;
    let sw = a
        .patch(&path, json!({ "revision": 1, "task": id(&anki) }))
        .await
        .ok();
    assert_eq!(sw["revision"], 2);
    assert_eq!(sw["label"]["en"], "IELTS · Anki");
    let r = a.patch(&path, json!({ "revision": 1 })).await;
    assert_eq!(r.code(), "stale_revision");

    a.delete(&path, json!({})).await.ok();
    assert!(a.get(&path).await.ok()["stopwatch"].is_null());
    let none = a
        .get(&format!("/workspaces/{ws}/collections/{sessions}/records"))
        .await
        .ok();
    assert!(
        none["items"].as_array().unwrap().is_empty(),
        "nothing written"
    );
    assert_eq!(a.delete(&path, json!({})).await.status, 404);

    // Not a member: no stopwatch here.
    let b = app.user("AZ-00000002").await;
    assert_eq!(b.post(&path, json!({})).await.status, 404);
}

/// Move a paused stopwatch's start and pause back, as if it had been paused so long.
async fn paused_for(app: &TestApp, ws: &str, seconds: i64) {
    let ws = ws.to_string();
    app.state
        .db
        .write(move |tx| {
            tx.execute(
                "UPDATE stopwatches SET started_at = started_at - ?1, paused_at = paused_at - ?1
                 WHERE workspace_id = ?2",
                rusqlite::params![seconds * 1000, ws],
            )?;
            Ok(())
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn a_paused_stopwatch_does_not_count_the_pause_and_comes_back_after_a_discard() {
    let app = TestApp::new("stopwatch-pause").await;
    let a = app.user("AZ-00000001").await;
    let s = prep(&a).await;
    let ws = &s.ws;
    let sessions = s.coll("Расписание", "study.session");
    let path = format!("/workspaces/{ws}/stopwatch");

    a.post(&path, json!({ "fields": { "direction": "ort" } }))
        .await
        .ok();
    ran(&app, ws, 600).await;
    let sw = a
        .post(&format!("{path}/pause"), json!({ "revision": 1 }))
        .await
        .ok();
    assert!(sw["paused_at"].is_string());
    assert_eq!(sw["revision"], 2);
    let again = a
        .post(&format!("{path}/pause"), json!({ "revision": 2 }))
        .await
        .ok();
    assert_eq!(again["revision"], 2, "a paused one stays as it is");
    paused_for(&app, ws, 300).await;
    let sw = a
        .post(&format!("{path}/resume"), json!({ "revision": 2 }))
        .await
        .ok();
    assert!(sw["paused_at"].is_null());
    let pause = sw["paused_ms"].as_i64().unwrap();
    assert!((300_000..302_000).contains(&pause), "{pause}");

    // Thrown away and put back: the same start and pauses.
    let gone = a.delete(&path, json!({})).await.ok()["stopwatch"].clone();
    assert!(a.get(&path).await.ok()["stopwatch"].is_null());
    let back = a
        .post(
            &format!("{path}/restore"),
            json!({
                "task_id": gone["task_id"], "collection_id": gone["collection_id"], "fields": gone["fields"],
                "started_at": gone["started_at"], "paused_at": gone["paused_at"], "paused_ms": gone["paused_ms"],
            }),
        )
        .await;
    assert_eq!(back.status, 201, "{}", back.body);
    assert_eq!(back.body["started_at"], gone["started_at"]);
    let r = a
        .post(
            &format!("{path}/restore"),
            json!({ "collection_id": gone["collection_id"], "started_at": gone["started_at"] }),
        )
        .await;
    assert_eq!(r.code(), "stopwatch_running");

    let done = a
        .post(&format!("{path}/stop"), json!({ "revision": 1 }))
        .await
        .ok();
    let id = done["session"]["record"]["id"].clone();
    let list = a
        .get(&format!("/workspaces/{ws}/collections/{sessions}/records"))
        .await
        .ok();
    let rec = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == id)
        .cloned()
        .unwrap();
    let d = rec["fields"]["duration"].as_i64().unwrap();
    assert!((600..603).contains(&d), "the pause is not counted: {d}");
}
