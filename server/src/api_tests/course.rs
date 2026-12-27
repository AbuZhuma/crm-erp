//! The study plan through the API (docs/029, 060): a workspace from «Подготовка: ОРТ и
//! IELTS», the plan of a day in one group per direction, a direction added later, time
//! counted by slot, a mistake reviewed on the ladder, a test whose weakest topics are set
//! to repeat, and a month of the plan as a calendar.

use chrono::{Duration, NaiveDate, SecondsFormat, Utc};
use serde_json::{json, Value as Json};

use super::rights::id;
use super::today::add;
use crate::testkit::{Client, TestApp};

fn today() -> NaiveDate {
    Utc::now()
        .with_timezone(&chrono_tz::Asia::Bishkek)
        .date_naive()
}

fn code(item: &Json) -> &str {
    item["record"]["fields"]["code"]
        .as_str()
        .unwrap_or_default()
}

/// Tables of the workspace by section name and schema.
struct Colls(Json, Json);

impl Colls {
    async fn read(a: &Client<'_>, ws: &str) -> Self {
        Colls(
            a.get(&format!("/workspaces/{ws}/sections")).await.ok(),
            a.get(&format!("/workspaces/{ws}/collections")).await.ok(),
        )
    }

    fn section(&self, name: &str) -> String {
        id(self
            .0
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"] == name)
            .unwrap_or_else(|| panic!("no {name}")))
    }

    fn get(&self, section: &str, schema: &str) -> String {
        let sec = self.section(section);
        id(self
            .1
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["schema"] == schema && c["section_id"] == sec.as_str())
            .unwrap_or_else(|| panic!("no {schema} in {section}")))
    }
}

fn group<'a>(plan: &'a Json, section: &str) -> &'a Json {
    plan["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["section"] == section)
        .unwrap_or_else(|| panic!("no group {section}: {plan}"))
}

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

#[tokio::test]
async fn the_day_plan_has_a_group_per_direction() {
    let app = TestApp::new("course-day").await;
    let a = app.user("AZ-00000001").await;
    let ws = id(&a
        .post(
            "/workspaces",
            json!({ "name": "Prep", "template": "study.ort_ielts" }),
        )
        .await
        .ok());
    let c = Colls::read(&a, &ws).await;
    let names: Vec<&str> =
        c.0.as_array()
            .unwrap()
            .iter()
            .map(|s| s["name"].as_str().unwrap())
            .collect();
    assert_eq!(names, ["Сегодня", "План", "ОРТ", "IELTS", "Дела"]);
    let t = today();
    let d = |n: i64| (t + Duration::days(n)).to_string();
    let all_days = json!(["mon", "tue", "wed", "thu", "fri", "sat", "sun"]);
    let weeks = c.get("План", "study.week");

    // Before the plan starts the panel says when it does.
    add(
        &a,
        &ws,
        &weeks,
        json!({ "number": 1, "start": d(1), "end": d(7), "phase": "foundation" }),
    )
    .await;
    let early = a.get(&format!("/workspaces/{ws}/course/day")).await.ok();
    assert_eq!(early["starts"], d(1));
    assert!(early["week"].is_null());

    add(
        &a,
        &ws,
        &weeks,
        json!({ "number": 0, "start": d(-1), "end": d(0) }),
    )
    .await;
    let ort_slots = c.get("ОРТ", "study.slot");
    let math = add(&a, &ws, &ort_slots, json!({ "title": "Математика ОРТ", "order": 1, "minutes": 120, "track": "ort_math", "from_week": 0, "to_week": 14, "days": all_days, "direction": "ort" })).await;
    let review = add(&a, &ws, &ort_slots, json!({ "title": "Повторение и журнал ошибок", "order": 2, "minutes": 15, "from_week": 0, "to_week": 14, "days": all_days, "direction": "ort" })).await;
    add(&a, &ws, &ort_slots, json!({ "title": "Другие недели", "order": 3, "minutes": 60, "track": "ort_math", "from_week": 15, "to_week": 20, "days": all_days })).await;
    let topics = c.get("ОРТ", "study.topic");
    let topic = |c: &str, order: i64, status: &str, track: &str| json!({ "code": c, "title": format!("Тема {c}"), "exam": "ort", "track": track, "order": order, "start_week": 0, "end_week": 1, "hours": "2", "status": status });
    let om1 = add(&a, &ws, &topics, topic("OM-01", 1, "todo", "ort_math")).await;
    let om2 = add(&a, &ws, &topics, topic("OM-02", 2, "todo", "ort_math")).await;
    add(&a, &ws, &topics, topic("OM-00", 0, "closed", "ort_math")).await;
    add(&a, &ws, &topics, topic("PM-01", 0, "reserve", "ort_math")).await;
    // IELTS: its own slot and topics; a topic of the same track there stays there.
    add(&a, &ws, &c.get("IELTS", "study.slot"), json!({ "title": "IELTS: навыки", "order": 1, "minutes": 60, "track": "ort_math", "from_week": 0, "to_week": 14, "days": all_days, "direction": "ielts" })).await;
    add(
        &a,
        &ws,
        &c.get("IELTS", "study.topic"),
        topic("IS-01", 0, "todo", "ort_math"),
    )
    .await;

    let plan = a.get(&format!("/workspaces/{ws}/course/day")).await.ok();
    assert_eq!(plan["week"]["record"]["fields"]["number"], 0);
    let ort = group(&plan, &c.section("ОРТ"));
    let slots = ort["slots"].as_array().unwrap();
    assert_eq!(slots.len(), 2, "slots of week 0 only");
    assert_eq!(code(&slots[0]["topic"]), "OM-01");
    assert_eq!(code(&slots[0]["next"]), "OM-02");
    assert!(slots[1]["topic"].is_null());
    assert_eq!(ort["sessions"], c.get("ОРТ", "study.session"));
    assert_eq!(ort["planned"], 135 * 60);
    let ielts = group(&plan, &c.section("IELTS"));
    assert_eq!(code(&ielts["slots"][0]["topic"]), "IS-01");
    assert_eq!(ielts["sessions"], c.get("IELTS", "study.session"));
    assert_eq!(plan["counts"]["all"], 4);
    assert_eq!(plan["counts"]["closed"], 1);
    assert_eq!(plan["planned"], 195 * 60);
    assert_eq!(plan["done"], 0);

    // A topic to repeat goes first; time is counted by slot, and on a topic without one.
    a.patch(
        &format!("/workspaces/{ws}/records/{}", id(&om2)),
        json!({ "revision": om2["revision"], "fields": { "status": "repeat" } }),
    )
    .await
    .ok();
    let sessions = c.get("ОРТ", "study.session");
    add(&a, &ws, &sessions, json!({ "direction": "ort", "start": now(), "duration": 7200, "topic_ref": id(&om1), "kind": "video" })).await;
    add(&a, &ws, &sessions, json!({ "direction": "ort", "start": now(), "duration": 600, "slot": id(&review), "kind": "review" })).await;
    let marked = add(&a, &ws, &sessions, json!({ "direction": "ort", "start": now(), "duration": 3600, "slot": id(&math), "topic_ref": id(&om2), "kind": "practice" })).await;
    let plan = a.get(&format!("/workspaces/{ws}/course/day")).await.ok();
    let ort = group(&plan, &c.section("ОРТ"));
    assert_eq!(code(&ort["slots"][0]["topic"]), "OM-02");
    assert_eq!(code(&ort["slots"][0]["next"]), "OM-01");
    assert_eq!(ort["slots"][0]["done"], 3600);
    assert_eq!(ort["slots"][0]["sessions"][0]["id"], id(&marked));
    assert_eq!(
        ort["slots"][0]["sessions"][0]["revision"],
        marked["revision"]
    );
    assert_eq!(ort["slots"][1]["done"], 600);
    assert_eq!(ort["done"], 3600 + 600);
    assert_eq!(plan["spent"][id(&om1)]["total"], 7200);
    assert_eq!(plan["spent"][id(&om1)]["video"], 7200);
    // Two hours of a two-hour topic are spent, and it is not closed.
    let over: Vec<&str> = ort["over"].as_array().unwrap().iter().map(code).collect();
    assert_eq!(over, ["OM-01"]);

    // A test of today in its direction; a mistake of yesterday is due today.
    let test = add(&a, &ws, &c.get("ОРТ", "study.test"), json!({ "code": "T-1", "title": "Пробник ОРТ", "date": d(0), "exam": "ort", "status": "todo", "minutes": 30 })).await;
    let mistakes = c.get("ОРТ", "study.mistake");
    let m = add(&a, &ws, &mistakes, json!({ "day": d(-1), "title": "Знак", "topic_ref": id(&om1), "test": id(&test), "cause": "misread" })).await;
    add(&a, &ws, &mistakes, json!({ "day": d(-1), "title": "Дробь", "topic_ref": id(&om1), "test": id(&test), "cause": "calc" })).await;
    // Closed already: never due again, and takes no place in the list.
    add(
        &a,
        &ws,
        &mistakes,
        json!({ "day": d(-2), "title": "Корень", "fixed": true, "streak": 3 }),
    )
    .await;
    let plan = a.get(&format!("/workspaces/{ws}/course/day")).await.ok();
    let ort = group(&plan, &c.section("ОРТ"));
    assert_eq!(ort["tests"][0]["record"]["fields"]["code"], "T-1");
    assert_eq!(ort["planned"], 165 * 60);
    assert_eq!(ort["reviews"].as_array().unwrap().len(), 2);

    let r = a
        .post(
            &format!("/workspaces/{ws}/course/review"),
            json!({ "record": id(&m), "right": true }),
        )
        .await
        .ok();
    assert_eq!(r["fields"]["streak"], 1);
    assert_eq!(r["fields"]["next_review"], d(3));
    let plan = a.get(&format!("/workspaces/{ws}/course/day")).await.ok();
    assert_eq!(
        group(&plan, &c.section("ОРТ"))["reviews"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // The test's weakest topic is set to repeat.
    let weak = a
        .post(
            &format!("/workspaces/{ws}/course/weak"),
            json!({ "test": id(&test) }),
        )
        .await
        .ok();
    assert_eq!(weak[0]["topic"], id(&om1));
    assert_eq!(weak[0]["mistakes"], 2);
    assert_eq!(weak[0]["changed"], true);
    let om1 = a
        .get(&format!("/workspaces/{ws}/records/{}", id(&om1)))
        .await
        .ok();
    assert_eq!(om1["fields"]["status"], "repeat");

    // Exams ahead on top; tests of the plan are in their direction, not there.
    add(
        &a,
        &ws,
        &c.get("Дела", "study.exam"),
        json!({ "title": "ОРТ", "date": d(10) }),
    )
    .await;
    let plan = a.get(&format!("/workspaces/{ws}/course/day")).await.ok();
    let dates: Vec<&str> = plan["dates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["record"]["fields"]["title"].as_str().unwrap())
        .collect();
    assert_eq!(dates, ["ОРТ"]);

    // Not a mistake, not a test: refused.
    let bad = a
        .post(
            &format!("/workspaces/{ws}/course/review"),
            json!({ "record": id(&test), "right": true }),
        )
        .await;
    assert_eq!(bad.status, 422);
}

#[tokio::test]
async fn a_new_direction_shows_without_weeks() {
    let app = TestApp::new("course-direction").await;
    let a = app.user("AZ-00000001").await;
    let ws = id(&a
        .post(
            "/workspaces",
            json!({ "name": "Prep", "template": "study.ort_ielts" }),
        )
        .await
        .ok());
    let made = a
        .post(
            &format!("/workspaces/{ws}/sections/from-template"),
            json!({ "template": "study.direction" }),
        )
        .await;
    assert_eq!(made.status, 201, "{}", made.body);
    let pages: Vec<&str> = made.body["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(pages.last(), Some(&"Аналитика"));
    let c = Colls::read(&a, &ws).await;
    let slots = c.get("Направление", "study.slot");
    // No week, no week numbers: every week, on its days.
    add(&a, &ws, &slots, json!({ "title": "Rust", "order": 1, "minutes": 45, "track": "ort_math", "days": ["mon", "tue", "wed", "thu", "fri", "sat", "sun"], "direction": "rust" })).await;
    add(&a, &ws, &c.get("Направление", "study.topic"), json!({ "code": "R-1", "title": "Ownership", "track": "ort_math", "order": 1, "status": "todo" })).await;
    let plan = a.get(&format!("/workspaces/{ws}/course/day")).await.ok();
    assert!(plan["week"].is_null());
    let g = group(&plan, &c.section("Направление"));
    assert_eq!(g["slots"][0]["record"]["fields"]["title"], "Rust");
    assert_eq!(code(&g["slots"][0]["topic"]), "R-1");
    assert_eq!(g["planned"], 45 * 60);
    assert_eq!(
        plan["groups"].as_array().unwrap().len(),
        1,
        "directions with nothing today are left out"
    );
}

#[tokio::test]
async fn a_month_of_the_plan_is_a_calendar() {
    let app = TestApp::new("course-calendar").await;
    let a = app.user("AZ-00000001").await;
    let ws = id(&a
        .post(
            "/workspaces",
            json!({ "name": "Prep", "template": "study.ort_ielts" }),
        )
        .await
        .ok());
    let c = Colls::read(&a, &ws).await;
    add(
        &a,
        &ws,
        &c.get("План", "study.week"),
        json!({ "number": 1, "start": "2026-12-28", "end": "2027-01-03", "phase": "foundation" }),
    )
    .await;
    add(
        &a,
        &ws,
        &c.get("План", "study.week"),
        json!({ "number": 9, "start": "2027-03-01", "end": "2027-03-07" }),
    )
    .await;
    add(&a, &ws, &c.get("IELTS", "study.test"), json!({ "code": "T-2", "title": "IELTS: Диагностика", "date": "2027-01-03", "exam": "ielts", "status": "todo", "minutes": 90 })).await;
    add(&a, &ws, &c.get("ОРТ", "study.slot"), json!({ "title": "Математика", "order": 1, "minutes": 120, "track": "ort_math", "from_week": 1, "to_week": 1, "days": ["mon"], "direction": "ort" })).await;
    add(
        &a,
        &ws,
        &c.get("Дела", "study.important"),
        json!({ "title": "testing.kg", "due": "2027-01-10", "kind": "clarify" }),
    )
    .await;
    add(
        &a,
        &ws,
        &c.get("Дела", "study.exam"),
        json!({ "title": "ОРТ", "date": "2027-05-17" }),
    )
    .await;

    let m = a
        .get(&format!("/workspaces/{ws}/course/calendar?month=2027-01"))
        .await
        .ok();
    assert_eq!(
        (m["month"].as_str(), m["from"].as_str(), m["to"].as_str()),
        (Some("2027-01"), Some("2026-12-28"), Some("2027-01-31"))
    );
    let weeks: Vec<i64> = m["weeks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["record"]["fields"]["number"].as_i64().unwrap())
        .collect();
    assert_eq!(weeks, [1]);
    let events: Vec<(&str, &str)> = m["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| (e["kind"].as_str().unwrap(), e["date"].as_str().unwrap()))
        .collect();
    // The test is a countdown too, and shows once, as a test.
    assert_eq!(events, [("test", "2027-01-03"), ("deadline", "2027-01-10")]);
    // Hours by direction: the slot on the Monday of week 1, the test on its day; days
    // outside the slot's weeks have none.
    let days: Vec<(&str, &str, i64)> = m["days"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|d| {
            d["plan"].as_array().unwrap().iter().map(move |h| {
                (
                    d["date"].as_str().unwrap(),
                    h["section"].as_str().unwrap(),
                    h["secs"].as_i64().unwrap(),
                )
            })
        })
        .collect();
    let (ort, ielts) = (c.section("ОРТ"), c.section("IELTS"));
    assert_eq!(
        days,
        [
            ("2026-12-28", ort.as_str(), 7200),
            ("2027-01-03", ielts.as_str(), 5400)
        ]
    );
    let bad = a
        .get(&format!("/workspaces/{ws}/course/calendar?month=2027-13"))
        .await;
    assert_eq!(bad.status, 400);
}
