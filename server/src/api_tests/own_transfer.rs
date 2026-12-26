//! Own tables in a workspace file (docs/056): a copy gets them with new IDs, its own
//! data tables, and references that lead to its own records.

use serde_json::json;

use super::own_tables::{field, id, start, table};
use super::transfer::{items, records};
use crate::testkit::TestApp;

#[tokio::test]
async fn a_copy_has_the_own_tables_with_new_ids() {
    let app = TestApp::new("own-copy").await;
    let (u, ws, sec) = start(&app).await;
    let people = table(&u, &ws, &sec, "People").await;
    field(
        &u,
        &ws,
        &people,
        json!({ "type": "core.text", "title": "Name" }),
    )
    .await;
    let posts = table(&u, &ws, &sec, "Posts").await;
    field(
        &u,
        &ws,
        &posts,
        json!({ "type": "core.ref", "title": "Person", "target": people["schema"] }),
    )
    .await;
    let al = u
        .post(
            &format!("/workspaces/{ws}/collections/{}/records", id(&people)),
            json!({ "fields": { "f1": "Al" } }),
        )
        .await
        .ok();
    let r = u
        .post(
            &format!("/workspaces/{ws}/collections/{}/records", id(&posts)),
            json!({ "fields": { "f1": al["id"] } }),
        )
        .await;
    assert_eq!(r.status, 201, "{}", r.body);

    let made = u
        .post(&format!("/workspaces/{ws}/copy"), json!({ "name": "Copy" }))
        .await;
    assert_eq!(made.status, 201, "{}", made.body);
    let copy = id(&made.body["workspace"]);
    let list = u.get(&format!("/workspaces/{copy}/collections")).await.ok();
    let find = |name: &str| {
        items(&list)
            .into_iter()
            .find(|c| c["name"] == name)
            .unwrap()
    };
    let (people2, posts2) = (find("People"), find("Posts"));
    assert_ne!(id(&people2), id(&people));
    assert_eq!(
        people2["schema"].as_str().unwrap(),
        format!("own.t{}", id(&people2).replace('-', ""))
    );
    assert_eq!(
        posts2["own"]["fields"][0]["target"], people2["schema"],
        "the reference leads to the copy's table"
    );

    let person = records(&u, &copy, &id(&people2)).await;
    let post = records(&u, &copy, &id(&posts2)).await;
    assert_eq!(person[0]["fields"]["f1"], "Al");
    assert_eq!(post[0]["fields"]["f1"], person[0]["id"]);

    // The copy's tables take new records and new fields of their own.
    let r = u
        .post(
            &format!("/workspaces/{copy}/collections/{}/records", id(&posts2)),
            json!({ "fields": { "f1": person[0]["id"] } }),
        )
        .await;
    assert_eq!(r.status, 201, "{}", r.body);
    let t = field(
        &u,
        &copy,
        &people2,
        json!({ "type": "core.date", "title": "Born" }),
    )
    .await;
    assert_eq!(t["own"]["fields"][1]["id"], "f2");
    assert_eq!(
        records(&u, &ws, &id(&posts)).await.len(),
        1,
        "the source is untouched"
    );
}
