//! Installing builds of the other kinds (docs/072): a whole space as a new workspace,
//! and blocks onto a page, each table they read replaced by one the installer picks.

use serde_json::{json, Value as Json};

use super::market::{published, workspace};
use super::own_tables::{field, id, table};
use super::transfer::{items, records};
use crate::testkit::{TestApp, MARKET_ADMIN};

#[tokio::test]
async fn a_space_becomes_a_new_workspace_without_records() {
    let app = TestApp::new("market-space").await;
    let admin = app.user(MARKET_ADMIN).await;
    let ws = workspace(&admin, "Study").await;
    admin
        .post(
            &format!("/workspaces/{ws}/template"),
            json!({ "template": "study.prep" }),
        )
        .await
        .ok();
    let first = id(&items(&admin.get(&format!("/workspaces/{ws}/sections")).await.ok())[1]);
    let extra = table(&admin, &ws, &first, "Extra").await;
    field(
        &admin,
        &ws,
        &extra,
        json!({ "type": "core.text", "title": "Note" }),
    )
    .await;
    admin
        .post(
            &format!("/workspaces/{ws}/collections/{}/records", id(&extra)),
            json!({ "fields": { "f1": "stays home" } }),
        )
        .await
        .ok();
    let source = items(
        &admin
            .get(&format!("/workspaces/{ws}/collections"))
            .await
            .ok(),
    );
    let b = published(&admin, json!({ "workspace": ws }), "Учёба").await;
    assert_eq!(b["kind"], "space");
    assert_eq!(b["preview"]["counts"]["sections"], 10, "{}", b["preview"]);

    let u = app.user("AZ-00000002").await;
    let done = u
        .post(
            &format!("/market/builds/{}/install", id(&b)),
            json!({ "name": "Мой план" }),
        )
        .await;
    assert_eq!(done.status, 201, "{}", done.body);
    let new = done.body["workspace"].as_str().unwrap().to_string();
    assert_ne!(new, ws);
    let w = u.get(&format!("/workspaces/{new}")).await.ok();
    assert_eq!(w["name"], "Мой план");
    assert_eq!(
        items(&u.get(&format!("/workspaces/{new}/sections")).await.ok()).len(),
        10
    );
    let colls = items(&u.get(&format!("/workspaces/{new}/collections")).await.ok());
    assert_eq!(colls.len(), source.len());
    for c in &colls {
        assert!(records(&u, &new, &id(c)).await.is_empty(), "{}", c["name"]);
    }
    let mut pages = 0;
    for s in items(&u.get(&format!("/workspaces/{new}/sections")).await.ok()) {
        pages += items(
            &u.get(&format!("/workspaces/{new}/sections/{}/pages", id(&s)))
                .await
                .ok(),
        )
        .len();
    }
    assert_eq!(
        pages as u64,
        b["preview"]["counts"]["pages"].as_u64().unwrap()
    );
    let journal = items(&u.get(&format!("/workspaces/{new}/changes")).await.ok());
    assert_eq!(
        journal[0]["meta"]["installed_from"]["title"]["ru"], "Учёба",
        "{:?}",
        journal[0]
    );
}

#[tokio::test]
async fn blocks_go_onto_a_page_with_the_tables_picked() {
    let app = TestApp::new("market-blocks").await;
    let admin = app.user(MARKET_ADMIN).await;
    let ws = workspace(&admin, "W").await;
    let sec = id(&admin
        .post(
            &format!("/workspaces/{ws}/sections"),
            json!({ "name": "S" }),
        )
        .await
        .ok());
    let posts = table(&admin, &ws, &sec, "Posts").await;
    field(
        &admin,
        &ws,
        &posts,
        json!({ "type": "core.text", "title": "Text" }),
    )
    .await;
    field(
        &admin,
        &ws,
        &posts,
        json!({ "type": "core.date", "title": "Sent" }),
    )
    .await;
    let form = admin
        .post(
            &format!("/workspaces/{ws}/collections/{}/forms", id(&posts)),
            json!({ "name": "Quick", "groups": [{ "title": "Post", "fields": ["f1"] }] }),
        )
        .await
        .ok();
    let blocks = json!([
        { "view": "core.any_form", "collection": id(&posts), "form": form["id"] },
        { "view": "core.any_table", "collection": id(&posts), "columns": ["f1", "f2"] },
        { "widget": "core.field_chart", "targets": { "table": id(&posts) }, "period": "week",
          "field": { "date": "f2", "op": "count" } },
    ]);
    let page = admin
        .post(
            &format!("/workspaces/{ws}/sections/{sec}/pages"),
            json!({ "name": "Posts", "blocks": blocks }),
        )
        .await
        .ok();
    let b = published(
        &admin,
        json!({ "workspace": ws, "page": id(&page), "blocks": [0, 1, 2] }),
        "Посты",
    )
    .await;
    assert_eq!(b["kind"], "blocks");
    assert_eq!(b["preview"]["counts"], json!({ "blocks": 3, "tables": 1 }));

    // The installer's tables: one fits, one lacks a field, one is in another section.
    let u = app.user("AZ-00000002").await;
    let mine = workspace(&u, "Mine").await;
    let mk = |name: &'static str| {
        let (u, mine) = (&u, mine.clone());
        async move {
            id(&u
                .post(
                    &format!("/workspaces/{mine}/sections"),
                    json!({ "name": name }),
                )
                .await
                .ok())
        }
    };
    let (here, there) = (mk("Here").await, mk("There").await);
    let fits = table(&u, &mine, &here, "Fits").await;
    field(
        &u,
        &mine,
        &fits,
        json!({ "type": "core.text", "title": "Words" }),
    )
    .await;
    field(
        &u,
        &mine,
        &fits,
        json!({ "type": "core.date", "title": "Day" }),
    )
    .await;
    let short = table(&u, &mine, &here, "Short").await;
    field(
        &u,
        &mine,
        &short,
        json!({ "type": "core.text", "title": "Words" }),
    )
    .await;
    let far = table(&u, &mine, &there, "Far").await;
    field(
        &u,
        &mine,
        &far,
        json!({ "type": "core.text", "title": "Words" }),
    )
    .await;
    field(
        &u,
        &mine,
        &far,
        json!({ "type": "core.date", "title": "Day" }),
    )
    .await;
    let target = u
        .post(
            &format!("/workspaces/{mine}/sections/{here}/pages"),
            json!({ "name": "Board", "blocks": [] }),
        )
        .await
        .ok();

    let path = format!("/market/builds/{}", id(&b));
    let fit = u
        .get(&format!("{path}/fit?workspace={mine}&page={}", id(&target)))
        .await
        .ok();
    let slot = &fit[0];
    assert_eq!(slot["collection"], id(&posts).as_str());
    assert_eq!(slot["in_section"], true);
    assert_eq!(slot["fields"].as_array().unwrap().len(), 2);
    let names: Vec<&str> = slot["tables"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Fits"]);

    let install = |targets: Json| {
        let (u, path, mine, page) = (&u, path.clone(), mine.clone(), id(&target));
        async move {
            u.post(
                &format!("{path}/install"),
                json!({ "workspace": mine, "page": page, "targets": targets }),
            )
            .await
        }
    };
    assert_eq!(install(json!({})).await.code(), "target_missing");
    let short_one = install(json!({ id(&posts): id(&short) })).await;
    assert_eq!(short_one.status, 422, "{}", short_one.body);
    let done = install(json!({ id(&posts): id(&fits) })).await;
    assert_eq!(done.status, 201, "{}", done.body);
    let p = u
        .get(&format!("/workspaces/{mine}/pages/{}", id(&target)))
        .await
        .ok();
    let got = p["blocks"].as_array().unwrap();
    assert_eq!(got.len(), 3);
    assert_eq!(got[0]["collection"], id(&fits).as_str());
    assert_eq!(
        got[0]["groups"][0]["fields"],
        json!(["f1"]),
        "the form comes inside the block"
    );
    assert!(got[0].get("form").is_none());
    assert_eq!(got[2]["targets"]["table"], id(&fits).as_str());
    let data = u
        .get(&format!(
            "/workspaces/{mine}/pages/{}/blocks/2/data",
            id(&target)
        ))
        .await;
    assert_eq!(
        data.status, 200,
        "the widget counts the new table: {}",
        data.body
    );
}
