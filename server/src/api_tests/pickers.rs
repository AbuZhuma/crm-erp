//! Choices instead of typing (docs/027): values of one's own in an open choice, offered
//! back from the table; currencies from ISO 4217.

use serde_json::json;

use super::today::{add, prep};
use crate::testkit::TestApp;

#[tokio::test]
async fn an_open_choice_offers_the_values_already_used() {
    let app = TestApp::new("pickers").await;
    let a = app.user("AZ-00000001").await;
    let s = prep(&a).await;
    let ws = &s.ws;
    let words = s.coll("IELTS", "study.word");
    add(
        &a,
        ws,
        &words,
        json!({ "word": "apple", "translation": "яблоко", "tags": ["food", "Anki"] }),
    )
    .await;
    add(
        &a,
        ws,
        &words,
        json!({ "word": "pear", "translation": "груша", "tags": ["food"] }),
    )
    .await;
    let values = a
        .get(&format!("/workspaces/{ws}/collections/{words}/values/tags"))
        .await
        .ok();
    assert_eq!(
        values["values"],
        json!([{ "value": "food", "n": 2 }, { "value": "Anki", "n": 1 }])
    );
    let found = a
        .get(&format!(
            "/workspaces/{ws}/collections/{words}/records?f.tags=contains:food"
        ))
        .await
        .ok();
    assert_eq!(found["items"].as_array().unwrap().len(), 2);

    let exams = s.coll("Расписание", "study.exam");
    add(
        &a,
        ws,
        &exams,
        json!({ "title": "ОРТ", "date": "2027-05-20", "place": "ЦООМО, Бишкек" }),
    )
    .await;
    let places = a
        .get(&format!(
            "/workspaces/{ws}/collections/{exams}/values/place"
        ))
        .await
        .ok();
    assert_eq!(places["values"][0]["value"], "ЦООМО, Бишкек");
    let closed = a
        .get(&format!(
            "/workspaces/{ws}/collections/{exams}/values/title"
        ))
        .await;
    assert_eq!(closed.code(), "not_open");
    let none = a
        .get(&format!(
            "/workspaces/{ws}/collections/{exams}/values/nothing"
        ))
        .await;
    assert_eq!(none.status, 404);
    // Someone outside the workspace learns nothing.
    let b = app.user("AZ-00000002").await;
    let r = b
        .get(&format!("/workspaces/{ws}/collections/{words}/values/tags"))
        .await;
    assert_eq!(r.status, 404);
}
