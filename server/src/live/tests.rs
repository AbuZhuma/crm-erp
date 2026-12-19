//! Real time through the hub, without a socket: what followers get and when it ends.
//! The socket itself is tested in `api_tests::live`.

use axum::http::{header, HeaderMap};
use serde_json::{json, Value as Json};
use std::time::Duration;
use tokio::sync::mpsc;

use super::{Joiner, Out, QUEUE};
use crate::auth::caller::identify;
use crate::auth::session::SESSION_COOKIE;
use crate::commands::Caller;
use crate::testkit::{Auth, Client, TestApp};

const VIEWER: &str = "core.viewer";

fn id(v: &Json) -> String {
    v["id"].as_str().unwrap().to_string()
}

async fn caller(c: &Client<'_>) -> Caller {
    let Auth::Session(token) = &c.auth else {
        panic!("a session client")
    };
    let mut h = HeaderMap::new();
    h.insert(
        header::COOKIE,
        format!("{SESSION_COOKIE}={token}").parse().unwrap(),
    );
    match identify(&c.app.state, &h).await {
        Ok((caller, _)) => caller,
        Err(_) => panic!("signed in"),
    }
}

async fn last_seq(c: &Client<'_>, ws: &str) -> i64 {
    c.get(&format!("/workspaces/{ws}/changes?since=0&limit=1"))
        .await
        .ok()["last_seq"]
        .as_i64()
        .unwrap()
}

async fn follow(c: &Client<'_>, ws: &str, since: i64) -> mpsc::Receiver<Out> {
    let (tx, rx) = mpsc::channel(QUEUE);
    let live = &c.app.state.live;
    let j = Joiner {
        id: live.next_id(),
        caller: caller(c).await,
        since,
        tx,
    };
    live.join(ws, j);
    rx
}

/// The next message; `last` says whether the subscription ended with it.
async fn next(rx: &mut mpsc::Receiver<Out>) -> (Json, bool) {
    let got = tokio::time::timeout(Duration::from_secs(5), rx.recv())
        .await
        .expect("a message in time")
        .expect("still subscribed");
    let (text, last) = match got {
        Out::Message(t) => (t, false),
        Out::Last(t) => (t, true),
    };
    (serde_json::from_str(&text).unwrap(), last)
}

async fn next_of(rx: &mut mpsc::Receiver<Out>, kind: &str) -> Json {
    let (m, _) = next(rx).await;
    assert_eq!(m["type"], kind, "{m}");
    m
}

async fn note(c: &Client<'_>, ws: &str, coll: &str, fields: Json) -> Json {
    c.post(
        &format!("/workspaces/{ws}/collections/{coll}/records"),
        json!({ "fields": fields }),
    )
    .await
    .ok()
}

/// Let `who` see the owner's records: without a position one sees only one's own.
async fn sees_owner(a: &Client<'_>, ws: &str, who: &str) {
    let owner = id(&a.get(&format!("/workspaces/{ws}/members")).await.ok()[0]);
    a.post(
        &format!("/workspaces/{ws}/visibility"),
        json!({ "subject": format!("member:{who}"), "target": format!("member:{owner}"), "effect": "allow" }),
    )
    .await
    .ok();
}

#[tokio::test]
async fn a_follower_gets_only_what_they_may_see() {
    let app = TestApp::new("live-visible").await;
    let a = app.user("AZ-00000001").await;
    let (ws, _, coll) = a.notes(&[]).await;
    let (b, b_id) = app.join(&a, &ws, "AZ-00000002", &[VIEWER], &[]).await;
    a.post(
        &format!("/workspaces/{ws}/grants"),
        json!({ "subject": format!("member:{b_id}"), "permission": "field.read", "scope": format!("field:{coll}:day"), "effect": "deny" }),
    )
    .await
    .ok();
    let seq = last_seq(&a, &ws).await;
    let mut rx = follow(&b, &ws, seq).await;
    let hello = next_of(&mut rx, "subscribed").await;
    assert_eq!(hello["seq"], seq);
    assert!(hello["mine"]["collections"][&coll]["fields"]
        .get("day")
        .is_none());

    // The owner's record is not for b: the run still says which numbers it covered.
    note(&a, &ws, &coll, json!({ "title": "hidden" })).await;
    let m = next_of(&mut rx, "changes").await;
    assert_eq!(
        (m["from"].as_i64(), m["to"].as_i64()),
        (Some(seq + 1), Some(seq + 1))
    );
    assert_eq!(m["items"], json!([]));
    assert_eq!(m["records"], json!({}));

    // Seeing someone more changes no button, yet the lists must be read again.
    sees_owner(&a, &ws, &b_id).await;
    next_of(&mut rx, "rights").await;
    let m = next_of(&mut rx, "changes").await;
    assert_eq!(m["from"].as_i64(), Some(seq + 2));
    let rec = note(
        &a,
        &ws,
        &coll,
        json!({ "title": "shown", "day": "2026-01-02" }),
    )
    .await;
    let m = next_of(&mut rx, "changes").await;
    assert_eq!(m["from"], m["to"]);
    let item = &m["items"][0];
    assert_eq!(
        (item["entity"].as_str(), item["op"].as_str()),
        (Some("record"), Some("create"))
    );
    assert!(item["after"]["fields"].get("day").is_none(), "{item}");
    let got = &m["records"][id(&rec)];
    assert_eq!(got["fields"]["title"], "shown");
    assert_eq!(got["revision"], rec["revision"]);
    assert!(got["fields"].get("day").is_none(), "{got}");
}

#[tokio::test]
async fn rights_changes_reach_the_follower_and_removal_ends_it() {
    let app = TestApp::new("live-rights").await;
    let a = app.user("AZ-00000001").await;
    let (ws, _, coll) = a.notes(&[]).await;
    let (b, b_id) = app.join(&a, &ws, "AZ-00000002", &[VIEWER], &[]).await;
    let mut rx = follow(&b, &ws, last_seq(&a, &ws).await).await;
    let hello = next_of(&mut rx, "subscribed").await;
    assert!(hello["mine"]["collections"].get(&coll).is_some());

    a.post(
        &format!("/workspaces/{ws}/grants"),
        json!({ "subject": format!("member:{b_id}"), "permission": "records.read", "scope": format!("collection:{coll}"), "effect": "deny" }),
    )
    .await
    .ok();
    let m = next_of(&mut rx, "rights").await;
    assert!(m["mine"]["collections"].get(&coll).is_none(), "{m}");
    next_of(&mut rx, "changes").await;

    a.post(
        &format!("/workspaces/{ws}/members/{b_id}/remove"),
        json!({}),
    )
    .await
    .ok();
    let (m, last) = next(&mut rx).await;
    assert_eq!((m["type"].as_str(), last), (Some("gone"), true));
    assert!(rx.recv().await.is_none());

    // Not a member: following is refused the same way.
    let mut rx = follow(&b, &ws, 0).await;
    let (m, last) = next(&mut rx).await;
    assert_eq!((m["type"].as_str(), last), (Some("gone"), true));
}

#[tokio::test]
async fn a_late_joiner_catches_up_and_a_wrong_number_starts_over() {
    let app = TestApp::new("live-catch-up").await;
    let a = app.user("AZ-00000001").await;
    let (ws, _, coll) = a.notes(&[]).await;
    let seq = last_seq(&a, &ws).await;
    let mut early = follow(&a, &ws, seq).await;
    next_of(&mut early, "subscribed").await;
    for t in ["one", "two", "three"] {
        note(&a, &ws, &coll, json!({ "title": t })).await;
    }
    let now = last_seq(&a, &ws).await;
    assert_eq!(now, seq + 3);

    // What a late joiner missed comes in one run, then `subscribed` at the same place.
    let mut late = follow(&a, &ws, seq).await;
    let m = next_of(&mut late, "changes").await;
    assert_eq!(
        (m["from"].as_i64(), m["to"].as_i64()),
        (Some(seq + 1), Some(now))
    );
    assert_eq!(m["records"].as_object().unwrap().len(), 3);
    assert_eq!(next_of(&mut late, "subscribed").await["seq"], now);

    // The early follower got the same numbers, with nothing missing or repeated.
    let mut covered = seq;
    while covered < now {
        let m = next_of(&mut early, "changes").await;
        assert_eq!(m["from"].as_i64(), Some(covered + 1));
        covered = m["to"].as_i64().unwrap();
    }
    assert_eq!(covered, now);

    for since in [now + 1, -1] {
        let mut rx = follow(&a, &ws, since).await;
        let (m, last) = next(&mut rx).await;
        assert_eq!((m["type"].as_str(), last), (Some("reset"), true), "{since}");
        assert_eq!(m["seq"], now);
    }
}

#[tokio::test]
async fn a_record_handed_out_of_sight_is_lost_to_who_saw_it() {
    let app = TestApp::new("live-lost").await;
    let a = app.user("AZ-00000001").await;
    let (ws, _, coll) = a.notes(&[]).await;
    let (b, b_id) = app.join(&a, &ws, "AZ-00000002", &[VIEWER], &[]).await;
    let (_, c_id) = app.join(&a, &ws, "AZ-00000003", &[VIEWER], &[]).await;
    sees_owner(&a, &ws, &b_id).await;
    let rec = note(&a, &ws, &coll, json!({ "title": "moving" })).await;
    let mut rx = follow(&b, &ws, last_seq(&a, &ws).await).await;
    next_of(&mut rx, "subscribed").await;

    a.post(
        &format!("/workspaces/{ws}/records/{}/owner", id(&rec)),
        json!({ "revision": rec["revision"], "owner": c_id }),
    )
    .await
    .ok();
    let m = next_of(&mut rx, "changes").await;
    assert_eq!(m["items"], json!([]));
    assert_eq!(m["lost"], json!([id(&rec)]));
}

/// Commit → sent to 50 followers, each with their own rights (docs/019: within 20 ms).
/// `cargo test --release perf_live -- --ignored --nocapture`
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn perf_live_fifty_followers() {
    const FOLLOWERS: usize = 50;
    const ROUNDS: usize = 20;
    let app = TestApp::new("live-perf").await;
    let a = app.user("AZ-00000001").await;
    let (ws, _, coll) = a.notes(&[]).await;
    let mut inboxes = Vec::new();
    for i in 0..FOLLOWERS {
        let (c, m) = app
            .join(&a, &ws, &format!("AZ-{:08}", 100 + i), &[VIEWER], &[])
            .await;
        sees_owner(&a, &ws, &m).await;
        inboxes.push(c);
    }
    let seq = last_seq(&a, &ws).await;
    let mut rxs = Vec::new();
    for c in &inboxes {
        let mut rx = follow(c, &ws, seq).await;
        next_of(&mut rx, "subscribed").await;
        rxs.push(rx);
    }
    let mut times = Vec::new();
    for i in 0..ROUNDS {
        let path = format!("/workspaces/{ws}/collections/{coll}/records");
        let body = json!({ "fields": { "title": format!("n{i}") } });
        let started = std::time::Instant::now();
        a.post(&path, body).await.ok();
        let committed = started.elapsed();
        for rx in &mut rxs {
            let m = next_of(rx, "changes").await;
            assert_eq!(m["items"].as_array().unwrap().len(), 1);
        }
        times.push((started.elapsed() - committed).as_secs_f64() * 1000.0);
    }
    times.sort_by(f64::total_cmp);
    eprintln!(
        "live: {FOLLOWERS} followers, after commit to the last one: median {:.1} ms, max {:.1} ms",
        times[ROUNDS / 2],
        times[ROUNDS - 1]
    );
}
