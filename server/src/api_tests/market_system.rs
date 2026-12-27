//! Builds of the system (docs/074): an administrator takes the author away for good; and a
//! section build installed under a section of the workspace.

use axum::http::{header, Method, StatusCode};
use serde_json::json;

use super::market::{published, workspace};
use super::own_tables::{field, id, table};
use crate::testkit::{Resp, TestApp, MARKET_ADMIN};

fn html(r: &Resp) -> &str {
    r.body.as_str().unwrap_or_default()
}

fn location(r: &Resp) -> &str {
    r.headers
        .get(header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
}

#[tokio::test]
async fn an_administrator_makes_a_build_the_systems() {
    let app = TestApp::new("market-system").await;
    let admin = app.user(MARKET_ADMIN).await;
    let u = app.user("AZ-00000001").await;
    admin
        .put("/market/publishers/AZ-00000001", json!({}))
        .await
        .ok();
    let ws = workspace(&u, "Mine").await;
    let b = published(&u, json!({ "workspace": ws }), "Mine").await;
    let path = format!("/market/builds/{}", id(&b));
    assert_eq!(
        u.patch(&path, json!({ "system": true })).await.code(),
        "not_market_admin"
    );
    let sys = admin.patch(&path, json!({ "system": true })).await.ok();
    assert_eq!(sys["author_user_id"], json!(null));
    assert_eq!(
        u.patch(&path, json!({ "title": { "ru": "X" } }))
            .await
            .code(),
        "not_author",
        "the author is gone"
    );
    assert_eq!(
        admin.patch(&path, json!({ "system": false })).await.code(),
        "system_stays"
    );
    let listed = u.get("/market/builds?q=Mine").await.ok();
    assert_eq!(listed[0]["author_user_id"], json!(null));
}

#[tokio::test]
async fn a_section_build_goes_under_a_section() {
    let app = TestApp::new("market-under").await;
    let admin = app.user(MARKET_ADMIN).await;
    let src = workspace(&admin, "Source").await;
    let sec = id(&admin
        .post(
            &format!("/workspaces/{src}/sections"),
            json!({ "name": "Guitar" }),
        )
        .await
        .ok());
    let t = table(&admin, &src, &sec, "Practice").await;
    field(
        &admin,
        &src,
        &t,
        json!({ "type": "core.integer", "title": "Minutes" }),
    )
    .await;
    let b = published(
        &admin,
        json!({ "workspace": src, "section": sec }),
        "Guitar",
    )
    .await;
    let install = format!("/market/builds/{}/install", id(&b));

    let u = app.user("AZ-00000002").await;
    let ws = workspace(&u, "Hobby").await;
    let top = id(&u
        .post(
            &format!("/workspaces/{ws}/sections"),
            json!({ "name": "Music" }),
        )
        .await
        .ok());
    let wrong = u
        .post(
            &install,
            json!({ "workspace": ws, "parent": "01a2b000-0000-7000-8000-000000000000" }),
        )
        .await;
    assert_eq!(wrong.code(), "invalid_parent");
    let done = u
        .post(&install, json!({ "workspace": ws, "parent": top }))
        .await;
    assert_eq!(done.status, 201, "{}", done.body);
    let made = done.body["section"].as_str().unwrap().to_string();
    let s = u
        .get(&format!("/workspaces/{ws}/sections/{made}"))
        .await
        .ok();
    assert_eq!(s["parent_id"], json!(top));
    assert_eq!(s["position"], 0);
    let first = u
        .post(
            &install,
            json!({ "workspace": ws, "position": 0, "name": "First" }),
        )
        .await
        .ok();
    let tops = u.get(&format!("/workspaces/{ws}/sections")).await.ok();
    let names: Vec<&str> = tops
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["parent_id"].is_null())
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["First", "Music"], "{first}");
    let colls = u.get(&format!("/workspaces/{ws}/collections")).await.ok();
    assert!(colls
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["name"] == "Practice" && c["section_id"] == json!(made)));
}

#[tokio::test]
async fn home_makes_a_workspace_from_a_space_of_the_collection() {
    let app = TestApp::new("market-home").await;
    let admin = app.user(MARKET_ADMIN).await;
    let src = workspace(&admin, "Source").await;
    admin
        .post(
            &format!("/workspaces/{src}/sections"),
            json!({ "name": "Today" }),
        )
        .await
        .ok();
    let b = published(&admin, json!({ "workspace": src }), "Study space").await;
    let u = app.user("AZ-00000003").await;
    let home = u.page(Method::GET, "/").await;
    assert!(!html(&home).contains("Study space"), "not collected yet");
    assert!(html(&home).contains("href=\"/market?kind=space\""));
    u.put(&format!("/market/collection/{}", id(&b)), json!({}))
        .await
        .ok();
    let home = u.page(Method::GET, "/").await;
    assert!(html(&home).contains("Study space"));
    let made = u
        .form("/workspaces/new", &format!("name=Mine&build={}", id(&b)))
        .await;
    assert_eq!(made.status, StatusCode::SEE_OTHER, "{}", html(&made));
    let ws = location(&made).strip_prefix("/w/").unwrap().to_string();
    assert_eq!(
        u.get(&format!("/workspaces/{ws}")).await.ok()["name"],
        "Mine"
    );
    let sections = u.get(&format!("/workspaces/{ws}/sections")).await.ok();
    assert_eq!(sections[0]["name"], "Today");

    // A workspace installed from a build is deleted for good like any other.
    let gone = u.delete(&format!("/workspaces/{ws}"), json!({})).await;
    assert_eq!(gone.status, 200, "{}", gone.body);
}

#[tokio::test]
async fn a_table_is_offered_for_blocks_only_if_their_widgets_take_it() {
    let app = TestApp::new("market-fit").await;
    let admin = app.user(MARKET_ADMIN).await;
    let ws = workspace(&admin, "Study").await;
    let made = admin
        .post(
            &format!("/workspaces/{ws}/sections/from-template"),
            json!({ "template": "study.direction" }),
        )
        .await
        .ok();
    let page = made["pages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "Аналитика")
        .unwrap()
        .clone();
    let n = page["blocks"].as_array().unwrap().len();
    let b = published(
        &admin,
        json!({ "workspace": ws, "page": id(&page), "blocks": (0..n).collect::<Vec<_>>() }),
        "Analytics",
    )
    .await;

    // An own table with the fields of sessions, but not the schema the widgets need.
    let sec = id(&admin
        .post(
            &format!("/workspaces/{ws}/sections"),
            json!({ "name": "SAT" }),
        )
        .await
        .ok());
    let mut own = table(&admin, &ws, &sec, "Own sessions").await;
    for i in ["core.session", "core.practice"] {
        own = admin
            .post(
                &format!("/workspaces/{ws}/collections/{}/interfaces", id(&own)),
                json!({ "interface": i, "revision": own["revision"] }),
            )
            .await
            .ok();
    }
    let fit = admin
        .get(&format!(
            "/market/builds/{}/fit?workspace={ws}&page={}",
            id(&b),
            id(&page)
        ))
        .await
        .ok();
    let sessions = fit
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["schema"] == "study.session")
        .unwrap();
    let offered: Vec<&str> = sessions["tables"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        offered,
        ["Занятия"],
        "the own table is not offered: saving would refuse it"
    );
}
