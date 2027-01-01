//! The study plan through the API (docs/029, 060, 083): a workspace from «Подготовка: ОРТ
//! и IELTS», the lessons of a day by their dates in one group per direction, those not
//! done in time, a direction added later, time counted by topic, a lesson finished with
//! the stopwatch, a mistake reviewed on the ladder, a test whose weakest topics become
//! lessons again, and a month of the plan as a calendar.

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
    let topics = c.get("ОРТ", "study.topic");
    let topic = |c: &str, order: i64, date: Option<String>, track: &str| json!({ "code": c, "title": format!("Тема {c}"), "exam": "ort", "track": track, "order": order, "hours": "2", "date": date });
    let om1 = add(&a, &ws, &topics, topic("OM-01", 1, Some(d(0)), "ort_math")).await;
    let om2 = add(&a, &ws, &topics, topic("OM-02", 2, Some(d(0)), "ort_math")).await;
    let late = add(&a, &ws, &topics, topic("OM-00", 0, Some(d(-2)), "ort_math")).await;
    add(&a, &ws, &topics, topic("OM-03", 3, Some(d(1)), "ort_math")).await;
    add(&a, &ws, &topics, topic("PM-01", 0, None, "ort_math")).await;
    let mut gone = topic("OM-09", 9, Some(d(-3)), "ort_math");
    gone["closed_on"] = json!(d(-3));
    add(&a, &ws, &topics, gone).await;
    add(
        &a,
        &ws,
        &c.get("IELTS", "study.topic"),
        topic("IS-01", 0, Some(d(0)), "ielts_skill"),
    )
    .await;

    let plan = a.get(&format!("/workspaces/{ws}/course/day")).await.ok();
    assert_eq!(plan["week"]["record"]["fields"]["number"], 0);
    let ort = group(&plan, &c.section("ОРТ"));
    let codes = |list: &Json| -> Vec<String> {
        list.as_array()
            .unwrap()
            .iter()
            .map(|l| l["record"]["fields"]["code"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(
        codes(&ort["lessons"]),
        ["OM-01", "OM-02"],
        "the lessons dated today"
    );
    assert_eq!(codes(&ort["late"]), ["OM-00"], "not done in time");
    assert_eq!(ort["sessions"], c.get("ОРТ", "study.session"));
    assert_eq!(ort["planned"], 4 * 3600);
    let ielts = group(&plan, &c.section("IELTS"));
    assert_eq!(codes(&ielts["lessons"]), ["IS-01"]);
    assert_eq!(
        plan["counts"]["all"], 6,
        "a topic with no date is in reserve"
    );
    assert_eq!(plan["counts"]["closed"], 1);
    assert_eq!(plan["planned"], 6 * 3600);
    assert_eq!(plan["done"], 0);
    // Tomorrow: its own lessons, nothing late.
    let next = a
        .get(&format!("/workspaces/{ws}/course/day?day={}", d(1)))
        .await
        .ok();
    let ort_next = group(&next, &c.section("ОРТ"));
    assert_eq!(codes(&ort_next["lessons"]), ["OM-03"]);
    assert!(ort_next["late"].as_array().unwrap().is_empty());

    // Time is counted by topic; «Finish the lesson» writes the session and closes it.
    let sessions = c.get("ОРТ", "study.session");
    add(&a, &ws, &sessions, json!({ "direction": "ort", "start": now(), "duration": 3600, "topic_ref": id(&om1), "kind": "video" })).await;
    let sw = format!("/workspaces/{ws}/stopwatch");
    a.post(
        &sw,
        json!({ "collection": sessions, "fields": { "direction": "ort", "topic_ref": id(&om2), "kind": "practice" } }),
    )
    .await
    .ok();
    app.state
        .db
        .write(|tx| {
            tx.execute(
                "UPDATE stopwatches SET started_at = started_at - 1800000",
                [],
            )?;
            Ok(())
        })
        .await
        .unwrap();
    let fin = a
        .post(
            &format!("{sw}/stop"),
            json!({ "revision": 1, "close": true }),
        )
        .await
        .ok();
    // The day work began: right after midnight that is yesterday.
    let began = (Utc::now() - Duration::minutes(30))
        .with_timezone(&chrono_tz::Asia::Bishkek)
        .date_naive();
    assert_eq!(
        fin["closed"]["record"]["fields"]["closed_on"],
        began.to_string()
    );
    let plan = a.get(&format!("/workspaces/{ws}/course/day")).await.ok();
    let ort = group(&plan, &c.section("ОРТ"));
    let om1_row = &ort["lessons"][0];
    assert_eq!(
        (om1_row["done"].as_i64(), om1_row["closed"].as_bool()),
        (Some(3600), Some(false))
    );
    let om2_row = &ort["lessons"][1];
    assert_eq!(om2_row["closed"], true);
    assert_eq!(ort["done"], 3600 + 7200, "a closed lesson counts in full");
    assert_eq!(plan["spent"][id(&om1)]["video"], 3600);
    // Finishing with no topic is refused, and the stopwatch keeps running.
    a.post(
        &sw,
        json!({ "collection": sessions, "fields": { "direction": "ort" } }),
    )
    .await
    .ok();
    app.state
        .db
        .write(|tx| {
            tx.execute(
                "UPDATE stopwatches SET started_at = started_at - 600000",
                [],
            )?;
            Ok(())
        })
        .await
        .unwrap();
    let r = a
        .post(
            &format!("{sw}/stop"),
            json!({ "revision": 1, "close": true }),
        )
        .await;
    assert_eq!(r.code(), "no_topic");
    a.delete(&sw, json!({})).await.ok();
    let _ = late;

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
    assert_eq!(ort["planned"], 4 * 3600 + 30 * 60);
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

    // The test's weakest topic becomes a lesson again, tomorrow.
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
    assert_eq!(om1["fields"]["date"], d(1));
    assert!(om1["fields"]["closed_on"].is_null());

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
    // No weeks: a topic is a lesson on its date.
    add(&a, &ws, &c.get("Направление", "study.topic"), json!({ "code": "R-1", "title": "Ownership", "track": "ort_math", "order": 1, "hours": "1.5", "date": today().to_string() })).await;
    let plan = a.get(&format!("/workspaces/{ws}/course/day")).await.ok();
    assert!(plan["week"].is_null());
    let g = group(&plan, &c.section("Направление"));
    assert_eq!(g["lessons"][0]["record"]["fields"]["code"], "R-1");
    assert_eq!(g["planned"], 90 * 60);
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
    let ort_topics = c.get("ОРТ", "study.topic");
    add(&a, &ws, &ort_topics, json!({ "code": "OM-01", "title": "Порядок действий", "track": "ort_math", "order": 1, "hours": "2", "date": "2026-12-28" })).await;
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
    assert_eq!(
        events,
        [
            ("lesson", "2026-12-28"),
            ("test", "2027-01-03"),
            ("deadline", "2027-01-10")
        ]
    );
    // Hours by direction: the lesson on its day, the test on its day.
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
    // Its sources are told; one turned off shows nothing.
    let src = m["sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["collection"] == ort_topics.as_str())
        .unwrap();
    assert_eq!(
        (
            src["kind"].as_str(),
            src["field"].as_str(),
            src["off"].as_bool()
        ),
        (Some("lesson"), Some("date"), Some(false))
    );
    let m = a
        .get(&format!(
            "/workspaces/{ws}/course/calendar?month=2027-01&off={ort_topics}"
        ))
        .await
        .ok();
    assert!(m["events"]
        .as_array()
        .unwrap()
        .iter()
        .all(|e| e["kind"] != "lesson"));
    let bad = a
        .get(&format!("/workspaces/{ws}/course/calendar?month=2027-13"))
        .await;
    assert_eq!(bad.status, 400);
}
