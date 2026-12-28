//! The notebook of a table (docs/081): one long text at most, given and taken back.

use serde_json::{json, Value as Json};

use super::own_tables::{field, id, start, table};
use crate::testkit::TestApp;

fn notebook_of(t: &Json) -> Vec<String> {
    t["own"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["notebook"] == json!(true))
        .map(|f| f["id"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn a_table_has_one_notebook_and_only_a_long_text_is_one() {
    let app = TestApp::new("notebook").await;
    let (u, ws, sec) = start(&app).await;
    let t = table(&u, &ws, &sec, "Topics").await;
    field(
        &u,
        &ws,
        &t,
        json!({ "type": "core.text", "title": "Title" }),
    )
    .await;
    field(
        &u,
        &ws,
        &t,
        json!({ "type": "core.long_text", "title": "Note" }),
    )
    .await;
    let t = field(
        &u,
        &ws,
        &t,
        json!({ "type": "core.long_text", "title": "Lesson", "notebook": true }),
    )
    .await;
    assert_eq!(notebook_of(&t), ["f3"]);
    let base = format!("/workspaces/{ws}/collections/{}/fields", id(&t));
    let r = u
        .patch(
            &format!("{base}/f1"),
            json!({ "revision": t["revision"], "notebook": true }),
        )
        .await;
    assert_eq!(r.status, 422, "{}", r.body);
    assert_eq!(r.code(), "invalid_field");
    let r = u
        .post(&base, json!({ "revision": t["revision"], "field": { "type": "core.text", "title": "X", "notebook": true } }))
        .await;
    assert_eq!(r.status, 422, "a short text is no notebook: {}", r.body);
    let t = u
        .patch(
            &format!("{base}/f2"),
            json!({ "revision": t["revision"], "notebook": true }),
        )
        .await
        .ok();
    assert_eq!(notebook_of(&t), ["f2"], "the notebook moved");
    let t = u
        .patch(
            &format!("{base}/f2"),
            json!({ "revision": t["revision"], "notebook": false }),
        )
        .await
        .ok();
    assert!(notebook_of(&t).is_empty());
    let t = field(
        &u,
        &ws,
        &t,
        json!({ "type": "core.long_text", "title": "Off", "notebook": false }),
    )
    .await;
    assert!(
        t["own"]["fields"][3].get("notebook").is_none(),
        "false is no option"
    );
}
