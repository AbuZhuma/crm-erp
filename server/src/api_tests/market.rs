//! The marketplace (docs/072): rights at the level of the platform, directions, builds
//! taken from a section and published in versions, the collection, and a section
//! installed into another account's workspace as its own structures.

use serde_json::{json, Value as Json};

use super::own_tables::{field, id, table};
use super::transfer::items;
use crate::testkit::{Client, TestApp, MARKET_ADMIN};

pub(super) fn both(s: &str) -> Json {
    json!({ "ru": s, "en": s })
}

pub(super) fn ids(list: &Json) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|b| b["id"].as_str().unwrap().to_string())
        .collect()
}

/// A workspace of `u` named `name`.
pub(super) async fn workspace(u: &Client<'_>, name: &str) -> String {
    id(&u.post("/workspaces", json!({ "name": name })).await.ok())
}

/// The first direction, by its slug.
pub(super) async fn direction(u: &Client<'_>, slug: &str) -> String {
    let list = u.get("/market/categories").await.ok();
    list.as_array()
        .unwrap()
        .iter()
        .find(|c| c["slug"] == slug)
        .map(id)
        .unwrap()
}

/// A build made, put in a direction and published by `u`.
pub(super) async fn published(u: &Client<'_>, from: Json, title: &str) -> Json {
    let b = u
        .post(
            "/market/builds",
            json!({ "from": from, "title": { "ru": title } }),
        )
        .await;
    assert_eq!(b.status, 201, "{}", b.body);
    let edu = direction(u, "education").await;
    let path = format!("/market/builds/{}", id(&b.body));
    u.patch(&path, json!({ "category": edu })).await.ok();
    u.post(&format!("{path}/publish"), json!({})).await.ok()
}

#[tokio::test]
async fn a_section_is_published_collected_and_installed_as_own_structures() {
    let app = TestApp::new("market-section").await;
    let admin = app.user(MARKET_ADMIN).await;
    let ws = workspace(&admin, "Source").await;
    let made = admin
        .post(
            &format!("/workspaces/{ws}/sections/from-template"),
            json!({ "template": "requests.requests" }),
        )
        .await
        .ok();
    let sec = id(&made["section"]);
    let log = table(&admin, &ws, &sec, "Log").await;
    field(
        &admin,
        &ws,
        &log,
        json!({ "type": "core.text", "title": "Note" }),
    )
    .await;
    let page = admin
        .post(
            &format!("/workspaces/{ws}/sections/{sec}/pages"),
            json!({ "name": "Log", "blocks": [{ "view": "core.any_table", "collection": id(&log), "columns": ["f1"] }] }),
        )
        .await;
    assert_eq!(page.status, 201, "{}", page.body);
    admin
        .post(
            &format!("/workspaces/{ws}/collections/{}/records", id(&log)),
            json!({ "fields": { "f1": "a record stays home" } }),
        )
        .await
        .ok();

    let draft = admin
        .post(
            "/market/builds",
            json!({ "from": { "workspace": ws, "section": sec }, "title": { "ru": "Заявки" } }),
        )
        .await;
    assert_eq!(draft.status, 201, "{}", draft.body);
    let b = draft.body;
    assert_eq!(b["kind"], "section");
    assert_eq!(b["title"], both("Заявки"), "one language fills the other");
    let counts = &b["preview"]["counts"];
    assert_eq!(counts["sections"], 1);
    assert_eq!(counts["tables"], 3, "{}", b["preview"]);
    assert!(counts["rules"].as_u64().unwrap() >= 1, "{}", b["preview"]);
    let log_card = b["preview"]["tables"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "Log")
        .unwrap()
        .clone();
    assert_eq!(log_card["fields"], json!(["Note"]));

    // A draft is its author's; publishing needs a direction.
    let u = app.user("AZ-00000002").await;
    let path = format!("/market/builds/{}", id(&b));
    assert_eq!(u.get(&path).await.status, 404);
    assert_eq!(
        admin
            .post(&format!("{path}/publish"), json!({}))
            .await
            .code(),
        "no_category"
    );
    let edu = direction(&admin, "education").await;
    admin
        .patch(
            &path,
            json!({ "category": edu, "description": { "ru": "Заявки и оплаты" } }),
        )
        .await
        .ok();
    let p = admin.post(&format!("{path}/publish"), json!({})).await.ok();
    assert_eq!(
        (p["status"].as_str(), p["version"].as_i64()),
        (Some("published"), Some(1))
    );
    assert_eq!(admin.get(&path).await.ok()["draft_is_new"], false);

    // Anyone finds it, by direction, kind and words.
    let found = |q: String| {
        let u = &u;
        async move { ids(&u.get(&format!("/market/builds?{q}")).await.ok()) }
    };
    let word = format!("q={}", crate::testkit::enc("оплаты"));
    assert_eq!(found(word.clone()).await, [id(&b)]);
    assert_eq!(found(format!("category={edu}")).await, [id(&b)]);
    assert!(found("kind=space".into()).await.is_empty());
    assert!(found("q=nothing-like-it".into()).await.is_empty());
    assert_eq!(
        u.get("/market/builds?kind=set").await.code(),
        "invalid_query"
    );

    // Into the collection, then into a workspace of one's own.
    let mine = u
        .put(&format!("/market/collection/{}", id(&b)), json!({}))
        .await
        .ok();
    assert_eq!(mine[0]["collected"], true);
    let target = workspace(&u, "Mine").await;
    let other = u
        .post(
            &format!("/workspaces/{target}/sections"),
            json!({ "name": "First" }),
        )
        .await
        .ok();
    let done = u
        .post(&format!("{path}/install"), json!({ "workspace": target }))
        .await;
    assert_eq!(done.status, 201, "{}", done.body);
    let new_sec = done.body["section"].as_str().unwrap().to_string();
    let secs = items(&u.get(&format!("/workspaces/{target}/sections")).await.ok());
    assert_eq!(secs.len(), 2);
    let installed = secs.iter().find(|s| s["id"] == new_sec).unwrap();
    assert_eq!(installed["name"], "Заявки");
    assert_eq!(installed["position"], 1, "after the sections there");
    assert_eq!(
        secs.iter().find(|s| s["id"] == id(&other)).unwrap()["position"],
        0
    );

    let colls: Vec<Json> = items(
        &u.get(&format!("/workspaces/{target}/collections"))
            .await
            .ok(),
    )
    .into_iter()
    .filter(|c| c["section_id"] == new_sec)
    .collect();
    assert_eq!(colls.len(), 3);
    let log2 = colls.iter().find(|c| c["name"] == "Log").unwrap();
    assert_ne!(id(log2), id(&log));
    assert_eq!(
        log2["schema"].as_str().unwrap(),
        format!("own.t{}", id(log2).replace('-', "")),
        "an own table of its own"
    );
    let recs = super::transfer::records(&u, &target, &id(log2)).await;
    assert!(recs.is_empty(), "no records come with a build");
    let pages = items(
        &u.get(&format!("/workspaces/{target}/sections/{new_sec}/pages"))
            .await
            .ok(),
    );
    let log_page = pages.iter().find(|p| p["name"] == "Log").unwrap().clone();
    assert_eq!(log_page["blocks"][0]["collection"], id(log2).as_str());
    let r = u
        .post(
            &format!("/workspaces/{target}/collections/{}/records", id(log2)),
            json!({ "fields": { "f1": "mine" } }),
        )
        .await;
    assert_eq!(r.status, 201, "the installed table works: {}", r.body);
    let rules = items(&u.get(&format!("/workspaces/{target}/rules")).await.ok());
    assert!(!rules.is_empty(), "rules come too");
    let journal = items(&u.get(&format!("/workspaces/{target}/changes")).await.ok());
    let entry = journal
        .iter()
        .find(|e| e["entity_id"] == new_sec)
        .cloned()
        .unwrap_or_default();
    assert_eq!(
        entry["meta"]["installed_from"]["build"],
        id(&b).as_str(),
        "{journal:?}"
    );
    let card = u.get(&path).await.ok();
    assert_eq!(card["installs"], 1);

    // A new version from the source; hidden, it leaves the marketplace.
    field(
        &admin,
        &ws,
        &log,
        json!({ "type": "core.integer", "title": "Hours" }),
    )
    .await;
    let again = admin
        .put(
            &format!("{path}/content"),
            json!({ "from": { "workspace": ws, "section": sec } }),
        )
        .await
        .ok();
    assert_eq!(
        again["version"], 1,
        "the draft changes, not the published version"
    );
    let wrong = admin
        .put(
            &format!("{path}/content"),
            json!({ "from": { "workspace": ws } }),
        )
        .await;
    assert_eq!(wrong.code(), "kind_differs");
    assert_eq!(admin.get(&path).await.ok()["draft_is_new"], true);
    admin.post(&format!("{path}/publish"), json!({})).await.ok();
    let full = admin.get(&path).await.ok();
    assert_eq!(full["versions"].as_array().unwrap().len(), 2);
    assert_eq!(full["draft_is_new"], false);
    admin.post(&format!("{path}/hide"), json!({})).await.ok();
    assert!(found(word.clone()).await.is_empty());
    assert_eq!(u.get(&path).await.status, 404);
    assert_eq!(
        u.post(&format!("{path}/install"), json!({ "workspace": target }))
            .await
            .status,
        404
    );
    admin.post(&format!("{path}/show"), json!({})).await.ok();
    assert_eq!(found(word.clone()).await, [id(&b)]);

    // Deleted: out of every list and collection; what was installed stays.
    let other_admin_ws = admin.delete(&path, json!({})).await.ok();
    assert_eq!(other_admin_ws["deleted"], id(&b).as_str());
    assert!(u
        .get("/market/collection")
        .await
        .ok()
        .as_array()
        .unwrap()
        .is_empty());
    assert_eq!(
        items(&u.get(&format!("/workspaces/{target}/sections")).await.ok()).len(),
        2
    );
}
