//! How fast changes reach followers.

use serde_json::json;

use super::{follow, last_seq, next_of, sees_owner, VIEWER};
use crate::testkit::TestApp;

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
