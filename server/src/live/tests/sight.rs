//! The `sight` mark: it moves with what this follower may see, and only with that, so
//! offline copies are fetched again exactly when they may hold what is no longer theirs.

use serde_json::json;

use super::{follow, last_seq, next, next_of, VIEWER};
use crate::testkit::TestApp;

#[tokio::test]
async fn sight_follows_own_rights_only() {
    let app = TestApp::new("live-sight").await;
    let a = app.user("AZ-00000001").await;
    let (ws, _, coll) = a.notes(&[]).await;
    let (b, b_id) = app.join(&a, &ws, "AZ-00000002", &[VIEWER], &[]).await;
    let (_, c_id) = app.join(&a, &ws, "AZ-00000003", &[VIEWER], &[]).await;
    let deny = |who: &str| json!({ "subject": format!("member:{who}"), "permission": "records.read", "scope": format!("collection:{coll}"), "effect": "deny" });
    let grants = format!("/workspaces/{ws}/grants");

    let mut rx = follow(&b, &ws, last_seq(&a, &ws).await).await;
    let first = next_of(&mut rx, "subscribed").await["sight"].clone();
    assert_eq!(first.as_str().map(str::len), Some(16));

    // Someone else's rights change: the mark of b stays.
    a.post(&grants, deny(&c_id)).await.ok();
    let mut again = follow(&b, &ws, last_seq(&a, &ws).await).await;
    assert_eq!(next_of(&mut again, "subscribed").await["sight"], first);

    // Their own do: told at once, and the same on the next visit.
    a.post(&grants, deny(&b_id)).await.ok();
    // The earlier grant came as an (empty) change; skip to what is about b.
    let changed = loop {
        let (m, _) = next(&mut rx).await;
        if m["type"] == "rights" {
            break m["sight"].clone();
        }
    };
    assert_ne!(changed, first);
    let mut later = follow(&b, &ws, last_seq(&a, &ws).await).await;
    assert_eq!(next_of(&mut later, "subscribed").await["sight"], changed);
}
