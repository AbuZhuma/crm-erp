//! Words in list filters (docs/056): `today`, `week_start` and the like are counted from
//! the reader's day in their time zone, `me` is the reader; pages keep the word.

use chrono::{Datelike, Duration, NaiveDate};
use serde_json::{json, Value as Json};

use super::own_tables::{field, id, start, table};

fn day(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

#[tokio::test]
async fn day_words_and_me_are_counted_for_the_reader() {
    let app = crate::testkit::TestApp::new("own-filters").await;
    let (u, ws, sec) = start(&app).await;
    let tasks = table(&u, &ws, &sec, "Tasks").await;
    field(
        &u,
        &ws,
        &tasks,
        json!({ "type": "core.text", "title": "Name" }),
    )
    .await;
    field(
        &u,
        &ws,
        &tasks,
        json!({ "type": "core.date", "title": "Day" }),
    )
    .await;
    field(
        &u,
        &ws,
        &tasks,
        json!({ "type": "core.member", "title": "Who" }),
    )
    .await;
    let me = u.get(&format!("/workspaces/{ws}/access/mine")).await.ok()["member_id"].clone();

    // The test user lives in Bishkek, as the server's default zone says.
    let today = chrono::Utc::now()
        .with_timezone(&chrono_tz::Asia::Bishkek)
        .date_naive();
    let monday = today - Duration::days(i64::from(today.weekday().num_days_from_monday()));
    let recs = format!("/workspaces/{ws}/collections/{}/records", id(&tasks));
    for (name, d, who) in [
        ("now", day(today), me.clone()),
        ("before", day(monday - Duration::days(1)), Json::Null),
        ("next", day(today + Duration::days(1)), me.clone()),
    ] {
        let r = u
            .post(
                &recs,
                json!({ "fields": { "f1": name, "f2": d, "f3": who } }),
            )
            .await;
        assert_eq!(r.status, 201, "{}", r.body);
    }
    let names = |v: &Json| -> Vec<String> {
        let mut out: Vec<String> = v["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["fields"]["f1"].as_str().unwrap().to_string())
            .collect();
        out.sort();
        out
    };
    let at = |q: &str| format!("{recs}?{q}");
    assert_eq!(names(&u.get(&at("f.f2=eq:today")).await.ok()), ["now"]);
    assert_eq!(names(&u.get(&at("f.f2=eq:tomorrow")).await.ok()), ["next"]);
    assert_eq!(
        names(&u.get(&at("f.f2=lt:week_start")).await.ok()),
        ["before"]
    );
    assert_eq!(
        names(&u.get(&at("f.f3=eq:me&f.f2=gte:today")).await.ok()),
        ["next", "now"]
    );
    let r = u.get(&at("f.f2=eq:someday")).await;
    assert_eq!(r.status, 400, "{}", r.body);

    // A page block keeps the word; a word a date cannot hold is refused.
    let pages = format!("/workspaces/{ws}/sections/{sec}/pages");
    let block = |value: &str| {
        json!({ "view": "core.any_table", "collection": id(&tasks),
                "filters": [{ "field": "f2", "op": "eq", "value": value }] })
    };
    let page = u
        .post(
            &pages,
            json!({ "name": "Today", "blocks": [block("today")] }),
        )
        .await;
    assert_eq!(page.status, 201, "{}", page.body);
    assert_eq!(page.body["blocks"][0]["filters"][0]["value"], "today");
    let bad = u
        .post(
            &pages,
            json!({ "name": "Bad", "blocks": [block("someday")] }),
        )
        .await;
    assert_eq!(bad.status, 422, "{}", bad.body);
}
