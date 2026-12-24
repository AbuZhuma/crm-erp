//! Metrics and widget blocks through the API (docs/023): exact sums by currency and
//! period, only the records and fields the member reads, a widget's targets, goals and
//! range on a page of the dashboard.

use serde_json::{json, Value as Json};

use super::rights::{id, EDITOR};
use super::rules::{setup, Setup};
use crate::testkit::{Client, TestApp};

async fn payment(
    c: &Client<'_>,
    s: &Setup,
    request: &str,
    amount: &str,
    currency: &str,
    day: &str,
) -> Json {
    c.post(
        &format!("/workspaces/{}/collections/{}/records", s.ws, s.payments),
        json!({ "fields": { "request": request, "amount": { "amount": amount, "currency": currency }, "paid_on": day } }),
    )
    .await
    .ok()
}

fn values(series: &Json) -> Vec<String> {
    series["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["v"].as_str().unwrap_or("-").to_string())
        .collect()
}

#[tokio::test]
async fn sums_are_exact_by_currency_and_month() {
    let app = TestApp::new("metric-sums").await;
    let a = app.user("AZ-00000001").await;
    let s = setup(&a).await;
    let ws = &s.ws;
    let req = a
        .post(
            &format!("/workspaces/{ws}/collections/{}/records", s.requests),
            json!({ "fields": { "title": "Desk" } }),
        )
        .await
        .ok();
    let r = id(&req);
    payment(&a, &s, &r, "100.50", "KGS", "2026-11-05").await;
    payment(&a, &s, &r, "0.25", "KGS", "2026-11-30").await;
    payment(&a, &s, &r, "10", "USD", "2026-12-01").await;
    let last = payment(&a, &s, &r, "1", "KGS", "2026-12-31").await;
    let url = format!("/workspaces/{ws}/collections/{}/metrics/dashboard.payments_by_month?from=2026-11-01&to=2026-12-31", s.payments);
    let m = a.get(&url).await.ok();
    assert_eq!(
        (m["unit"].as_str(), m["period"].as_str()),
        (Some("money"), Some("month")),
        "{m}"
    );
    assert_eq!(m["series"][0]["currency"], "KGS");
    assert_eq!(m["series"][0]["points"][0]["x"], "2026-11-01");
    assert_eq!(values(&m["series"][0]), ["100.75", "1.00"]);
    assert_eq!(m["series"][1]["currency"], "USD");
    assert_eq!(values(&m["series"][1]), ["0.00", "10.00"]);

    // The same question again is answered the same; a change is counted at once.
    assert_eq!(a.get(&url).await.ok(), m);
    a.delete(
        &format!("/workspaces/{ws}/records/{}", id(&last)),
        json!({ "revision": last["revision"] }),
    )
    .await
    .ok();
    let m = a.get(&url).await.ok();
    assert_eq!(values(&m["series"][0]), ["100.75", "0.00"]);

    // An own period; a range too long; a table the metric does not fit.
    let weeks = a.get(&format!("{}&period=week", url)).await.ok();
    assert_eq!(
        weeks["series"][0]["points"].as_array().unwrap().len(),
        10,
        "{weeks}"
    );
    // Decades by days are more points than an answer holds: shown by longer periods.
    let long = a
        .get(&format!("/workspaces/{ws}/collections/{}/metrics/dashboard.payments_by_month?from=1990-01-01&to=2026-12-31&period=day", s.payments))
        .await
        .ok();
    assert_ne!(long["period"], "day", "{long}");
    let r = a
        .get(&format!("/workspaces/{ws}/collections/{}/metrics/dashboard.payments_by_month?from=2026-12-31&to=2026-01-01", s.payments))
        .await;
    assert_eq!(r.code(), "invalid_range");
    let r = a
        .get(&format!(
            "/workspaces/{ws}/collections/{}/metrics/dashboard.payments_by_month",
            s.requests
        ))
        .await;
    assert_eq!(r.code(), "metric_does_not_fit");

    // By the options of a choice field, in their order, empty ones too.
    let states = a
        .get(&format!(
            "/workspaces/{ws}/collections/{}/metrics/dashboard.request_states",
            s.requests
        ))
        .await
        .ok();
    assert_eq!(
        states["series"][0]["points"][0],
        json!({ "x": "draft", "v": "1" }),
        "{states}"
    );
    assert_eq!(
        values(&states["series"][0])
            .iter()
            .filter(|v| *v == "0")
            .count(),
        5
    );
}

#[tokio::test]
async fn a_member_counts_only_what_they_read() {
    let app = TestApp::new("metric-rights").await;
    let a = app.user("AZ-00000001").await;
    let s = setup(&a).await;
    let ws = &s.ws;
    let (b, b_id) = app.join(&a, ws, "AZ-00000002", &[EDITOR], &[]).await;
    let new = |title: &'static str| json!({ "fields": { "title": title } });
    let records = format!("/workspaces/{ws}/collections/{}/records", s.requests);
    a.post(&records, new("Owner's 1")).await.ok();
    a.post(&records, new("Owner's 2")).await.ok();
    b.post(&records, new("Mine")).await.ok();
    let url = format!(
        "/workspaces/{ws}/collections/{}/metrics/dashboard.requests_total",
        s.requests
    );
    let total = |m: &Json| {
        m["series"][0]["points"][0]["v"]
            .as_str()
            .unwrap()
            .to_string()
    };
    assert_eq!(total(&a.get(&url).await.ok()), "3");
    assert_eq!(
        total(&b.get(&url).await.ok()),
        "1",
        "an editor sees only their own"
    );

    // A field the metric reads, hidden from the member: no metric at all.
    a.post(
        &format!("/workspaces/{ws}/grants"),
        json!({ "subject": format!("member:{b_id}"), "permission": "field.read", "scope": format!("field:{}:status", s.requests), "effect": "deny" }),
    )
    .await
    .ok();
    let r = b.get(&url).await;
    assert_eq!(
        (r.status.as_u16(), r.code()),
        (403, "no_permission"),
        "{}",
        r.body
    );
}

#[tokio::test]
async fn widget_blocks_on_a_dashboard_page() {
    let app = TestApp::new("metric-widgets").await;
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
    assert_eq!(made["collections"], json!([]), "{made}");
    let page = &made["pages"][0];
    let url = format!("/workspaces/{ws}/pages/{}", id(page));
    let req = a
        .post(
            &format!("/workspaces/{ws}/collections/{}/records", s.requests),
            json!({ "fields": { "title": "Desk" } }),
        )
        .await
        .ok();
    payment(&a, &s, &id(&req), "7", "KGS", "2026-12-02").await;

    let chart = json!({ "widget": "dashboard.paid_by_month", "targets": { "payments": s.payments }, "width": 2, "lines": ["1000"], "from": "2026-11-01", "to": "2026-12-31" });
    let mut rev = page["revision"].clone();
    let mut save = async |blocks: Json| {
        let r = a
            .patch(&url, json!({ "revision": rev, "blocks": blocks }))
            .await;
        if r.status == 200 {
            rev = r.body["revision"].clone();
        }
        r
    };
    for (bad, code) in [
        (json!({ "width": 9 }), "invalid_block"),
        (
            json!({ "targets": { "payments": s.requests } }),
            "target_does_not_fit",
        ),
        (json!({ "targets": {} }), "targets_mismatch"),
        (json!({ "lines": ["1", "2"] }), "invalid_block"),
        (json!({ "lines": ["lots"] }), "invalid_block"),
        (json!({ "from": "2026-13-01" }), "invalid_block"),
        (
            json!({ "field": { "date": "paid_on", "op": "count" } }),
            "invalid_block",
        ),
    ] {
        let mut block = chart.clone();
        block
            .as_object_mut()
            .unwrap()
            .extend(bad.as_object().unwrap().clone());
        let r = save(json!([block])).await;
        assert_eq!(r.code(), code, "{bad}: {}", r.body);
    }
    let field = |f: &str| json!({ "widget": "core.field_chart", "targets": { "table": s.payments }, "period": "month", "from": "2026-12-01", "to": "2026-12-31", "field": { "field": f, "date": "paid_on", "op": "sum" } });
    let r = save(json!([chart, field("request")])).await;
    assert_eq!(r.code(), "invalid_block", "a reference is not a number");
    let share = json!({ "widget": "dashboard.paid_share", "targets": { "requests": s.requests } });
    save(json!([chart, field("amount"), share])).await.ok();

    let base = format!("/workspaces/{ws}/pages/{}/blocks", id(page));
    let data = async |n: usize| a.get(&format!("{base}/{n}/data")).await;
    let d = data(0).await.ok();
    assert_eq!(d["lines"][0]["value"], "1000", "the block's own goal");
    let points = &d["series"][0]["result"]["series"][0];
    assert_eq!(values(points), ["0.00", "7.00"], "{d}");
    let d = data(1).await.ok();
    assert_eq!(
        values(&d["series"][0]["result"]["series"][0]),
        ["7.00"],
        "{d}"
    );
    let d = data(2).await.ok();
    let v = |n: usize| d["series"][n]["result"]["series"][0]["points"][0]["v"].clone();
    assert_eq!((v(0), v(1)), (json!("0"), json!("1")), "paid of all");
    assert_eq!(data(3).await.code(), "not_found", "no such block");
}
