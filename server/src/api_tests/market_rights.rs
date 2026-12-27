//! Rights in the marketplace (docs/072) live at the level of the platform; and a section
//! that names another section cannot be taken into a build.

use serde_json::json;

use super::market::{both, workspace};
use super::own_tables::{field, id, table};
use crate::testkit::{TestApp, MARKET_ADMIN};

#[tokio::test]
async fn rights_live_at_the_level_of_the_platform() {
    let app = TestApp::new("market-rights").await;
    let admin = app.user(MARKET_ADMIN).await;
    let u = app.user("AZ-00000001").await;
    assert_eq!(
        admin.get("/market/me").await.ok(),
        json!({ "admin": true, "publisher": true })
    );
    assert_eq!(
        u.get("/market/me").await.ok(),
        json!({ "admin": false, "publisher": false })
    );

    let ws = workspace(&u, "Mine").await;
    let made = u
        .post(
            "/market/builds",
            json!({ "from": { "workspace": ws }, "title": both("Mine") }),
        )
        .await;
    assert_eq!(made.code(), "not_publisher");
    let grant = u.put("/market/publishers/AZ-00000001", json!({})).await;
    assert_eq!(grant.code(), "not_market_admin");
    let unknown = admin.put("/market/publishers/AZ-00000099", json!({})).await;
    assert_eq!(unknown.status, 404, "an account that never signed in");
    let list = admin
        .put("/market/publishers/az-00000001", json!({}))
        .await
        .ok();
    assert_eq!(list[0]["user_id"], "AZ-00000001");
    assert_eq!(u.get("/market/me").await.ok()["publisher"], true);
    let made = u
        .post(
            "/market/builds",
            json!({ "from": { "workspace": ws }, "title": both("Mine") }),
        )
        .await;
    assert_eq!(made.status, 201, "{}", made.body);
    assert_eq!(made.body["kind"], "space");
    assert_eq!(made.body["status"], "draft");

    // Directions: four from the start; only an administrator keeps them.
    let list = u.get("/market/categories").await.ok();
    let slugs: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["slug"].as_str().unwrap())
        .collect();
    assert_eq!(slugs, ["education", "finance", "work", "personal"]);
    let new = json!({ "slug": "health", "title": { "ru": "Здоровье", "en": "Health" } });
    assert_eq!(
        u.post("/market/categories", new.clone()).await.code(),
        "not_market_admin"
    );
    let health = admin.post("/market/categories", new.clone()).await.ok();
    assert_eq!(health["position"], 4);
    assert_eq!(
        admin.post("/market/categories", new).await.code(),
        "slug_taken"
    );
    let path = format!("/market/categories/{}", id(&health));
    admin.patch(&path, json!({ "archived": true })).await.ok();
    assert_eq!(
        u.get("/market/categories")
            .await
            .ok()
            .as_array()
            .unwrap()
            .len(),
        4
    );
    assert_eq!(
        admin
            .get("/market/categories")
            .await
            .ok()
            .as_array()
            .unwrap()
            .len(),
        5,
        "an administrator sees the archived one"
    );

    // Taking the right back closes making builds; a token that only reads changes nothing.
    admin
        .delete("/market/publishers/AZ-00000001", json!({}))
        .await
        .ok();
    assert_eq!(u.get("/market/me").await.ok()["publisher"], false);
    let b = format!("/market/builds/{}", id(&made.body));
    assert_eq!(
        u.patch(&b, json!({ "title": both("X") })).await.code(),
        "not_publisher"
    );
}

#[tokio::test]
async fn a_section_that_names_another_one_is_not_taken() {
    let app = TestApp::new("market-outside").await;
    let admin = app.user(MARKET_ADMIN).await;
    let ws = workspace(&admin, "W").await;
    let mk = |name: &'static str| {
        let admin = &admin;
        let ws = ws.clone();
        async move {
            id(&admin
                .post(
                    &format!("/workspaces/{ws}/sections"),
                    json!({ "name": name }),
                )
                .await
                .ok())
        }
    };
    let (a, b) = (mk("A").await, mk("B").await);
    let far = table(&admin, &ws, &b, "Far").await;
    field(
        &admin,
        &ws,
        &far,
        json!({ "type": "core.integer", "title": "N" }),
    )
    .await;
    let near = table(&admin, &ws, &a, "Near").await;
    field(
        &admin,
        &ws,
        &near,
        json!({ "type": "core.ref", "title": "Far one", "target": far["schema"] }),
    )
    .await;
    let r = admin
        .post(
            "/market/builds",
            json!({ "from": { "workspace": ws, "section": a }, "title": both("A") }),
        )
        .await;
    assert_eq!(r.code(), "names_outside", "{}", r.body);
    let p = &r.body["details"]["problems"][0];
    assert_eq!(
        (p["name"].as_str(), p["names"].as_str()),
        (Some("Near"), Some("Far"))
    );
    let whole = admin
        .post(
            "/market/builds",
            json!({ "from": { "workspace": ws, "section": b }, "title": both("B") }),
        )
        .await;
    assert_eq!(whole.status, 201, "B names nothing outside: {}", whole.body);
}
