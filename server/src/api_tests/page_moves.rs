//! Moving a block to another page of the section (docs/025): both pages or neither.

use serde_json::{json, Value as Json};

use super::rights::EDITOR;
use crate::testkit::TestApp;

fn id(v: &Json) -> String {
    v["id"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn a_block_moves_between_pages_of_a_section() {
    let app = TestApp::new("b-move").await;
    let u = app.user("AZ-00000001").await;
    let (ws, sec, coll) = u.notes(&[]).await;
    let base = format!("/workspaces/{ws}/sections/{sec}/pages");
    let table = json!({ "view": "core.any_table", "collection": coll });
    let cards = json!({ "view": "core.any_cards", "collection": coll });
    let a = u
        .post(&base, json!({ "name": "A", "blocks": [table, cards] }))
        .await
        .ok();
    let b = u
        .post(&base, json!({ "name": "B", "blocks": [table] }))
        .await
        .ok();
    let path = |n: usize| format!("/workspaces/{ws}/pages/{}/blocks/{n}/move", id(&a));
    let body = |extra: Json| {
        let mut v =
            json!({ "revision": a["revision"], "to": id(&b), "to_revision": b["revision"] });
        v.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        v
    };

    // Refusals leave both pages as they were.
    for (n, sent, status, code) in [
        (1, json!({ "revision": 99 }), 409, "revision_conflict"),
        (1, json!({ "to_revision": 99 }), 409, "revision_conflict"),
        (5, json!({}), 404, "not_found"),
        (1, json!({ "to": id(&a) }), 422, "invalid_page"),
    ] {
        let r = u.post(&path(n), body(sent)).await;
        assert_eq!((r.status.as_u16(), r.code()), (status, code), "{}", r.body);
    }
    let same = u
        .get(&format!("/workspaces/{ws}/pages/{}", id(&a)))
        .await
        .ok();
    assert_eq!(same["revision"], a["revision"]);

    // The cards go first on B: A keeps the table, B has both.
    let moved = u.post(&path(1), body(json!({ "at": 0 }))).await.ok();
    assert_eq!(moved["from"]["blocks"], json!([table]));
    assert_eq!(moved["to"]["blocks"], json!([cards, table]));
    assert_eq!(
        moved["from"]["revision"],
        a["revision"].as_i64().unwrap() + 1
    );
    assert_eq!(moved["to"]["revision"], b["revision"].as_i64().unwrap() + 1);

    // One entry per page, both from the one command, before and after.
    let changes = u.get(&format!("/workspaces/{ws}/changes")).await.ok();
    let last: Vec<&Json> = changes["items"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .take(2)
        .collect();
    let ids: Vec<&str> = last
        .iter()
        .map(|c| c["entity_id"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&id(&a).as_str()) && ids.contains(&id(&b).as_str()));
    assert!(last
        .iter()
        .all(|c| c["entity"] == "page" && c["op"] == "update"));
    assert_eq!(last[0]["command_id"], last[1]["command_id"]);
    let of = |page: &Json| *last.iter().find(|c| c["entity_id"] == page["id"]).unwrap();
    assert_eq!(of(&a)["before"]["blocks"], json!([table, cards]));
    assert_eq!(of(&b)["after"]["blocks"], json!([cards, table]));
}

#[tokio::test]
async fn a_block_stays_in_its_section_and_needs_the_right() {
    let app = TestApp::new("b-move-limits").await;
    let u = app.user("AZ-00000001").await;
    let (ws, sec, coll) = u.notes(&[]).await;
    let block = json!({ "view": "notes.table", "collection": coll });
    let page = |sec: &str, name: &str| {
        let path = format!("/workspaces/{ws}/sections/{sec}/pages");
        let blocks = json!([block]);
        let name = name.to_string();
        let u = &u;
        async move {
            u.post(&path, json!({ "name": name, "blocks": blocks }))
                .await
                .ok()
        }
    };
    let a = page(&sec, "A").await;
    let other = u
        .post(
            &format!("/workspaces/{ws}/sections"),
            json!({ "name": "Other" }),
        )
        .await
        .ok();
    let far = u
        .post(
            &format!("/workspaces/{ws}/sections/{}/pages", id(&other)),
            json!({ "name": "Far" }),
        )
        .await
        .ok();
    let path = format!("/workspaces/{ws}/pages/{}/blocks/0/move", id(&a));
    let to =
        |p: &Json| json!({ "revision": a["revision"], "to": id(p), "to_revision": p["revision"] });

    // Not into another section: its pages show its own tables.
    let r = u.post(&path, to(&far)).await;
    assert_eq!(
        (r.status.as_u16(), r.code(), r.body["field"].as_str()),
        (422, "invalid_page", Some("to")),
        "{}",
        r.body
    );

    // Not onto an archived page.
    let b = page(&sec, "B").await;
    let archived = u
        .post(
            &format!("/workspaces/{ws}/pages/{}/archive", id(&b)),
            json!({}),
        )
        .await
        .ok();
    let r = u.post(&path, to(&archived)).await;
    assert_eq!((r.status.as_u16(), r.code()), (409, "page_archived"));

    // Changing pages is configuring the section.
    let c = page(&sec, "C").await;
    let (editor, _) = app.join(&u, &ws, "AZ-00000002", &[EDITOR], &[]).await;
    let r = editor.post(&path, to(&c)).await;
    assert_eq!(r.status, 403, "{}", r.body);
    u.post(&path, to(&c)).await.ok();
}
