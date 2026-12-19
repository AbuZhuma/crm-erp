//! Locks in real time: followers learn who holds what, if they see the object.

use serde_json::json;

use super::{follow, id, last_seq, next_of, note, sees_owner, VIEWER};
use crate::testkit::TestApp;

#[tokio::test]
async fn followers_see_locks_on_what_they_see() {
    let app = TestApp::new("live-locks").await;
    let a = app.user("AZ-00000001").await;
    let (ws, _, coll) = a.notes(&[]).await;
    let (b, b_id) = app.join(&a, &ws, "AZ-00000002", &[VIEWER], &[]).await;
    let (c, _) = app.join(&a, &ws, "AZ-00000003", &[VIEWER], &[]).await;
    sees_owner(&a, &ws, &b_id).await;
    let rec = note(&a, &ws, &coll, json!({ "title": "held" })).await;
    let seq = last_seq(&a, &ws).await;
    let mut seer = follow(&b, &ws, seq).await;
    assert_eq!(next_of(&mut seer, "subscribed").await["locks"], json!([]));
    let mut blind = follow(&c, &ws, seq).await;
    next_of(&mut blind, "subscribed").await;

    let locks = format!("/workspaces/{ws}/locks");
    let lock = a
        .post(&locks, json!({ "entity": "record", "id": id(&rec) }))
        .await
        .ok();
    let m = next_of(&mut seer, "lock").await;
    assert_eq!(
        (m["held"].as_bool(), &m["lock"]["id"]),
        (Some(true), &lock["id"])
    );
    // Renewing is not news.
    a.post(&format!("{locks}/{}/renew", id(&lock)), json!({}))
        .await
        .ok();

    // Who joins now finds the lock in `subscribed`.
    let mut late = follow(&b, &ws, seq).await;
    let hello = next_of(&mut late, "subscribed").await;
    assert_eq!(hello["locks"][0]["entity_id"], id(&rec));

    a.delete(&format!("{locks}/{}", id(&lock)), json!({}))
        .await
        .ok();
    let m = next_of(&mut seer, "lock").await;
    assert_eq!(m["held"], false);

    // The one who does not see the record heard nothing of it: next is a change.
    note(&a, &ws, &coll, json!({ "title": "later" })).await;
    next_of(&mut blind, "changes").await;
}
