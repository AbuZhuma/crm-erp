//! What offline clients rely on (docs/019): a record ID chosen on the device, and a
//! command sent again with the same key after the connection broke.

use axum::http::Method;
use serde_json::json;

use crate::testkit::TestApp;

/// A UUIDv7 with the given time in milliseconds.
fn v7_at(ms: u64) -> String {
    let ts = uuid::Timestamp::from_unix(uuid::NoContext, ms / 1000, (ms % 1000) as u32 * 1_000_000);
    uuid::Uuid::new_v7(ts).to_string()
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

#[tokio::test]
async fn client_ids_are_checked() {
    let app = TestApp::new("offline-ids").await;
    let u = app.user("AZ-00000001").await;
    let (ws, _, coll) = u.notes(&[]).await;
    let path = format!("/workspaces/{ws}/collections/{coll}/records");
    let body = |id: &str| json!({ "id": id, "fields": { "title": "made offline" } });

    let id = v7_at(now_ms() - 3_600_000);
    let r = u.post(&path, body(&id)).await.ok();
    assert_eq!(r["id"], id.as_str());
    let got = u.get(&format!("/workspaces/{ws}/records/{id}")).await.ok();
    assert_eq!(got["fields"]["title"], "made offline");

    let r = u.post(&path, body(&id)).await;
    assert_eq!((r.status.as_u16(), r.code()), (409, "id_taken"));

    for bad in [
        uuid::Builder::from_random_bytes([7; 16])
            .into_uuid()
            .to_string(),
        v7_at(now_ms()).to_uppercase(),
        v7_at(now_ms() + 2 * 86_400_000),
        "not-an-id".to_string(),
    ] {
        let r = u.post(&path, body(&bad)).await;
        assert_eq!(
            (r.status.as_u16(), r.code(), r.body["field"].as_str()),
            (400, "invalid_id", Some("id")),
            "{bad}"
        );
    }
    // A slightly fast device clock is fine.
    let ahead = v7_at(now_ms() + 3_600_000);
    u.post(&path, body(&ahead)).await.ok();
}

#[tokio::test]
async fn a_queued_create_sent_twice_makes_one_record() {
    let app = TestApp::new("offline-retry").await;
    let u = app.user("AZ-00000001").await;
    let (ws, _, coll) = u.notes(&[]).await;
    let path = format!("/workspaces/{ws}/collections/{coll}/records");
    let id = v7_at(now_ms());
    let body = json!({ "id": id, "fields": { "title": "once" } });
    let key = "5f0c7d43-6f0e-4b8e-9d3c-1f2a3b4c5d6e";
    let first = u
        .send(Method::POST, &path, Some(body.clone()), Some(key))
        .await;
    let again = u.send(Method::POST, &path, Some(body), Some(key)).await;
    assert_eq!(first.status.as_u16(), 201);
    assert_eq!(again.status.as_u16(), 201);
    assert_eq!(first.body, again.body);
    let list = u
        .get(&format!("{path}?f.title=eq:once&count=true"))
        .await
        .ok();
    assert_eq!(list["count"], 1);
}

#[tokio::test]
async fn the_service_worker_knows_its_build_and_pages_their_person() {
    let app = TestApp::new("offline-worker").await;
    let u = app.user("AZ-00000001").await;
    let (ws, _, _) = u.notes(&[]).await;

    let sw = u.page(Method::GET, "/sw.js").await;
    assert_eq!(sw.status.as_u16(), 200);
    assert_eq!(sw.headers["cache-control"], "no-cache");
    let js = sw.body.as_str().unwrap();
    let v = crate::ASSET_VERSION;
    assert!(
        js.starts_with(&format!(
            "const VERSION = \"{v}\";\nconst STATIC = \"crm-static-{v}-"
        )),
        "{}",
        &js[..120]
    );
    assert!(js.contains(&format!("\"/static/{v}/js/app.js\"")));
    assert!(!js.contains("/tests/"), "tests are not kept");
    assert!(!js.contains("js/offline/sw.js\""), "nor the worker itself");

    for path in ["/".to_string(), format!("/w/{ws}")] {
        let page = u.page(Method::GET, &path).await;
        assert_eq!(page.headers["x-crm-user"], "AZ-00000001", "{path}");
    }
    // Pages for nobody are not kept.
    let anon = app.client(crate::testkit::Auth::None);
    assert!(anon
        .page(Method::GET, "/")
        .await
        .headers
        .get("x-crm-user")
        .is_none());
}
