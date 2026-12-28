//! Data packages (docs/079): taken from a section with records of the workspace, given a
//! form, previewed and installed with the section into another account's workspace — the
//! plan moved to its start and exam, the day scaled to the hours, what does not fit in the
//! reserve, the workspace's weeks grown.

use serde_json::{json, Value as Json};

use super::market::{direction, published, workspace};
use super::own_tables::{field, id, table};
use super::transfer::{items, records};
use crate::testkit::{Client, TestApp, MARKET_ADMIN};

/// An own table of `name` in `sec` implementing `iface`.
async fn iface_table(u: &Client<'_>, ws: &str, sec: &str, name: &str, iface: &str) -> Json {
    let t = table(u, ws, sec, name).await;
    u.post(
        &format!("/workspaces/{ws}/collections/{}/interfaces", id(&t)),
        json!({ "interface": iface, "revision": t["revision"] }),
    )
    .await
    .ok()
}

async fn section(u: &Client<'_>, ws: &str, name: &str) -> String {
    id(&u
        .post(
            &format!("/workspaces/{ws}/sections"),
            json!({ "name": name }),
        )
        .await
        .ok())
}

async fn add(u: &Client<'_>, ws: &str, t: &Json, fields: Json) -> String {
    let r = u
        .post(
            &format!("/workspaces/{ws}/collections/{}/records", id(t)),
            json!({ "fields": fields }),
        )
        .await;
    assert_eq!(r.status, 201, "{}", r.body);
    id(&r.body)
}

/// Weeks numbered from 1, the first starting on `first`.
async fn weeks(u: &Client<'_>, ws: &str, first: &str, n: i64) -> Json {
    let sec = section(u, ws, "План").await;
    let t = iface_table(u, ws, &sec, "Недели", "core.period").await;
    let d = chrono::NaiveDate::parse_from_str(first, "%Y-%m-%d").unwrap();
    for i in 0..n {
        let s = d + chrono::Duration::days(i * 7);
        add(u, ws, &t, json!({ "number": i + 1, "start": s.to_string(), "end": (s + chrono::Duration::days(6)).to_string() })).await;
    }
    t
}

fn by(list: &[Json], f: &str, v: &str) -> Json {
    list.iter()
        .find(|r| r["fields"][f] == v)
        .cloned()
        .unwrap_or_else(|| panic!("no {f} = {v}"))
}

fn plan(tests: &Json, exam_rec: &str, exams: &Json) -> Json {
    json!({
        "start": "2026-12-28",
        "segments": [{ "from": 1, "to": 2, "mode": "start" }, { "from": 3, "to": 4, "mode": "exam" }],
        "reserve": { "field": "f1", "order": ["p3", "p2"] },
        "week_fields": [{ "table": id(tests), "field": "f1" }],
        "form": [
            { "id": "start", "kind": "date", "label": { "ru": "Начало", "en": "Start" }, "default": "next_monday", "action": { "do": "start" } },
            { "id": "exam", "kind": "date", "label": { "ru": "Экзамен", "en": "Exam" }, "default": "2027-01-25",
              "action": { "do": "deadline", "sets": [{ "table": id(exams), "record": exam_rec, "field": "date" }] } },
            { "id": "hours", "kind": "number", "label": { "ru": "Часов", "en": "Hours" }, "default": 1, "min": 0.5, "max": 4, "action": { "do": "hours", "base": 1.0 } },
        ],
    })
}

#[tokio::test]
async fn a_data_package_moves_the_plan_to_the_answers() {
    let app = TestApp::new("market-data").await;
    let admin = app.user(MARKET_ADMIN).await;
    let ws = workspace(&admin, "Study").await;
    weeks(&admin, &ws, "2026-12-28", 6).await;
    let ort = section(&admin, &ws, "ORT").await;
    // Weeks and status are the interface's optional parts: fields of the table's own play them.
    let topics = table(&admin, &ws, &ort, "Topics").await;
    field(&admin, &ws, &topics, json!({ "type": "core.choice", "title": "Priority", "options": [{ "id": "p1", "title": "p1" }, { "id": "p2", "title": "p2" }, { "id": "p3", "title": "p3" }] })).await;
    field(&admin, &ws, &topics, json!({ "type": "core.choice", "title": "Status", "options": [{ "id": "todo", "title": "todo" }, { "id": "reserve", "title": "reserve" }] })).await;
    field(
        &admin,
        &ws,
        &topics,
        json!({ "type": "core.integer", "title": "From week" }),
    )
    .await;
    let topics = field(
        &admin,
        &ws,
        &topics,
        json!({ "type": "core.integer", "title": "To week" }),
    )
    .await;
    let topics = admin
        .post(
            &format!("/workspaces/{ws}/collections/{}/interfaces", id(&topics)),
            json!({ "interface": "core.track_item", "revision": topics["revision"],
                    "roles": { "status": "f2", "start_week": "f3", "end_week": "f4" } }),
        )
        .await
        .ok();
    let slots = iface_table(&admin, &ws, &ort, "Day", "core.slot").await;
    let tests = iface_table(&admin, &ws, &ort, "Tests", "core.check").await;
    let tests = field(
        &admin,
        &ws,
        &tests,
        json!({ "type": "core.integer", "title": "Week" }),
    )
    .await;
    for (n, (prio, week)) in [("p1", 1), ("p1", 1), ("p2", 2), ("p1", 2), ("p3", 2)]
        .iter()
        .enumerate()
    {
        add(&admin, &ws, &topics, json!({ "code": format!("T{}", n + 1), "title": "t", "track": "m", "order": n + 1, "hours": "3", "f3": week, "f4": week, "f2": "todo", "f1": prio })).await;
    }
    let all = ["mon", "tue", "wed", "thu", "fri", "sat"];
    add(&admin, &ws, &slots, json!({ "title": "Math", "order": 1, "minutes": 60, "track": "m", "from_week": 1, "to_week": 2, "days": all })).await;
    add(&admin, &ws, &slots, json!({ "title": "Mock", "order": 1, "minutes": 60, "from_week": 3, "to_week": 4, "days": all })).await;
    add(
        &admin,
        &ws,
        &tests,
        json!({ "code": "T-2027-01-03", "date": "2027-01-03", "minutes": 61, "f1": 1 }),
    )
    .await;
    add(
        &admin,
        &ws,
        &tests,
        json!({ "code": "T-2027-01-17", "date": "2027-01-17", "minutes": 62, "f1": 3 }),
    )
    .await;
    let things = section(&admin, &ws, "Дела").await;
    let exams = iface_table(&admin, &ws, &things, "Exams", "core.milestone").await;
    let exam = add(
        &admin,
        &ws,
        &exams,
        json!({ "title": "Exam", "date": "2027-01-25" }),
    )
    .await;

    // The section as a structure, the data as a package of it.
    let sb = published(&admin, json!({ "workspace": ws, "section": ort }), "ORT").await;
    let d = admin.post("/market/builds", json!({ "from": { "workspace": ws, "section": ort, "data": true, "records": [exam] }, "title": { "ru": "ORT data" } })).await;
    assert_eq!(d.status, 201, "{}", d.body);
    assert_eq!(d.body["kind"], "data");
    assert_eq!(
        d.body["preview"]["counts"]["records"], 10,
        "5 topics, 2 slots, 2 tests, the exam"
    );
    let path = format!("/market/builds/{}", id(&d.body));
    let r = admin.post(&format!("{path}/publish"), json!({})).await;
    assert_eq!(r.code(), "no_category");
    admin
        .patch(
            &path,
            json!({ "category": direction(&admin, "education").await }),
        )
        .await
        .ok();
    let r = admin.post(&format!("{path}/publish"), json!({})).await;
    assert_eq!(r.code(), "no_plan", "{}", r.body);
    let mut p = plan(&tests, &exam, &exams);
    p["segments"][1]["from"] = json!(4);
    let r = admin.put(&format!("{path}/plan"), p).await;
    assert_eq!(
        r.code(),
        "invalid_plan",
        "parts follow each other: {}",
        r.body
    );
    let mut p = plan(&tests, &exam, &exams);
    p["form"][1]["default"] = json!("2027-03-01");
    let r = admin.put(&format!("{path}/plan"), p).await;
    assert_eq!(
        r.code(),
        "invalid_plan",
        "the sample's exam is right after its parts: {}",
        r.body
    );
    let mut p = plan(&tests, &exam, &exams);
    p["section_build"] = sb["id"].clone();
    admin.put(&format!("{path}/plan"), p).await.ok();
    admin.post(&format!("{path}/publish"), json!({})).await.ok();
    let page = admin.get(&format!("/market/builds/{}", id(&sb))).await.ok();
    assert_eq!(
        page["packages"][0]["id"], d.body["id"],
        "the section's page lists its package"
    );

    // Another account: weeks from 4 January, a table of exams.
    let u = app.user("AZ-00000002").await;
    let ws2 = workspace(&u, "Mine").await;
    let wk = weeks(&u, &ws2, "2027-01-04", 2).await;
    let t2 = section(&u, &ws2, "Дела").await;
    let exams2 = iface_table(&u, &ws2, &t2, "Exams", "core.milestone").await;
    let answers = json!({ "start": "2027-01-13", "exam": "2027-02-15", "hours": 0.5 });
    let pv = u
        .post(&format!("{path}/preview"), json!({ "answers": answers }))
        .await
        .ok();
    let s = &pv["summary"];
    assert_eq!(
        (
            s["start"].as_str(),
            s["exam"].as_str(),
            s["first_part"].as_i64()
        ),
        (Some("2027-01-11"), Some("2027-02-15"), Some(3))
    );
    assert_eq!(
        s["reserved"], 2,
        "3 h a week for 3 weeks: p3, then p2 go: {pv}"
    );
    assert_eq!(s["over_weeks"], 0);
    let r = u
        .post(
            &format!("{path}/preview"),
            json!({ "answers": { "start": "2027-02-08", "exam": "2027-02-15" } }),
        )
        .await
        .ok();
    assert_eq!(
        (&r["problems"][0]["code"], &r["summary"]),
        (&json!("too_short"), &Json::Null),
        "{r}"
    );
    let r = u
        .post(
            &format!("{path}/preview"),
            json!({ "answers": { "hours": 9 } }),
        )
        .await;
    assert_eq!(r.code(), "invalid_answer");

    let done = u
        .post(
            &format!("/market/builds/{}/install", id(&sb)),
            json!({ "workspace": ws2, "data": [{ "build": d.body["id"], "answers": answers }] }),
        )
        .await;
    assert_eq!(done.status, 201, "{}", done.body);
    let sec2 = done.body["section"].as_str().unwrap().to_string();
    let colls = items(&u.get(&format!("/workspaces/{ws2}/collections")).await.ok());
    let of = |name: &str| {
        colls
            .iter()
            .find(|c| c["name"] == name && c["section_id"] == sec2.as_str())
            .map(id)
            .unwrap()
    };
    let tp = records(&u, &ws2, &of("Topics")).await;
    assert_eq!(tp.len(), 5);
    // Week 1 of the plan is the workspace's week 2.
    assert_eq!(
        (
            by(&tp, "code", "T1")["fields"]["f3"].as_i64(),
            by(&tp, "code", "T4")["fields"]["f4"].as_i64()
        ),
        (Some(2), Some(4))
    );
    assert_eq!(by(&tp, "code", "T5")["fields"]["f2"], "reserve");
    assert_eq!(by(&tp, "code", "T3")["fields"]["f2"], "reserve");
    let sl = records(&u, &ws2, &of("Day")).await;
    let math = by(&sl, "title", "Math");
    assert_eq!(
        (
            math["fields"]["minutes"].as_i64(),
            math["fields"]["from_week"].as_i64(),
            math["fields"]["to_week"].as_i64()
        ),
        (Some(30), Some(2), Some(4))
    );
    assert_eq!(by(&sl, "title", "Mock")["fields"]["from_week"], 5);
    let ts = records(&u, &ws2, &of("Tests")).await;
    let find = |m: i64| {
        ts.iter()
            .find(|r| r["fields"]["minutes"] == m)
            .cloned()
            .unwrap()
    };
    let diag = find(61);
    assert_eq!(
        (
            diag["fields"]["date"].as_str(),
            diag["fields"]["f1"].as_i64(),
            diag["fields"]["code"].as_str()
        ),
        (Some("2027-01-17"), Some(2), Some("T-2027-01-17"))
    );
    assert_eq!(
        find(62)["fields"]["date"],
        "2027-02-07",
        "a Sunday before the exam's week"
    );
    let ex = records(&u, &ws2, &id(&exams2)).await;
    assert_eq!(ex[0]["fields"]["date"], "2027-02-15");
    assert_eq!(
        records(&u, &ws2, &id(&wk)).await.len(),
        7,
        "weeks to the exam's week"
    );

    // Into tables that have records: refused.
    let r = u
        .post(
            &format!("{path}/install"),
            json!({ "workspace": ws2, "section": sec2, "answers": answers }),
        )
        .await;
    assert_eq!(r.code(), "not_empty");
}
