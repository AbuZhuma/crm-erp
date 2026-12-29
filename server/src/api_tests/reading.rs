//! A long text to read on a page of its own (docs/089).

use axum::http::Method;
use serde_json::json;

use super::own_tables::{field, id, start, table};
use crate::testkit::TestApp;

#[tokio::test]
async fn a_text_to_read_shows_alone_and_safe_to_whoever_reads_the_record() {
    let app = TestApp::new("reading").await;
    let (u, ws, sec) = start(&app).await;
    let t = table(&u, &ws, &sec, "Topics").await;
    field(
        &u,
        &ws,
        &t,
        json!({ "type": "core.text", "title": "Code", "required": true }),
    )
    .await;
    let t = field(
        &u,
        &ws,
        &t,
        json!({ "type": "core.long_text", "title": "Lesson", "reading": true }),
    )
    .await;
    assert_eq!(t["own"]["fields"][1]["reading"], json!(true));
    let r = u
        .post(&format!("/workspaces/{ws}/collections/{}/fields", id(&t)), json!({ "revision": t["revision"], "field": { "type": "core.text", "title": "X", "reading": true } }))
        .await;
    assert_eq!(r.status, 422, "a short text is no text to read: {}", r.body);
    let rec = u
        .post(
            &format!("/workspaces/{ws}/collections/{}/records", id(&t)),
            json!({ "fields": { "f1": "OG-14", "f2": "## Rule\n\n**Dash** between <script>alert(1)</script> nouns.\n\n| a | b |\n|---|---|\n| 1 | 2 |" } }),
        )
        .await
        .ok();
    let path = format!("/read/{ws}/{}/f2", id(&rec));
    let page = u.page(Method::GET, &path).await;
    assert_eq!(page.status, 200);
    let html = String::from_utf8(page.raw.clone()).unwrap();
    assert!(
        html.contains("<h1 class=\"read-title\">OG-14</h1>"),
        "{html}"
    );
    assert!(
        html.contains("<h2>Rule</h2>")
            && html.contains("<strong>Dash</strong>")
            && html.contains("<table>"),
        "{html}"
    );
    assert!(
        !html.contains("<script>"),
        "raw HTML is shown as text: {html}"
    );
    assert!(
        !html.contains("/static/") || !html.contains(".js\""),
        "no scripts on the page"
    );

    // Not a long text, no such field, someone outside the workspace: not found.
    assert_eq!(
        u.page(Method::GET, &format!("/read/{ws}/{}/f1", id(&rec)))
            .await
            .status,
        404
    );
    assert_eq!(
        u.page(Method::GET, &format!("/read/{ws}/{}/f9", id(&rec)))
            .await
            .status,
        404
    );
    let other = app.user("AZ-00000002").await;
    assert_eq!(other.page(Method::GET, &path).await.status, 404);

    // Taken back, it is a plain long text again.
    let now = u
        .get(&format!("/workspaces/{ws}/collections/{}", id(&t)))
        .await
        .ok();
    let t = u
        .patch(
            &format!("/workspaces/{ws}/collections/{}/fields/f2", id(&t)),
            json!({ "revision": now["revision"], "reading": false }),
        )
        .await
        .ok();
    assert!(t["own"]["fields"][1].get("reading").is_none());
}
