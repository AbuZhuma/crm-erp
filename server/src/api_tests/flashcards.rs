//! Flashcards (docs/078): a dictionary takes the interface with its words as the front,
//! a block gives the cards of today and an answer moves a card along its intervals.

use chrono::Days;
use serde_json::{json, Value as Json};

use super::own_tables::{field, id, start, table};
use super::rights::VIEWER;
use crate::testkit::{today, TestApp};

async fn fresh(u: &crate::testkit::Client<'_>, ws: &str, t: &Json) -> Json {
    u.get(&format!("/workspaces/{ws}/collections/{}", id(t)))
        .await
        .ok()
}

#[tokio::test]
async fn a_dictionary_becomes_cards_and_an_answer_moves_a_card() {
    let app = TestApp::new("flashcards").await;
    let (u, ws, sec) = start(&app).await;
    let words = table(&u, &ws, &sec, "Словарь").await;
    for f in [
        json!({ "type": "core.text", "title": "Слово" }),
        json!({ "type": "core.text", "title": "Перевод" }),
        json!({ "type": "core.long_text", "title": "Пример" }),
        json!({ "type": "core.multi", "title": "Метки", "open": true }),
    ] {
        field(&u, &ws, &words, f).await;
    }
    let base = format!("/workspaces/{ws}/collections/{}", id(&words));
    let declare = |roles: Json, revision: Json| json!({ "interface": "core.flashcard", "revision": revision, "roles": roles });

    // A part the interface lacks, or a field of another type, is refused.
    let t = fresh(&u, &ws, &words).await;
    let r = u
        .post(
            &format!("{base}/interfaces"),
            declare(json!({ "side": "f1" }), t["revision"].clone()),
        )
        .await;
    assert_eq!(r.status, 422, "{}", r.body);
    assert_eq!(r.code(), "invalid_role");
    let r = u
        .post(
            &format!("{base}/interfaces"),
            declare(json!({ "back": "f3" }), t["revision"].clone()),
        )
        .await;
    assert_eq!(r.status, 409, "{}", r.body);
    assert_eq!(r.code(), "field_type_mismatch");

    // «Слово» plays the front, «Перевод» the back: no empty front and back appear.
    let roles = json!({ "front": "f1", "back": "f2", "example": "f3" });
    let t = u
        .post(
            &format!("{base}/interfaces"),
            declare(roles, t["revision"].clone()),
        )
        .await
        .ok();
    let codes: Vec<&str> = t["own"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        codes,
        [
            "f1",
            "f2",
            "f3",
            "f4",
            "due",
            "step",
            "learned_on",
            "status"
        ]
    );
    assert_eq!(t["own"]["fields"][0]["role"], "front");

    let mut ids = Vec::new();
    for (w, tr, tag) in [
        ("environment", "окружающая среда", "IB-24"),
        ("evidence", "доказательство", "IB-24"),
        ("cat", "кошка", "A1"),
    ] {
        let r = u
            .post(
                &format!("{base}/records"),
                json!({ "fields": { "f1": w, "f2": tr, "f4": [tag] } }),
            )
            .await;
        assert_eq!(r.status, 201, "{}", r.body);
        ids.push(id(&r.body));
    }

    // Settings of cards belong to a flashcards block only and are checked.
    let pages = format!("/workspaces/{ws}/sections/{sec}/pages");
    let block = |extra: Json| {
        let mut b = json!({ "widget": "core.deck", "targets": { "cards": id(&words) } });
        b.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        b
    };
    for bad in [
        json!({ "new_per_day": 0 }),
        json!({ "where": [{ "field": "nope", "op": "eq", "value": "x" }] }),
    ] {
        let r = u
            .post(&pages, json!({ "name": "Bad", "blocks": [block(bad)] }))
            .await;
        assert_eq!(r.status, 422, "{}", r.body);
    }
    let r = u
        .post(
            &pages,
            json!({ "name": "Bad", "blocks": [{ "widget": "core.field_number", "targets": { "table": id(&words) }, "new_per_day": 5 }] }),
        )
        .await;
    assert_eq!(r.status, 422, "{}", r.body);
    let page = u
        .post(
            &pages,
            json!({ "name": "Карточки", "blocks": [block(json!({ "new_per_day": 2, "where": [{ "field": "f4", "op": "contains", "value": "IB-24" }] }))] }),
        )
        .await;
    assert_eq!(page.status, 201, "{}", page.body);
    let data_url = format!("/workspaces/{ws}/pages/{}/blocks/0/data", id(&page.body));

    // New cards of the topic, up to the day's limit.
    let q = u.get(&data_url).await.ok();
    let fronts: Vec<&str> = q["cards"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["front"].as_str().unwrap())
        .collect();
    assert_eq!(fronts, ["environment", "evidence"]);
    assert_eq!(
        (
            q["due"].as_i64(),
            q["new_left"].as_i64(),
            q["total"].as_i64()
        ),
        (Some(0), Some(2), Some(2))
    );
    assert_eq!(q["cards"][0]["back"], "окружающая среда");

    // «Good» takes it to tomorrow; «again» keeps it for today.
    let day = today();
    let answer = |id: &str, a: &str, revision: &Json| {
        (
            format!("/workspaces/{ws}/flashcards/{id}/answer"),
            json!({ "answer": a, "revision": revision }),
        )
    };
    let stale = q["cards"][0]["revision"].clone();
    let (url, body) = answer(&ids[0], "good", &stale);
    let c = u.post(&url, body).await.ok();
    let tomorrow = day.checked_add_days(Days::new(1)).unwrap().to_string();
    assert_eq!(
        (c["step"].as_i64(), c["due"].as_str(), c["status"].as_str()),
        (Some(1), Some(tomorrow.as_str()), Some("learning"))
    );
    let (url, body) = answer(&ids[1], "again", &q["cards"][1]["revision"]);
    let c = u.post(&url, body).await.ok();
    assert_eq!(
        (c["step"].as_i64(), c["due"].as_str()),
        (Some(0), Some(day.to_string().as_str()))
    );
    let rec = u
        .get(&format!("/workspaces/{ws}/records/{}", ids[0]))
        .await
        .ok();
    assert_eq!(rec["fields"]["learned_on"], day.to_string());

    // The forgotten one comes back today; no new ones are left; the next day is told.
    let q = u.get(&data_url).await.ok();
    let fronts: Vec<&str> = q["cards"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["front"].as_str().unwrap())
        .collect();
    assert_eq!(fronts, ["evidence"]);
    assert_eq!(
        (q["due"].as_i64(), q["new_left"].as_i64()),
        (Some(1), Some(0))
    );
    assert_eq!(q["next_due"], tomorrow);

    // An old revision is a conflict; a viewer may not answer; a record of another table
    // is no card.
    let (url, body) = answer(&ids[0], "good", &stale);
    assert_eq!(u.post(&url, body).await.status, 409);
    let (v, _) = app.join(&u, &ws, "AZ-00000002", &[VIEWER], &[]).await;
    let rec = u
        .get(&format!("/workspaces/{ws}/records/{}", ids[1]))
        .await
        .ok();
    let (url, body) = answer(&ids[1], "good", &rec["revision"]);
    // Records of others are not even seen by a viewer.
    let r = v.post(&url, body).await;
    assert!(matches!(r.status.as_u16(), 403 | 404), "{}", r.body);
    let other = table(&u, &ws, &sec, "Другое").await;
    field(
        &u,
        &ws,
        &other,
        json!({ "type": "core.text", "title": "T" }),
    )
    .await;
    let r = u
        .post(
            &format!("/workspaces/{ws}/collections/{}/records", id(&other)),
            json!({ "fields": { "f1": "x" } }),
        )
        .await;
    let (url, body) = answer(&id(&r.body), "good", &r.body["revision"]);
    let r = u.post(&url, body).await;
    assert_eq!(r.status, 409, "{}", r.body);
    assert_eq!(r.code(), "not_flashcards");

    // The answer is in the record's history like an edit by hand.
    let h = u
        .get(&format!("/workspaces/{ws}/records/{}/history", ids[0]))
        .await;
    assert_eq!(h.status, 200, "{}", h.body);
    assert!(h.body.to_string().contains("learned_on"), "{}", h.body);

    // Taken back, the interface leaves no roles behind.
    let t = fresh(&u, &ws, &words).await;
    let t = u
        .delete(
            &format!("{base}/interfaces/core.flashcard"),
            json!({ "revision": t["revision"] }),
        )
        .await
        .ok();
    assert!(
        t["own"]["fields"][0].get("role").is_none(),
        "{}",
        t["own"]["fields"][0]
    );
}
