//! Edit locks through the API (docs/019): one person changes one object at a time.

use serde_json::{json, Value as Json};

use super::rights::{id, sees_owner, EDITOR, VIEWER};
use crate::testkit::{Auth, Client, TestApp};

const ADMIN: &str = "core.admin";

async fn note(c: &Client<'_>, ws: &str, coll: &str, title: &str) -> Json {
    c.post(
        &format!("/workspaces/{ws}/collections/{coll}/records"),
        json!({ "fields": { "title": title } }),
    )
    .await
    .ok()
}

#[tokio::test]
async fn a_held_record_is_changed_only_by_its_holder() {
    let app = TestApp::new("locks-record").await;
    let a = app.user("AZ-00000001").await;
    let (ws, _, coll) = a.notes(&[]).await;
    let (e, e_id) = app.join(&a, &ws, "AZ-00000002", &[EDITOR], &[]).await;
    sees_owner(&a, &ws, &e_id).await;
    let rec = note(&a, &ws, &coll, "shared").await;
    let locks = format!("/workspaces/{ws}/locks");
    let path = format!("/workspaces/{ws}/records/{}", id(&rec));

    let r = e
        .post(&locks, json!({ "entity": "record", "id": id(&rec) }))
        .await;
    assert_eq!(r.status, 201);
    let lock = r.body;
    assert_eq!(lock["holder"], e_id);
    // Taking it again renews it: same lock, 200.
    let again = e
        .post(&locks, json!({ "entity": "record", "id": id(&rec) }))
        .await;
    assert_eq!(
        (again.status.as_u16(), &again.body["id"]),
        (200, &lock["id"])
    );

    // The owner may not change, delete or hand over what someone else holds.
    let r = a
        .patch(
            &path,
            json!({ "revision": rec["revision"], "fields": { "title": "mine" } }),
        )
        .await;
    assert_eq!((r.status.as_u16(), r.code()), (423, "locked"));
    assert_eq!(r.body["details"]["lock"]["holder"], e_id);
    let r = a
        .delete(&path, json!({ "revision": rec["revision"] }))
        .await;
    assert_eq!(r.status, 423);
    let r = a
        .post(
            &format!("{path}/owner"),
            json!({ "revision": rec["revision"], "owner": e_id }),
        )
        .await;
    assert_eq!(r.status, 423);
    let r = a
        .post(&locks, json!({ "entity": "record", "id": id(&rec) }))
        .await;
    assert_eq!((r.status.as_u16(), r.code()), (423, "locked"));

    // The holder changes it.
    let saved = e
        .patch(
            &path,
            json!({ "revision": rec["revision"], "fields": { "title": "theirs" } }),
        )
        .await
        .ok();
    let lock_path = format!("{locks}/{}", id(&lock));
    e.post(&format!("{lock_path}/renew"), json!({})).await.ok();
    assert_eq!(
        a.post(&format!("{lock_path}/renew"), json!({}))
            .await
            .status,
        404
    );
    let r = e.delete(&lock_path, json!({})).await.ok();
    assert_eq!(r["id"], lock["id"]);
    assert_eq!(e.get(&locks).await.ok(), json!([]));

    // Free again: anyone may change it, with or without a lock.
    a.patch(
        &path,
        json!({ "revision": saved["revision"], "fields": { "title": "free" } }),
    )
    .await
    .ok();
}

#[tokio::test]
async fn breaking_a_lock_needs_the_right_and_is_journaled() {
    let app = TestApp::new("locks-break").await;
    let a = app.user("AZ-00000001").await;
    let (ws, _, coll) = a.notes(&[]).await;
    let (e, e_id) = app.join(&a, &ws, "AZ-00000002", &[EDITOR], &[]).await;
    let (m, m_id) = app.join(&a, &ws, "AZ-00000003", &[ADMIN], &[]).await;
    let (v, v_id) = app.join(&a, &ws, "AZ-00000004", &[VIEWER], &[]).await;
    for who in [&e_id, &m_id, &v_id] {
        sees_owner(&a, &ws, who).await;
    }
    let rec = note(&a, &ws, &coll, "held").await;
    let locks = format!("/workspaces/{ws}/locks");
    let lock = e
        .post(&locks, json!({ "entity": "record", "id": id(&rec) }))
        .await
        .ok();
    let lock_path = format!("{locks}/{}", id(&lock));

    // A viewer may not even take a lock: they cannot change the record.
    let r = v
        .post(&locks, json!({ "entity": "record", "id": id(&rec) }))
        .await;
    assert_eq!((r.status.as_u16(), r.code()), (403, "no_permission"));
    // They see the lock, but may not break it.
    assert_eq!(v.get(&locks).await.ok()[0]["id"], lock["id"]);
    let r = v.delete(&lock_path, json!({})).await;
    assert_eq!(
        (r.status.as_u16(), r.body["details"]["permission"].as_str()),
        (403, Some("locks.break"))
    );

    // An administrator may; the journal says who broke whose lock.
    m.delete(&lock_path, json!({})).await.ok();
    let history = a
        .get(&format!("/workspaces/{ws}/records/{}/history", id(&rec)))
        .await
        .ok();
    let last = history.as_array().unwrap().last().unwrap().clone();
    assert_eq!(
        (last["op"].as_str(), last["actor"].as_str()),
        (Some("unlock"), Some(m_id.as_str()))
    );
    assert_eq!(last["before"]["holder"], e_id);
    assert_eq!(e.delete(&lock_path, json!({})).await.status, 404);

    // Read-only tokens never lock.
    let token = a
        .post("/tokens", json!({ "name": "ro", "read_only": true }))
        .await
        .ok();
    let ro = app.client(Auth::Token(token["token"].as_str().unwrap().into()));
    let r = ro
        .post(&locks, json!({ "entity": "record", "id": id(&rec) }))
        .await;
    assert_eq!((r.status.as_u16(), r.code()), (403, "read_only_token"));
}

#[tokio::test]
async fn locks_are_shown_only_on_what_one_sees() {
    let app = TestApp::new("locks-sight").await;
    let a = app.user("AZ-00000001").await;
    let (ws, sec, coll) = a.notes(&[]).await;
    let (v, _) = app.join(&a, &ws, "AZ-00000002", &[VIEWER], &[]).await;
    let rec = note(&a, &ws, &coll, "private").await;
    let locks = format!("/workspaces/{ws}/locks");
    a.post(&locks, json!({ "entity": "record", "id": id(&rec) }))
        .await
        .ok();
    a.post(&locks, json!({ "entity": "section", "id": sec }))
        .await
        .ok();
    assert_eq!(a.get(&locks).await.ok().as_array().unwrap().len(), 2);
    // Without a rule the viewer does not see the owner's records, nor locks on them.
    let seen = v.get(&locks).await.ok();
    assert_eq!(seen.as_array().unwrap().len(), 1);
    assert_eq!(seen[0]["entity"], "section");
    let r = v
        .post(&locks, json!({ "entity": "record", "id": id(&rec) }))
        .await;
    assert_eq!(r.status, 404);
    let r = a
        .post(&locks, json!({ "entity": "table", "id": coll }))
        .await;
    assert_eq!((r.status.as_u16(), r.code()), (422, "invalid_entity"));
}

#[tokio::test]
async fn a_section_in_the_builder_is_set_up_by_one_person() {
    let app = TestApp::new("locks-section").await;
    let a = app.user("AZ-00000001").await;
    let (ws, sec, coll) = a.notes(&[]).await;
    let (m, _) = app.join(&a, &ws, "AZ-00000002", &[ADMIN], &[]).await;
    let locks = format!("/workspaces/{ws}/locks");
    let lock = m
        .post(&locks, json!({ "entity": "section", "id": sec }))
        .await
        .ok();

    let pages = format!("/workspaces/{ws}/sections/{sec}/pages");
    let r = a
        .post(&pages, json!({ "name": "Mine", "blocks": [] }))
        .await;
    assert_eq!((r.status.as_u16(), r.code()), (423, "locked"));
    let forms = format!("/workspaces/{ws}/collections/{coll}/forms");
    let r = a
        .post(&forms, json!({ "name": "Mine", "groups": [] }))
        .await;
    assert_eq!(r.status, 423);
    // The holder works on.
    let page = m
        .post(&pages, json!({ "name": "Theirs", "blocks": [] }))
        .await
        .ok();
    m.delete(&format!("{locks}/{}", id(&lock)), json!({}))
        .await
        .ok();
    a.patch(
        &format!("/workspaces/{ws}/pages/{}", id(&page)),
        json!({ "revision": page["revision"], "name": "Renamed" }),
    )
    .await
    .ok();
}
