//! Timed jobs through the API (docs/021): a timed step of a process and a scheduled rule.
//! Time "passes" by making jobs due now: the runner does not poll, it is woken.

use serde_json::{json, Value as Json};
use std::time::Duration;

use super::rights::id;
use super::rules::{setup, until, APPROVAL};
use crate::testkit::TestApp;

/// Make every job due now and wake the runner: time passes without waiting.
async fn time_passes(app: &TestApp) {
    app.state
        .db
        .write(|tx| {
            tx.execute("UPDATE jobs SET due_at = ?1", [crate::db::now_ms() - 1])?;
            Ok(())
        })
        .await
        .unwrap();
    app.state.jobs.wake();
}

async fn jobs_of(app: &TestApp, prefix: &str) -> Vec<(String, i64)> {
    let prefix = format!("{prefix}%");
    app.state
        .db
        .read(move |c| {
            let mut stmt =
                c.prepare("SELECT key, due_at FROM jobs WHERE key LIKE ?1 ORDER BY key")?;
            let rows = stmt.query_map([prefix], |r| Ok((r.get(0)?, r.get(1)?)))?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
        .await
        .unwrap()
}

#[tokio::test]
async fn a_draft_cancels_itself_when_its_time_comes() {
    let app = TestApp::new("rule-timed").await;
    let a = app.user("AZ-00000001").await;
    let s = setup(&a).await;
    let ws = &s.ws;
    let path = format!("/workspaces/{ws}/collections/{}/records", s.requests);
    let stays = a
        .post(&path, json!({ "fields": { "title": "Stays" } }))
        .await
        .ok();
    let leaves = a
        .post(&path, json!({ "fields": { "title": "Leaves" } }))
        .await
        .ok();
    let key = |r: &Json| format!("step:{}:{APPROVAL}:expire", id(r));
    let jobs = jobs_of(&app, "step:").await;
    assert_eq!(jobs.len(), 2);
    let month = 30 * 24 * 3600 * 1000;
    assert!(jobs
        .iter()
        .all(|(_, due)| (due - crate::db::now_ms() - month).abs() < 60_000));

    // Leaving the state takes the job away.
    let body =
        json!({ "process": APPROVAL, "transition": "cancel", "revision": leaves["revision"] });
    a.post(
        &format!("/workspaces/{ws}/records/{}/transitions", id(&leaves)),
        body,
    )
    .await
    .ok();
    assert_eq!(
        jobs_of(&app, "step:")
            .await
            .iter()
            .map(|j| j.0.clone())
            .collect::<Vec<_>>(),
        vec![key(&stays)]
    );

    time_passes(&app).await;
    let done = until(&a, ws, &id(&stays), |r| {
        r["fields"]["status"] == "cancelled"
    })
    .await;
    let history = a
        .get(&format!("/workspaces/{ws}/records/{}/history", id(&done)))
        .await
        .ok();
    let last = history.as_array().unwrap().last().unwrap().clone();
    assert_eq!(
        (&last["via"], &last["meta"]["transition"]),
        (&json!("timer"), &json!("expire")),
        "{last}"
    );
    assert!(jobs_of(&app, "step:").await.is_empty());
}

#[tokio::test]
async fn the_note_of_the_day_comes_once() {
    let app = TestApp::new("rule-daily").await;
    let a = app.user("AZ-00000001").await;
    let (ws, sec, coll) = a.notes(&[]).await;
    let row = a
        .post(&format!("/workspaces/{ws}/sections/{sec}/rules"), json!({ "rule": "notes.daily", "targets": { "notes": coll }, "timezone": "Europe/Berlin" }))
        .await
        .ok();
    let jobs = jobs_of(&app, "schedule:").await;
    assert_eq!(jobs.len(), 1);
    let ahead = jobs[0].1 - crate::db::now_ms();
    assert!(ahead > 0 && ahead <= 24 * 3600 * 1000, "{ahead}");

    // Days were missed (the job is long overdue): one note, and the next run is ahead.
    time_passes(&app).await;
    let list = format!("/workspaces/{ws}/collections/{coll}/records");
    for _ in 0..100 {
        if !a.get(&list).await.ok()["items"]
            .as_array()
            .unwrap()
            .is_empty()
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    let items = a.get(&list).await.ok()["items"].as_array().unwrap().clone();
    assert_eq!(items.len(), 1, "{items:?}");
    assert!(items[0]["fields"]["title"]
        .as_str()
        .unwrap()
        .starts_with("Заметка на 20"));
    assert_eq!(items[0]["fields"]["status"], "open");
    let next = jobs_of(&app, "schedule:").await;
    assert!(next[0].1 > crate::db::now_ms());

    // Off: no job.
    a.patch(
        &format!("/workspaces/{ws}/rules/{}", id(&row)),
        json!({ "revision": row["revision"], "enabled": false }),
    )
    .await
    .ok();
    assert!(jobs_of(&app, "schedule:").await.is_empty());
}
