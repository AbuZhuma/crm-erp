//! The study plan through the API (docs/029): a workspace from «Подготовка: ОРТ и IELTS»,
//! the plan of a day from its weeks, slots and topics, a mistake reviewed on the ladder,
//! a test whose weakest topics are set to repeat.

use chrono::{Duration, NaiveDate, Utc};
use serde_json::{json, Value as Json};

use super::rights::id;
use super::today::add;
use crate::testkit::TestApp;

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

#[tokio::test]
async fn the_day_plan_takes_topics_by_track_and_order() {
    let app = TestApp::new("course-day").await;
    let a = app.user("AZ-00000001").await;
    let ws = a
        .post(
            "/workspaces",
            json!({ "name": "Prep", "template": "study.ort_ielts" }),
        )
        .await
        .ok();
    let ws = id(&ws);
    let sections = a.get(&format!("/workspaces/{ws}/sections")).await.ok();
    let names: Vec<&str> = sections
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "Панель дня",
            "План подготовки",
            "Расписание",
            "ОРТ",
            "IELTS",
            "Важные вещи",
            "Аналитика"
        ]
    );
    let colls = a.get(&format!("/workspaces/{ws}/collections")).await.ok();
    let coll = |schema: &str| {
        id(colls
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["schema"] == schema)
            .unwrap_or_else(|| panic!("no {schema}")))
    };
    let t = today();
    let d = |n: i64| (t + Duration::days(n)).to_string();
    let all_days = json!(["mon", "tue", "wed", "thu", "fri", "sat", "sun"]);

    // Before the plan starts the panel says when it does.
    add(
        &a,
        &ws,
        &coll("study.week"),
        json!({ "number": 1, "start": d(1), "end": d(7), "phase": "foundation" }),
    )
    .await;
    let early = a.get(&format!("/workspaces/{ws}/course/day")).await.ok();
    assert_eq!(early["starts"], d(1));
    assert!(early["week"].is_null());

    add(
        &a,
        &ws,
        &coll("study.week"),
        json!({ "number": 0, "start": d(-1), "end": d(0) }),
    )
    .await;
    add(&a, &ws, &coll("study.slot"), json!({ "title": "Математика ОРТ", "order": 1, "minutes": 120, "track": "ort_math", "from_week": 0, "to_week": 14, "days": all_days, "direction": "ort" })).await;
    add(&a, &ws, &coll("study.slot"), json!({ "title": "Повторение и журнал ошибок", "order": 2, "minutes": 15, "from_week": 0, "to_week": 14, "days": all_days })).await;
    add(&a, &ws, &coll("study.slot"), json!({ "title": "Другие недели", "order": 3, "minutes": 60, "track": "ort_math", "from_week": 15, "to_week": 20, "days": all_days })).await;
    let topics = coll("study.topic");
    let topic = |c: &str, order: i64, status: &str, track: &str| json!({ "code": c, "title": format!("Тема {c}"), "exam": "ort", "track": track, "order": order, "start_week": 0, "end_week": 1, "hours": "2", "status": status });
    let om1 = add(&a, &ws, &topics, topic("OM-01", 1, "todo", "ort_math")).await;
    let om2 = add(&a, &ws, &topics, topic("OM-02", 2, "todo", "ort_math")).await;
    add(&a, &ws, &topics, topic("OM-00", 0, "closed", "ort_math")).await;
    add(&a, &ws, &topics, topic("PM-01", 0, "reserve", "ort_math")).await;
    add(&a, &ws, &topics, topic("OG-01", 0, "todo", "ort_gram")).await;

    let plan = a.get(&format!("/workspaces/{ws}/course/day")).await.ok();
    assert_eq!(plan["week"]["record"]["fields"]["number"], 0);
    let slots = plan["slots"].as_array().unwrap();
    assert_eq!(slots.len(), 2, "slots of week 0 only");
    assert_eq!(code(&slots[0]["topic"]), "OM-01");
    assert_eq!(code(&slots[0]["next"]), "OM-02");
    assert!(slots[1]["topic"].is_null());
    assert_eq!(plan["counts"]["all"], 4);
    assert_eq!(plan["counts"]["closed"], 1);
    assert_eq!(plan["sessions"], coll("study.session"));

    // A topic to repeat goes first; time on a topic is counted.
    a.patch(
        &format!("/workspaces/{ws}/records/{}", id(&om2)),
        json!({ "revision": om2["revision"], "fields": { "status": "repeat" } }),
    )
    .await
    .ok();
    add(&a, &ws, &coll("study.session"), json!({ "direction": "ort", "start": Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true), "duration": 7200, "topic_ref": id(&om1), "kind": "video" })).await;
    let plan = a.get(&format!("/workspaces/{ws}/course/day")).await.ok();
    assert_eq!(code(&plan["slots"][0]["topic"]), "OM-02");
    assert_eq!(code(&plan["slots"][0]["next"]), "OM-01");
    assert_eq!(plan["spent"][id(&om1)]["total"], 7200);
    assert_eq!(plan["spent"][id(&om1)]["video"], 7200);
    // Two hours of a two-hour topic are spent, and it is not closed.
    let over: Vec<&str> = plan["over"].as_array().unwrap().iter().map(code).collect();
    assert_eq!(over, ["OM-01"]);

    // A test of today; a mistake of yesterday is due today.
    let test = add(&a, &ws, &coll("study.test"), json!({ "code": "T-1", "title": "Пробник ОРТ", "date": d(0), "exam": "ort", "status": "todo" })).await;
    let ort_mistakes = id(colls
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["schema"] == "study.mistake")
        .unwrap());
    let m = add(&a, &ws, &ort_mistakes, json!({ "day": d(-1), "title": "Знак", "topic_ref": id(&om1), "test": id(&test), "cause": "misread" })).await;
    add(&a, &ws, &ort_mistakes, json!({ "day": d(-1), "title": "Дробь", "topic_ref": id(&om1), "test": id(&test), "cause": "calc" })).await;
    // Closed already: never due again, and takes no place in the list.
    add(
        &a,
        &ws,
        &ort_mistakes,
        json!({ "day": d(-2), "title": "Корень", "fixed": true, "streak": 3 }),
    )
    .await;
    let plan = a.get(&format!("/workspaces/{ws}/course/day")).await.ok();
    assert_eq!(plan["tests"][0]["record"]["fields"]["code"], "T-1");
    assert_eq!(plan["reviews"].as_array().unwrap().len(), 2);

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
    assert_eq!(plan["reviews"].as_array().unwrap().len(), 1);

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

    // Not a mistake, not a test: refused.
    let bad = a
        .post(
            &format!("/workspaces/{ws}/course/review"),
            json!({ "record": id(&test), "right": true }),
        )
        .await;
    assert_eq!(bad.status, 422);
}
