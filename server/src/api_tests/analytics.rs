//! The metric engine through the API (docs/027): quarters, weekdays and hours, a second
//! breakdown, a day's average and the best day, the range before, running totals, all
//! the time, goals on a widget, plan and fact of duties, a question of the report
//! builder, and the Analytics section template that holds it.

use axum::http::Method;
use serde_json::{json, Value as Json};

use super::rights::id;
use super::today::{add, prep};
use crate::testkit::{Client, TestApp};

fn values(r: &Json, group: Option<&str>) -> Vec<String> {
    let series = r["series"].as_array().unwrap();
    let s = series
        .iter()
        .find(|s| s["group"].as_str() == group)
        .unwrap_or_else(|| panic!("no series {group:?} in {r}"));
    s["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["v"].as_str().unwrap_or("-").to_string())
        .collect()
}

fn xs(r: &Json) -> Vec<String> {
    r["series"][0]["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["x"].as_str().unwrap_or("-").to_string())
        .collect()
}

async fn metric(c: &Client<'_>, ws: &str, coll: &str, m: &str, q: &str) -> Json {
    c.get(&format!(
        "/workspaces/{ws}/collections/{coll}/metrics/{m}?{q}"
    ))
    .await
    .ok()
}

#[tokio::test]
async fn the_engine_counts_time_every_way() {
    let app = TestApp::new("analytics").await;
    let a = app.user("AZ-00000001").await;
    let s = prep(&a).await;
    let ws = &s.ws;
    let sessions = s.coll("Расписание", "study.session");
    for (start, duration, direction) in [
        ("2026-12-07T10:00:00Z", 3600, "ort"),
        ("2026-12-08T20:00:00Z", 1800, "ielts"),
        ("2026-12-14T09:00:00Z", 7200, "ort"),
        ("2026-12-16T09:30:00Z", 600, "ielts"),
    ] {
        add(
            &a,
            ws,
            &sessions,
            json!({ "start": start, "duration": duration, "direction": direction }),
        )
        .await;
    }
    let two_weeks = "from=2026-12-07&to=2026-12-20";

    // Direction × week.
    let r = metric(&a, ws, &sessions, "study.time_split", two_weeks).await;
    assert_eq!(r["unit"], "duration");
    assert_eq!(values(&r, Some("ort")), ["3600", "7200"]);
    assert_eq!(values(&r, Some("ielts")), ["1800", "600"]);
    assert_eq!(
        r["series"].as_array().unwrap().len(),
        2,
        "no series for SAT"
    );

    // A quarter, then a year.
    let r = metric(
        &a,
        ws,
        &sessions,
        "study.time_split",
        "period=quarter&from=2026-10-01&to=2026-12-31",
    )
    .await;
    assert_eq!(xs(&r), ["2026-10-01"]);
    assert_eq!(values(&r, Some("ort")), ["10800"]);
    let r = metric(
        &a,
        ws,
        &sessions,
        "study.time_daily",
        "period=year&from=2026-01-01&to=2026-12-31",
    )
    .await;
    assert_eq!(values(&r, None), ["13200"]);

    // When: weekdays and hours in the member's zone, Bishkek (UTC+6): Tuesday 20:00
    // UTC is Wednesday 2 at night there.
    let r = metric(&a, ws, &sessions, "study.time_weekday", two_weeks).await;
    assert_eq!(values(&r, None), ["10800", "0", "2400", "0", "0", "0", "0"]);
    let r = metric(&a, ws, &sessions, "study.time_hour", two_weeks).await;
    let hours = values(&r, None);
    assert_eq!(
        (hours[2].as_str(), hours[15].as_str(), hours[16].as_str()),
        ("1800", "7800", "3600")
    );

    // One week, compared with the one before.
    let week = "from=2026-12-14&to=2026-12-20";
    let r = metric(
        &a,
        ws,
        &sessions,
        "study.time_total",
        &format!("{week}&compare=1"),
    )
    .await;
    assert_eq!(values(&r, None), ["7800"]);
    assert_eq!(r["previous"]["from"], "2026-12-07");
    assert_eq!(values(&r["previous"], None), ["5400"]);
    let r = metric(&a, ws, &sessions, "study.time_per_day", week).await;
    assert_eq!(values(&r, None), ["1114"], "7800 s over seven days");
    let r = metric(&a, ws, &sessions, "study.best_day", week).await;
    assert_eq!(values(&r, None), ["7200"]);

    // A running total and all the time.
    let r = metric(
        &a,
        ws,
        &sessions,
        "study.time_daily",
        "from=2026-12-07&to=2026-12-09&transform=cumulative",
    )
    .await;
    assert_eq!(
        values(&r, None),
        ["3600", "3600", "5400"],
        "the 8th at 20 UTC is the 9th"
    );
    assert_eq!(r["transform"], "cumulative");
    // By days from 2020: more than an answer holds, so by weeks.
    let r = metric(
        &a,
        ws,
        &sessions,
        "study.time_daily",
        "from=2020-01-01&to=2026-12-31",
    )
    .await;
    assert_eq!(r["period"], "week");
    let r = metric(&a, ws, &sessions, "study.time_total", "range=all").await;
    assert_eq!(r["from"], "2026-12-07");
    assert_eq!(values(&r, None), ["13200"]);
    let r = metric(&a, ws, &sessions, "study.time_share", two_weeks).await;
    assert_eq!(xs(&r)[..2], ["ort".to_string(), "ielts".to_string()]);
    assert_eq!(
        values(&r, None)[..2],
        ["10800".to_string(), "2400".to_string()]
    );

    // The report builder's own question: count by hour of sessions longer than 20 min.
    let q = a
        .post(
            &format!("/workspaces/{ws}/collections/{sessions}/query"),
            json!({ "op": "count", "date": "start", "part": "weekday", "split": "direction",
                    "where": [{ "field": "duration", "op": "gt", "value": "1200" }], "from": "2026-12-07", "to": "2026-12-20" }),
        )
        .await
        .ok();
    assert_eq!(values(&q, Some("ort"))[0], "2");
    assert_eq!(values(&q, Some("ielts"))[2], "1");
    assert!(q["series"].as_array().unwrap().len() == 2);
    let bad = a
        .post(
            &format!("/workspaces/{ws}/collections/{sessions}/query"),
            json!({ "op": "sum", "field": "note", "date": "start" }),
        )
        .await;
    assert_eq!(bad.code(), "invalid_metric");
}

#[tokio::test]
async fn a_widget_shows_its_goal_and_the_change() {
    let app = TestApp::new("analytics_goal").await;
    let a = app.user("AZ-00000001").await;
    let s = prep(&a).await;
    let ws = &s.ws;
    let sessions = s.coll("Расписание", "study.session");
    let goals = s.coll("Расписание", "study.goal");
    add(
        &a,
        ws,
        &sessions,
        json!({ "start": "2026-12-14T09:00:00Z", "duration": 7200, "direction": "ort" }),
    )
    .await;
    add(
        &a,
        ws,
        &sessions,
        json!({ "start": "2026-12-08T09:00:00Z", "duration": 3600, "direction": "ort" }),
    )
    .await;
    add(
        &a,
        ws,
        &goals,
        json!({ "metric": "time_total", "value": "10", "period": "week" }),
    )
    .await;

    let section = s.section("Обзор");
    let pages = a
        .get(&format!("/workspaces/{ws}/sections/{section}/pages"))
        .await
        .ok();
    let page = pages
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "Время и цели")
        .unwrap();
    let n = page["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .position(|b| super::copy_of(&app, b, "study.time_number"))
        .unwrap();
    let url = format!("/workspaces/{ws}/pages/{}/blocks/{n}/data", id(page));
    let d = a
        .get(&format!("{url}?from=2026-12-14&to=2026-12-20"))
        .await
        .ok();
    let item = &d["series"][0];
    assert_eq!(values(&item["result"], None), ["7200"]);
    assert_eq!(item["goal"], "36000", "10 hours of a whole week");
    assert_eq!(values(&item["result"]["previous"], None), ["3600"]);
    // Fourteen days: twice the weekly goal.
    let d = a
        .get(&format!("{url}?from=2026-12-07&to=2026-12-20"))
        .await
        .ok();
    assert_eq!(d["series"][0]["goal"], "72000");
    assert_eq!(
        a.get(&format!("{url}?compare=1")).await.code(),
        "unknown_parameter"
    );

    // Ratio: mistakes per mock by week.
    let mocks = s.coll("ОРТ", "study.ort_mock");
    let mistakes = s.coll("ОРТ", "study.mistake");
    add(&a, ws, &mocks, json!({ "day": "2026-12-14", "total": 180 })).await;
    add(&a, ws, &mocks, json!({ "day": "2026-12-15", "total": 190 })).await;
    for _ in 0..3 {
        add(
            &a,
            ws,
            &mistakes,
            json!({ "day": "2026-12-15", "title": "Дроби" }),
        )
        .await;
    }
    let n = page["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .position(|b| super::copy_of(&app, b, "study.mistakes_per_mock"))
        .unwrap();
    let url = format!("/workspaces/{ws}/pages/{}/blocks/{n}/data", id(page));
    let d = a
        .get(&format!("{url}?from=2026-12-07&to=2026-12-20&period=week"))
        .await
        .ok();
    let r = &d["series"][0]["result"];
    assert_eq!(
        values(r, None),
        ["-", "1.50"],
        "3 mistakes over 2 mocks; no mocks, nothing"
    );
}

#[tokio::test]
async fn plan_and_fact_of_duties() {
    let app = TestApp::new("analytics_plan").await;
    let a = app.user("AZ-00000001").await;
    let s = prep(&a).await;
    let ws = &s.ws;
    let tasks = s.coll("Расписание", "study.task");
    let math = add(
        &a,
        ws,
        &tasks,
        json!({ "title": "Математика", "direction": "ort", "repeat": "day" }),
    )
    .await;
    add(
        &a,
        ws,
        &tasks,
        json!({ "title": "Listening", "direction": "ielts", "repeat": "day" }),
    )
    .await;
    let today = chrono::Utc::now().date_naive().to_string();
    let body = json!({ "task": id(&math), "day": today, "fields": { "done": true } });
    a.send(
        Method::PUT,
        &format!("/workspaces/{ws}/today/report"),
        Some(body),
        None,
    )
    .await
    .ok();
    let p = a
        .get(&format!(
            "/workspaces/{ws}/today/plan?from={today}&to={today}"
        ))
        .await
        .ok();
    assert_eq!(
        (p["planned"].as_u64(), p["done"].as_u64()),
        (Some(2), Some(1))
    );
    assert_eq!(p["pending"], 1);
    assert_eq!(p["missed_count"], 0, "today is not over");
    let groups: Vec<(&str, u64)> = p["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| (g["key"].as_str().unwrap(), g["done"].as_u64().unwrap()))
        .collect();
    assert_eq!(groups, [("ielts", 0), ("ort", 1)]);
    let r = a
        .get(&format!(
            "/workspaces/{ws}/today/plan?from=2026-01-01&to=2027-12-31"
        ))
        .await;
    assert_eq!(r.code(), "invalid_range");
}

#[tokio::test]
async fn the_analytics_section_template_holds_the_report_builder() {
    let app = TestApp::new("report-builder").await;
    let a = app.user("AZ-00000001").await;
    let ws = a
        .post("/workspaces", json!({ "name": "Reports" }))
        .await
        .ok();
    let ws = id(&ws);
    let made = a
        .post(
            &format!("/workspaces/{ws}/sections/from-template"),
            json!({ "template": "dashboard.analytics" }),
        )
        .await
        .ok();
    assert_eq!(made["section"]["name"], "Аналитика", "{made}");
    assert_eq!(made["collections"], json!([]), "{made}");
    let page = &made["pages"][0];
    assert_eq!(page["name"], "Отчёт");
    assert_eq!(
        page["blocks"],
        json!([{ "widget": "core.report", "targets": {}, "width": 4 }]),
    );

    // It reads nothing as a block: the builder asks the metrics API itself.
    let base = format!("/workspaces/{ws}/pages/{}", id(page));
    let d = a.get(&format!("{base}/blocks/0/data")).await.ok();
    assert_eq!(d["series"], json!([]), "{d}");

    // Nothing of a metric widget's own settings applies to it.
    for bad in [
        json!({ "period": "month" }),
        json!({ "from": "2026-12-01", "to": "2026-12-31" }),
        json!({ "field": { "date": "created_at", "op": "count" } }),
        json!({ "chart": "bar" }),
    ] {
        let mut block = json!({ "widget": "core.report", "targets": {}, "width": 4 });
        block
            .as_object_mut()
            .unwrap()
            .extend(bad.as_object().unwrap().clone());
        let r = a
            .patch(
                &base,
                json!({ "revision": page["revision"], "blocks": [block] }),
            )
            .await;
        assert_eq!(r.code(), "invalid_block", "{bad}: {}", r.body);
    }

    let catalog = a.get("/catalog").await.ok();
    let kind = catalog["widget_kinds"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["id"] == "core.explorer")
        .cloned()
        .unwrap_or_default();
    assert_eq!(kind["module"], "js/kinds/explorer.js", "{kind}");
    assert_eq!(kind["title"]["ru"], "Конструктор отчёта", "{kind}");
}
