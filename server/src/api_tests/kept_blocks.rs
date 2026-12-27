//! Blocks that keep what they show (docs/070): a ready widget placed on a page is copied
//! into its block with its metrics and counts the same; a widget made through the API
//! is checked against the tables it counts; blocks of before still work by reference.

use serde_json::{json, Value as Json};

use super::own_tables::{field, start, table};
use super::rights::id;
use super::rules::setup;
use crate::testkit::TestApp;

fn values(d: &Json) -> Vec<String> {
    d["series"][0]["result"]["series"][0]["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["v"].as_str().unwrap_or("-").to_string())
        .collect()
}

#[tokio::test]
async fn a_ready_widget_is_copied_and_counts_the_same() {
    let app = TestApp::new("kept-copy").await;
    let a = app.user("AZ-00000001").await;
    let s = setup(&a).await;
    let ws = &s.ws;
    let made = a
        .post(
            &format!("/workspaces/{ws}/sections/from-template"),
            json!({ "template": "dashboard.panel" }),
        )
        .await
        .ok();
    let page = &made["pages"][0];
    let req = a
        .post(
            &format!("/workspaces/{ws}/collections/{}/records", s.requests),
            json!({ "fields": { "title": "Desk" } }),
        )
        .await
        .ok();
    a.post(
        &format!("/workspaces/{ws}/collections/{}/records", s.payments),
        json!({ "fields": { "request": id(&req), "amount": { "amount": "7", "currency": "KGS" }, "paid_on": "2026-12-02" } }),
    )
    .await
    .ok();

    let chart = json!({ "widget": "dashboard.paid_by_month", "targets": { "payments": s.payments }, "from": "2026-11-01", "to": "2026-12-31" });
    let url = format!("/workspaces/{ws}/pages/{}", id(page));
    let saved = a
        .patch(
            &url,
            json!({ "revision": page["revision"], "blocks": [chart] }),
        )
        .await
        .ok();
    let block = &saved["blocks"][0];
    assert_eq!(block.get("widget"), None, "{block}");
    assert_eq!(block["def"]["kind"], "core.chart");
    assert_eq!(block["def"]["lines"][0]["value"], "50000");
    assert_eq!(
        block["def"]["metrics"][0]["id"], "dashboard.payments_by_month",
        "a copied metric keeps its ID, so goals find it"
    );
    assert_eq!(block["def"]["metrics"][0]["value"]["field"], "amount");
    let data = a.get(&format!("{url}/blocks/0/data")).await.ok();
    assert_eq!(values(&data), ["0.00", "7.00"], "{data}");
    assert_eq!(data["series"][0]["metric"], "dashboard.payments_by_month");

    // A page saved before: its block names the widget, and keeps naming it while it stays.
    let page_id = id(page);
    let old: crate::views::PageBlock = serde_json::from_value(chart.clone()).unwrap();
    app.state
        .db
        .write(move |tx| crate::db::pages::update(tx, &page_id, "Old", &[old]))
        .await
        .unwrap();
    let before = a.get(&url).await.ok();
    assert_eq!(before["blocks"][0]["widget"], "dashboard.paid_by_month");
    let data = a.get(&format!("{url}/blocks/0/data")).await.ok();
    assert_eq!(values(&data), ["0.00", "7.00"], "{data}");
    let kept = a
        .patch(
            &url,
            json!({ "revision": before["revision"], "blocks": before["blocks"], "name": "Renamed" }),
        )
        .await
        .ok();
    assert_eq!(kept["blocks"][0]["widget"], "dashboard.paid_by_month");
}

#[tokio::test]
async fn a_widget_made_through_the_api_counts_an_own_table() {
    let app = TestApp::new("kept-own").await;
    let (u, ws, sec) = start(&app).await;
    let runs = table(&u, &ws, &sec, "Runs").await;
    field(
        &u,
        &ws,
        &runs,
        json!({ "type": "core.decimal", "title": "Km", "scale": 1 }),
    )
    .await;
    field(
        &u,
        &ws,
        &runs,
        json!({ "type": "core.date", "title": "Day" }),
    )
    .await;
    let coll = id(&runs);
    for (km, day) in [("5", "2026-12-01"), ("7.5", "2026-12-02")] {
        u.post(
            &format!("/workspaces/{ws}/collections/{coll}/records"),
            json!({ "fields": { "f1": km, "f2": day } }),
        )
        .await
        .ok();
    }
    let def = json!({
        "kind": "core.number",
        "title": { "ru": "Километры", "en": "Kilometres" },
        "targets": [{ "key": "runs", "requires": "*" }],
        "series": [{ "metric": "km", "target": "runs" }],
        "metrics": [{ "id": "km", "title": { "ru": "Км", "en": "Km" }, "value": { "op": "sum", "field": "f1" } }]
    });
    let block = |def: Json| json!({ "def": def, "targets": { "runs": coll } });
    let pages = format!("/workspaces/{ws}/sections/{sec}/pages");

    // What the kept widget reads is checked against the table it is bound to.
    let with = |path: &str, value: Json| {
        let mut d = def.clone();
        let mut at = &mut d;
        let parts: Vec<&str> = path.split('.').collect();
        for p in &parts[..parts.len() - 1] {
            at = match p.parse::<usize>() {
                Ok(n) => &mut at[n],
                Err(_) => &mut at[*p],
            };
        }
        at[parts[parts.len() - 1]] = value;
        d
    };
    for (bad, why) in [
        (with("kind", json!("core.pie")), "unknown kind"),
        (with("metrics.0.value.field", json!("f9")), "no field"),
        (with("metrics.0.value.field", json!("f2")), "not a number"),
        (with("series.0.metric", json!("gone")), "not in a series"),
        (with("title.ru", json!(" ")), "both languages"),
    ] {
        let r = u
            .post(&pages, json!({ "name": "P", "blocks": [block(bad)] }))
            .await;
        assert_eq!(r.code(), "invalid_block", "{why}: {}", r.body);
        assert!(
            r.body["message"].as_str().unwrap().contains(why),
            "{why}: {}",
            r.body
        );
    }
    let both = json!({ "widget": "core.field_number", "def": def, "targets": { "runs": coll } });
    let r = u
        .post(&pages, json!({ "name": "P", "blocks": [both] }))
        .await;
    assert_eq!(r.code(), "invalid_block", "{}", r.body);

    let page = u
        .post(
            &pages,
            json!({ "name": "Runs", "blocks": [block(def.clone())] }),
        )
        .await
        .ok();
    assert_eq!(page["blocks"][0]["def"]["metrics"][0]["id"], "km");
    let data = u
        .get(&format!(
            "/workspaces/{ws}/pages/{}/blocks/0/data?range=all",
            id(&page)
        ))
        .await
        .ok();
    assert_eq!(
        data["series"][0]["result"]["series"][0]["points"][0]["v"], "12.5",
        "{data}"
    );

    // A field the kept metric reads is not removed unseen.
    let now = u
        .get(&format!("/workspaces/{ws}/collections/{coll}"))
        .await
        .ok();
    let r = u
        .delete(
            &format!("/workspaces/{ws}/collections/{coll}/fields/f1"),
            json!({ "revision": now["revision"] }),
        )
        .await;
    assert_eq!(r.code(), "field_in_use", "{}", r.body);
}
