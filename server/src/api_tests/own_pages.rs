//! Pages over own tables (docs/056): words in list filters (`today`, `week_start` and the
//! like are counted from the reader's day in their time zone, `me` is the reader; pages
//! keep the word), and form blocks that add records on the page.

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

#[tokio::test]
async fn a_form_block_names_a_form_and_no_records() {
    let app = crate::testkit::TestApp::new("own-form-block").await;
    let (u, ws, sec) = start(&app).await;
    let posts = table(&u, &ws, &sec, "Posts").await;
    field(
        &u,
        &ws,
        &posts,
        json!({ "type": "core.text", "title": "Text" }),
    )
    .await;
    let form = u
        .post(
            &format!("/workspaces/{ws}/collections/{}/forms", id(&posts)),
            json!({ "name": "Quick", "groups": [{ "title": "Post", "fields": ["f1"] }] }),
        )
        .await;
    assert_eq!(form.status, 201, "{}", form.body);
    let pages = format!("/workspaces/{ws}/sections/{sec}/pages");
    let blocks = json!([
        { "view": "core.any_form", "collection": id(&posts), "form": form.body["id"] },
        { "view": "core.any_table", "collection": id(&posts) },
    ]);
    let page = u
        .post(&pages, json!({ "name": "Posts", "blocks": blocks }))
        .await;
    assert_eq!(page.status, 201, "{}", page.body);
    let bad = json!([{ "view": "core.any_form", "collection": id(&posts), "columns": ["f1"] }]);
    let r = u
        .post(&pages, json!({ "name": "Bad", "blocks": bad }))
        .await;
    assert_eq!(r.status, 422, "a form shows no columns: {}", r.body);
    // A widget counts the own table's columns: posts by week, split by a choice.
    let r = field(
        &u,
        &ws,
        &posts,
        json!({ "type": "core.date", "title": "Sent" }),
    )
    .await;
    assert_eq!(r["own"]["fields"][1]["id"], "f2");
    let chart = json!([{ "widget": "core.field_chart", "targets": { "table": id(&posts) }, "period": "week",
                         "field": { "date": "f2", "op": "count", "split": "f1" } }]);
    let r = u
        .post(&pages, json!({ "name": "Chart", "blocks": chart }))
        .await;
    assert_eq!(r.status, 422, "a text field splits nothing: {}", r.body);
    let chart = json!([{ "widget": "core.field_chart", "targets": { "table": id(&posts) }, "period": "week",
                         "field": { "date": "f2", "op": "count" } }]);
    let r = u
        .post(&pages, json!({ "name": "Chart", "blocks": chart }))
        .await;
    assert_eq!(r.status, 201, "{}", r.body);
    let catalog = u.get("/catalog").await.ok();
    let kinds: Vec<&str> = catalog["view_kinds"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|k| k["id"].as_str())
        .collect();
    assert!(kinds.contains(&"core.form"), "{kinds:?}");
}
