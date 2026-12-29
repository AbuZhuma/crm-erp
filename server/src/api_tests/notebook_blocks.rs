//! A notebook block (docs/091): the long texts of a table, parted by a choice field, on a
//! page of any section of the workspace.

use serde_json::json;

use super::own_tables::{field, id, start, table};
use crate::testkit::TestApp;

#[tokio::test]
async fn a_notebook_shows_a_table_of_another_section_by_its_text_and_parts() {
    let app = TestApp::new("notebook-blocks").await;
    let (u, ws, sec) = start(&app).await;
    let t = table(&u, &ws, &sec, "Topics").await;
    field(
        &u,
        &ws,
        &t,
        json!({ "type": "core.text", "title": "Code", "required": true }),
    )
    .await;
    field(
        &u,
        &ws,
        &t,
        json!({ "type": "core.choice", "title": "Part", "options": [{ "id": "a", "title": "A" }, { "id": "b", "title": "B" }] }),
    )
    .await;
    field(
        &u,
        &ws,
        &t,
        json!({ "type": "core.long_text", "title": "Note", "notebook": true }),
    )
    .await;
    let other = u
        .post(
            &format!("/workspaces/{ws}/sections"),
            json!({ "name": "Notebooks" }),
        )
        .await
        .ok();
    let pages = format!("/workspaces/{ws}/sections/{}/pages", id(&other));
    let page = |block| u.post(&pages, json!({ "name": "All", "blocks": [block] }));
    let notebook = json!({ "view": "core.any_notebook", "collection": id(&t), "text": "f3", "group_by": "f2" });
    let made = page(notebook.clone()).await;
    assert_eq!(made.status, 201, "{}", made.body);
    assert_eq!(made.body["blocks"][0]["group_by"], "f2");

    // Only a notebook reaches another section; its settings name fields of their kind.
    let refused = [
        json!({ "view": "core.any_table", "collection": id(&t) }),
        json!({ "view": "core.any_notebook", "collection": id(&t), "text": "f1" }),
        json!({ "view": "core.any_notebook", "collection": id(&t), "group_by": "f3" }),
        json!({ "view": "core.any_notebook", "collection": id(&t), "text": "f9" }),
    ];
    for b in refused {
        let r = page(b.clone()).await;
        assert_eq!(r.status, 422, "{b}: {}", r.body);
    }
    let here = format!("/workspaces/{ws}/sections/{sec}/pages");
    let r = u
        .post(
            &here,
            json!({ "name": "T", "blocks": [{ "view": "core.any_table", "collection": id(&t), "group_by": "f2" }] }),
        )
        .await;
    assert_eq!(r.status, 422, "a table is not parted: {}", r.body);

    // The feed's counts: every record of a part, and those with a text written.
    let records = format!("/workspaces/{ws}/collections/{}/records", id(&t));
    for (code, part, note) in [
        ("A1", "a", Some("x")),
        ("A2", "a", None),
        ("B1", "b", Some("y")),
    ] {
        u.post(
            &records,
            json!({ "fields": { "f1": code, "f2": part, "f3": note } }),
        )
        .await
        .ok();
    }
    let written = u
        .get(&format!("{records}?f.f3=notempty&fields=f2&limit=500"))
        .await
        .ok();
    assert_eq!(written["items"].as_array().unwrap().len(), 2, "{written}");

    // The field the notebook shows cannot be taken away while it shows it.
    let now = u
        .get(&format!("/workspaces/{ws}/collections/{}", id(&t)))
        .await
        .ok();
    let gone = u
        .delete(
            &format!("/workspaces/{ws}/collections/{}/fields/f3", id(&t)),
            json!({ "revision": now["revision"] }),
        )
        .await;
    assert_ne!(gone.status, 200, "{}", gone.body);
}
