//! The interface (docs/015): its pages, the files its scripts load, and what it reads
//! besides the plain API (the caller's own rights).

use axum::http::{header, Method, StatusCode};
use serde_json::json;

use super::rights::{id, VIEWER};
use crate::testkit::{Resp, TestApp};
use crate::ASSET_VERSION;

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
async fn home_lists_and_makes_workspaces() {
    let app = TestApp::new("ui-home").await;
    let a = app.user("AZ-00000001").await;
    let empty = a.page(Method::GET, "/").await;
    assert_eq!(empty.status, StatusCode::OK);
    assert!(html(&empty).contains("action=\"/workspaces/new\""));

    let made = a
        .form("/workspaces/new", "name=%D0%A1%D0%BA%D0%BB%D0%B0%D0%B4")
        .await;
    assert_eq!(made.status, StatusCode::SEE_OTHER);
    let ws = location(&made)
        .strip_prefix("/w/")
        .expect("goes to the workspace")
        .to_string();
    assert!(html(&a.page(Method::GET, "/").await).contains(&format!("href=\"/w/{ws}\"")));
    assert_eq!(
        a.get(&format!("/workspaces/{ws}")).await.ok()["name"],
        "Склад"
    );

    // A refusal comes back as the same page with the reason, the name kept.
    let blank = a.form("/workspaces/new", "name=+++").await;
    assert_eq!(blank.status, StatusCode::OK);
    assert!(html(&blank).contains("message-error"), "{}", html(&blank));
}

#[tokio::test]
async fn workspace_page_carries_the_first_screen() {
    let app = TestApp::new("ui-workspace").await;
    let a = app.user("AZ-00000001").await;
    let (ws, sec, coll) = a.notes(&["notes.welcome"]).await;

    let page = a.page(Method::GET, &format!("/w/{ws}/s/{sec}")).await;
    assert_eq!(page.status, StatusCode::OK);
    let text = html(&page);
    assert!(text.contains("id=\"boot\""));
    assert!(
        text.contains(&format!("\"first\":{{\"collection\":\"{coll}\"")),
        "the first page of records is in the HTML"
    );
    assert!(text.contains(&format!("/static/{ASSET_VERSION}/js/app.js")));
    // Any address under the workspace is the same page: the script draws the screen.
    assert_eq!(
        a.page(Method::GET, &format!("/w/{ws}/trash")).await.status,
        StatusCode::OK
    );

    // Someone else's workspace does not exist for this user.
    let b = app.user("AZ-00000002").await;
    assert_eq!(
        b.page(Method::GET, &format!("/w/{ws}")).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        app.client(crate::testkit::Auth::None)
            .page(Method::GET, &format!("/w/{ws}"))
            .await
            .status,
        StatusCode::SEE_OTHER
    );
}

#[tokio::test]
async fn script_files_are_cached_for_good() {
    let app = TestApp::new("ui-assets").await;
    let a = app.user("AZ-00000001").await;
    let strings = a
        .page(Method::GET, &format!("/ui/{ASSET_VERSION}/strings/ru"))
        .await;
    assert_eq!(strings.status, StatusCode::OK);
    assert_eq!(strings.body["save"], "Сохранить");
    let cache = strings
        .headers
        .get(header::CACHE_CONTROL)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    assert!(cache.contains("immutable"), "{cache}");
    assert_eq!(
        a.page(Method::GET, &format!("/ui/{ASSET_VERSION}/strings/de"))
            .await
            .status,
        StatusCode::NOT_FOUND
    );

    let catalog = a
        .page(Method::GET, &format!("/ui/{ASSET_VERSION}/catalog"))
        .await
        .ok();
    let text = catalog["field_types"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == "core.text")
        .unwrap();
    assert!(text["ops"].as_array().unwrap().contains(&json!("contains")));
    assert!(catalog["currencies"]
        .as_array()
        .unwrap()
        .contains(&json!("KGS")));

    assert_eq!(
        a.page(Method::GET, &format!("/static/{ASSET_VERSION}/js/app.js"))
            .await
            .status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn my_rights_follow_roles_and_grants() {
    let app = TestApp::new("ui-mine").await;
    let a = app.user("AZ-00000001").await;
    let (ws, sec, coll) = a.notes(&[]).await;
    let mine = format!("/workspaces/{ws}/access/mine");

    let own = a.get(&mine).await.ok();
    assert_eq!(own["owner"], true);
    let ws_atoms = own["workspace"].as_array().unwrap();
    assert!(
        ws_atoms.contains(&json!("members.invite"))
            && ws_atoms.contains(&json!("section.configure"))
    );
    assert_eq!(
        own["sections"][&sec],
        json!(["section.view", "section.configure", "locks.break"])
    );
    assert_eq!(own["collections"][&coll]["fields"]["title"], "write");
    assert!(own["collections"][&coll]["can"]
        .as_array()
        .unwrap()
        .contains(&json!("records.create")));

    let (b, b_id) = app.join(&a, &ws, "AZ-00000002", &[VIEWER], &[]).await;
    a.post(
        &format!("/workspaces/{ws}/grants"),
        json!({ "subject": format!("member:{b_id}"), "permission": "field.read", "scope": format!("field:{coll}:day"), "effect": "deny" }),
    )
    .await
    .ok();
    let viewer = b.get(&mine).await.ok();
    assert_eq!(
        (&viewer["owner"], &viewer["workspace"]),
        (&json!(false), &json!([]))
    );
    assert_eq!(viewer["member_id"], b_id);
    assert_eq!(viewer["sections"][&sec], json!(["section.view"]));
    let c = &viewer["collections"][&coll];
    assert_eq!(c["can"], json!(["records.read"]));
    assert_eq!(c["fields"]["title"], "read");
    assert!(c["fields"].get("day").is_none(), "{c}");

    // A section the viewer may not see is not listed at all.
    let hidden = a
        .post(
            &format!("/workspaces/{ws}/sections"),
            json!({ "name": "Secret" }),
        )
        .await
        .ok();
    a.post(
        &format!("/workspaces/{ws}/grants"),
        json!({ "subject": format!("member:{b_id}"), "permission": "section.view", "scope": format!("section:{}", id(&hidden)), "effect": "deny" }),
    )
    .await
    .ok();
    let viewer = b.get(&mine).await.ok();
    assert!(viewer["sections"].get(id(&hidden)).is_none());
}

#[tokio::test]
async fn wiki_pages() {
    let app = TestApp::new("ui-wiki").await;
    let a = app.user("AZ-00000001").await;
    let index = a.page(Method::GET, "/wiki").await;
    assert_eq!(index.status, 200);
    let index = html(&index);
    assert!(index.contains("href=\"/wiki/core.text\""));
    // The group list on the left points to each group and counts its details.
    let nav = index
        .split("href=\"#group-rule\"")
        .nth(1)
        .expect("rules in the group list");
    let total: usize = nav
        .split("data-total=\"")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .and_then(|n| n.parse().ok())
        .expect("a count");
    let section = index
        .split("id=\"group-rule\"")
        .nth(1)
        .and_then(|s| s.split("</section>").next())
        .expect("the rules group");
    assert_eq!(total, 5);
    assert_eq!(section.matches("<li title=").count(), total);
    assert!(index.contains("js/wiki-search.js") && index.contains("class=\"input wiki-search\""));
    // Ready-made things are not in the wiki any more (docs/066).
    assert!(!index.contains("/wiki/notes.") && !index.contains("/wiki/core.any_table"));
    let page = a.page(Method::GET, "/wiki/core.task").await;
    assert_eq!(page.status, 200);
    let text = html(&page);
    assert!(
        text.contains("href=\"/wiki/core.timeline\"")
            && text.contains("href=\"/wiki#group-interface\"")
    );
    // The text's own heading is left out; the page shows the title once.
    assert_eq!(text.matches("<h1").count(), 1);
    let atoms = a.page(Method::GET, "/wiki/core.access_atoms").await;
    let atoms = html(&atoms);
    assert!(atoms.contains("Читать записи") && atoms.contains("records.read"));
    for id in [
        "core.cards",
        "core.money",
        "core.rule_value",
        "core.day_plan",
    ] {
        assert_eq!(
            a.page(Method::GET, &format!("/wiki/{id}")).await.status,
            200,
            "{id}"
        );
    }
    for id in [
        "nope.x",
        "core",
        "notes.notes",
        "notes.note",
        "requests.approval",
    ] {
        assert_eq!(
            a.page(Method::GET, &format!("/wiki/{id}")).await.status,
            404,
            "{id}"
        );
    }
    let anon = app.client(crate::testkit::Auth::None);
    assert_eq!(anon.page(Method::GET, "/wiki").await.status, 303);
}

/// «Выйти» closes the CRM session and sends the browser, still with a POST, to abuzhuma
/// to close its session too; abuzhuma brings it back to «signed out» (docs/028).
#[tokio::test]
async fn signing_out_signs_out_of_abuzhuma_too() {
    let app = TestApp::new("ui-sign-out").await;
    let a = app.user("AZ-00000001").await;
    let r = a.page(Method::POST, "/auth/logout").await;
    assert_eq!(r.status, StatusCode::TEMPORARY_REDIRECT);
    let accounts = &app.state.config.accounts_url;
    assert_eq!(
        r.headers[header::LOCATION],
        format!(
            "{accounts}/oauth/logout?client_id=crm&next=http%3A%2F%2Flocalhost%3A8080%2Fauth%2Fsigned-out"
        )
    );
    assert!(r.headers[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .contains("Max-Age=0"));
    assert_eq!(a.get("/me").await.status, 401, "the CRM session is gone");

    let back = app
        .client(crate::testkit::Auth::None)
        .page(Method::GET, "/auth/signed-out")
        .await;
    assert_eq!(back.status, 200);
    assert!(html(&back).contains("логин и пароль"), "{}", html(&back));
}
