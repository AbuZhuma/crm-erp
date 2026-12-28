//! Interfaces of the core on own tables (docs/068): declared, the table gets the fields
//! and «Сегодня» finds it; while declared its fields are kept; taken back, data stays.

use serde_json::{json, Value as Json};

use super::own_tables::{field, id, start, table};
use crate::testkit::TestApp;

fn rev(t: &Json) -> &Json {
    &t["revision"]
}

fn codes(list: &Json) -> Vec<&str> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|f| f["id"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn an_own_table_declares_an_interface_of_the_core() {
    let app = TestApp::new("own-iface").await;
    let (u, ws, sec) = start(&app).await;
    let t = table(&u, &ws, &sec, "Дела").await;
    let base = format!("/workspaces/{ws}/collections/{}", id(&t));
    let ifaces = format!("{base}/interfaces");

    // Only interfaces of the core.
    let r = u
        .post(
            &ifaces,
            json!({ "interface": "people.person", "revision": rev(&t) }),
        )
        .await;
    assert_eq!(r.status, 422, "{}", r.body);
    assert_eq!(r.code(), "unknown_interface");

    // Declared: the required fields come under the interface's codes.
    let t = u
        .post(
            &ifaces,
            json!({ "interface": "core.task", "revision": rev(&t) }),
        )
        .await
        .ok();
    assert_eq!(
        codes(&t["own"]["fields"]),
        ["title", "repeat", "start", "end"]
    );
    assert_eq!(t["own"]["implements"], json!(["core.task"]));
    assert_eq!(t["own"]["fields"][0]["title"]["ru"], "Название");

    // A record of it is a task of today.
    let r = u
        .post(
            &format!("{base}/records"),
            json!({ "fields": { "title": "Пробежка", "repeat": "day" } }),
        )
        .await;
    assert_eq!(r.status, 201, "{}", r.body);
    let day = u.get(&format!("/workspaces/{ws}/today")).await.ok();
    let titles: Vec<&str> = day["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["record"]["fields"]["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles, ["Пробежка"]);

    // While declared, its fields keep their place and type.
    let r = u
        .delete(
            &format!("{base}/fields/title"),
            json!({ "revision": rev(&t) }),
        )
        .await;
    assert_eq!(r.status, 409, "{}", r.body);
    assert_eq!(r.code(), "field_in_interface");
    let r = u
        .post(
            &format!("{base}/fields/start/type"),
            json!({ "revision": rev(&t), "field": { "type": "core.text" } }),
        )
        .await;
    assert_eq!(r.status, 409, "{}", r.body);

    // Taken back: the fields stay, and may go; declared again, the removed one returns.
    let t = u
        .delete(
            &format!("{ifaces}/core.task"),
            json!({ "revision": rev(&t) }),
        )
        .await
        .ok();
    assert_eq!(t["own"].get("implements"), None);
    assert_eq!(codes(&t["own"]["fields"]).len(), 4);
    let t = u
        .delete(
            &format!("{base}/fields/title"),
            json!({ "revision": rev(&t) }),
        )
        .await
        .ok();
    assert_eq!(codes(&t["own"]["removed"]), ["title"]);
    let t = u
        .post(
            &ifaces,
            json!({ "interface": "core.task", "revision": rev(&t) }),
        )
        .await
        .ok();
    assert_eq!(codes(&t["own"]["removed"]), Vec::<&str>::new());
    let rec = u.get(&format!("{base}/records")).await.ok();
    assert_eq!(rec["items"][0]["fields"]["title"], "Пробежка", "{rec}");
}

#[tokio::test]
async fn the_choices_the_code_knows_stay() {
    let app = TestApp::new("own-iface-choices").await;
    let (u, ws, sec) = start(&app).await;
    let t = table(&u, &ws, &sec, "Проверки").await;
    let base = format!("/workspaces/{ws}/collections/{}", id(&t));
    let t = u
        .post(
            &format!("{base}/interfaces"),
            json!({ "interface": "core.check", "revision": rev(&t) }),
        )
        .await
        .ok();
    // The optional title is not made; the status starts with the known options.
    assert_eq!(
        codes(&t["own"]["fields"]),
        ["code", "date", "minutes", "status"]
    );
    let status = &t["own"]["fields"][3];
    assert_eq!(
        codes(&status["options"]),
        ["todo", "done", "skipped", "replaced"]
    );
    let r = u
        .patch(
            &format!("{base}/fields/status"),
            json!({ "revision": rev(&t), "options": [{ "id": "todo", "title": "Ждёт" }] }),
        )
        .await;
    assert_eq!(r.status, 409, "{}", r.body);
    assert_eq!(r.code(), "field_in_interface");
    // A choice without known options is open; a reference points to its interface.
    let s = table(&u, &ws, &sec, "Время").await;
    let s = u
        .post(
            &format!("/workspaces/{ws}/collections/{}/interfaces", id(&s)),
            json!({ "interface": "core.practice", "revision": rev(&s) }),
        )
        .await
        .ok();
    let fields = s["own"]["fields"].as_array().unwrap();
    let topic = fields.iter().find(|f| f["id"] == "topic_ref").unwrap();
    assert_eq!(topic["target"], "core.track_item");
}

/// A section made of own tables joins «День» by its interfaces alone (docs/068); the
/// lesson date may be a field of the table's own, playing the interface's (docs/083).
#[tokio::test]
async fn own_tables_make_a_section_of_the_day_plan() {
    let app = TestApp::new("own-iface-day").await;
    let (u, ws, sec) = start(&app).await;
    let declare = |t: Json, iface: &'static str| {
        let u = &u;
        let ws = ws.clone();
        async move {
            u.post(
                &format!("/workspaces/{ws}/collections/{}/interfaces", id(&t)),
                json!({ "interface": iface, "revision": rev(&t) }),
            )
            .await
            .ok()
        }
    };
    let add = |t: &Json, fields: Json| {
        let path = format!("/workspaces/{ws}/collections/{}/records", id(t));
        let u = &u;
        async move {
            let r = u.post(&path, json!({ "fields": fields })).await;
            assert_eq!(r.status, 201, "{}", r.body);
        }
    };
    let today = chrono::Utc::now().date_naive();
    let d = |n: i64| (today + chrono::Duration::days(n)).to_string();
    let periods = declare(table(&u, &ws, &sec, "Недели").await, "core.period").await;
    let lessons = table(&u, &ws, &sec, "Уроки").await;
    let lessons = field(
        &u,
        &ws,
        &lessons,
        json!({ "type": "core.date", "title": "Когда" }),
    )
    .await;
    let when = lessons["own"]["fields"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let items = u
        .post(
            &format!("/workspaces/{ws}/collections/{}/interfaces", id(&lessons)),
            json!({ "interface": "core.track_item", "revision": rev(&lessons), "roles": { "date": when } }),
        )
        .await
        .ok();
    add(
        &periods,
        json!({ "number": 1, "start": d(-3), "end": d(3) }),
    )
    .await;
    add(&items, json!({ "code": "G-01", "title": "Аккорды", "track": "guitar", "order": 1, "hours": "2", when.clone(): d(0) })).await;

    let plan = u.get(&format!("/workspaces/{ws}/course/day")).await.ok();
    assert_eq!(plan["week"]["record"]["fields"]["number"], 1, "{plan}");
    let group = plan["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["section"] == sec)
        .unwrap_or_else(|| panic!("no group of the section: {plan}"));
    assert_eq!(group["lessons"][0]["record"]["fields"]["code"], "G-01");
    assert_eq!(group["planned"], 2 * 3600);
}
