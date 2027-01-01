//! A workspace leaves the packages (docs/076): every table becomes an own table with
//! the same IDs, records, processes, actions and rules; pages, «Сегодня», the day plan
//! and the calendar answer as before; a check changes nothing; a second run has nothing
//! to do.

use chrono::{Duration, SecondsFormat, Utc};
use serde_json::{json, Map, Value as Json};

use super::rights::id;
use super::today::add;
use crate::testkit::{today, Client, TestApp};

fn list(v: &Json) -> &Vec<Json> {
    v.as_array().unwrap()
}

/// What a person sees of the workspace: records of every table (user fields' values
/// read where they are), the data of every widget block, «Сегодня», the day plan and the
/// month of the plan.
pub(super) async fn seen(a: &Client<'_>, ws: &str) -> Json {
    let mut out = Map::new();
    for c in list(&a.get(&format!("/workspaces/{ws}/collections")).await.ok()) {
        let path = format!("/workspaces/{ws}/collections/{}/records", id(c));
        let recs = a.get(&path).await.ok();
        out.insert(format!("records {}", id(c)), recs["items"].clone());
    }
    for p in pages(a, ws).await {
        for (n, b) in list(&p["blocks"]).iter().enumerate() {
            if b.get("widget").is_none() && b.get("def").is_none() {
                continue;
            }
            let url = format!("/workspaces/{ws}/pages/{}/blocks/{n}/data", id(&p));
            out.insert(format!("block {} {n}", id(&p)), a.get(&url).await.ok());
        }
    }
    for path in ["today", "course/day", "course/calendar"] {
        let r = a.get(&format!("/workspaces/{ws}/{path}")).await;
        out.insert(path.to_string(), json!([r.status.as_u16(), r.body]));
    }
    let mut out = Json::Object(out);
    extra_in_fields(&mut out);
    out
}

/// A user field's value is read under `fields` once its table moved: everywhere a record
/// shows, both are read as one.
fn extra_in_fields(v: &mut Json) {
    match v {
        Json::Object(m) => {
            if let Some(Json::Object(e)) = m.remove("extra") {
                if let Some(Json::Object(f)) = m.get_mut("fields") {
                    f.extend(e);
                }
            }
            m.values_mut().for_each(extra_in_fields);
        }
        Json::Array(list) => list.iter_mut().for_each(extra_in_fields),
        _ => {}
    }
}

/// Where two answers differ, path by path. The clock of «Сегодня» (`now`) moves between
/// the two reads, so it is not compared.
fn diff(a: &Json, b: &Json, at: &str, out: &mut Vec<String>) {
    match (a, b) {
        (Json::Object(x), Json::Object(y)) => {
            for k in x.keys().chain(y.keys().filter(|k| !x.contains_key(*k))) {
                if k == "now" {
                    continue;
                }
                diff(
                    &x.get(k).cloned().unwrap_or(Json::Null),
                    &y.get(k).cloned().unwrap_or(Json::Null),
                    &format!("{at}.{k}"),
                    out,
                );
            }
        }
        (Json::Array(x), Json::Array(y)) if x.len() == y.len() => {
            for (n, (p, q)) in x.iter().zip(y).enumerate() {
                diff(p, q, &format!("{at}[{n}]"), out);
            }
        }
        _ if a != b => out.push(format!("{at}: {a} → {b}")),
        _ => {}
    }
}

pub(super) fn same(before: &Json, after: &Json, what: &str) {
    let mut out = Vec::new();
    diff(before, after, "", &mut out);
    out.truncate(12);
    assert!(out.is_empty(), "{what}:\n{}", out.join("\n"));
}

pub(super) async fn convert(a: &Client<'_>, ws: &str, name: &str, dry: bool) -> Json {
    a.post(
        &format!("/workspaces/{ws}/convert"),
        json!({ "name": name, "dry": dry }),
    )
    .await
    .ok()
}

/// Pages of every section.
async fn pages(a: &Client<'_>, ws: &str) -> Vec<Json> {
    let mut out = Vec::new();
    for s in list(&a.get(&format!("/workspaces/{ws}/sections")).await.ok()) {
        let path = format!("/workspaces/{ws}/sections/{}/pages", id(s));
        out.extend(list(&a.get(&path).await.ok()).iter().cloned());
    }
    out
}

pub(super) async fn collections(a: &Client<'_>, ws: &str) -> Vec<Json> {
    list(&a.get(&format!("/workspaces/{ws}/collections")).await.ok()).clone()
}

/// Every table is own and every block keeps what it shows: nothing names a package.
pub(super) async fn left_the_packages(a: &Client<'_>, ws: &str) {
    for c in collections(a, ws).await {
        assert!(c["schema"].as_str().unwrap().starts_with("own.t"), "{c}");
        for p in list(&c["processes"]).iter().chain(list(&c["actions"])) {
            assert!(p.get("def").is_some(), "{p}");
        }
    }
    for p in pages(a, ws).await {
        for b in list(&p["blocks"]) {
            let named = b["widget"]
                .as_str()
                .or(b["view"].as_str())
                .unwrap_or("core.");
            assert!(named.starts_with("core."), "{b}");
            assert!(b.get("form").is_none(), "{b}");
            for t in b["def"]["targets"].as_array().into_iter().flatten() {
                let r = t["requires"].as_str().unwrap();
                assert!(r.starts_with("core.") || r.starts_with("own.t"), "{t}");
            }
        }
        // The page saves as it is: its blocks pass the checks of the core.
        let url = format!("/workspaces/{ws}/pages/{}", id(&p));
        a.patch(
            &url,
            json!({ "revision": p["revision"], "blocks": p["blocks"] }),
        )
        .await
        .ok();
    }
}

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn find<'a>(colls: &'a [Json], sections: &Json, section: &str, name: &str) -> &'a Json {
    let sec = list(sections)
        .iter()
        .find(|s| s["name"] == section)
        .unwrap_or_else(|| panic!("no {section}"));
    colls
        .iter()
        .find(|c| c["name"] == name && c["section_id"] == sec["id"])
        .unwrap_or_else(|| panic!("no {name} in {section}"))
}

#[tokio::test]
async fn a_study_workspace_moves_and_reads_the_same() {
    let app = TestApp::new("convert-study").await;
    let a = app.user("AZ-00000001").await;
    let ws = id(&a
        .post(
            "/workspaces",
            json!({ "name": "Учеба", "template": "study.ort_ielts" }),
        )
        .await
        .ok());
    let colls = collections(&a, &ws).await;
    let sections = a.get(&format!("/workspaces/{ws}/sections")).await.ok();
    let c = |s: &str, n: &str| id(find(&colls, &sections, s, n));
    let d = |n: i64| (today() + Duration::days(n)).to_string();
    let days = json!(["mon", "tue", "wed", "thu", "fri", "sat", "sun"]);

    add(
        &a,
        &ws,
        &c("План", "Недели"),
        json!({ "number": 0, "start": d(-1), "end": d(5) }),
    )
    .await;
    let slot = add(&a, &ws, &c("ОРТ", "Шаблон дня"), json!({ "title": "Математика", "order": 1, "minutes": 120, "track": "ort_math", "from_week": 0, "to_week": 14, "days": days, "direction": "ort" })).await;
    let topics = c("ОРТ", "Темы");
    let topic = add(&a, &ws, &topics, json!({ "code": "OM-01", "title": "Дроби", "exam": "ort", "track": "ort_math", "order": 1, "start_week": 0, "end_week": 1, "hours": "2", "status": "todo" })).await;
    add(&a, &ws, &c("ОРТ", "Занятия"), json!({ "direction": "ort", "start": now(), "duration": 3600, "slot": id(&slot), "topic_ref": id(&topic), "kind": "practice" })).await;
    let test = add(&a, &ws, &c("ОРТ", "Тесты"), json!({ "code": "T-1", "title": "Пробник", "date": d(0), "exam": "ort", "status": "todo", "minutes": 30 })).await;
    add(&a, &ws, &c("ОРТ", "Ошибки"), json!({ "day": d(-1), "title": "Знак", "topic_ref": id(&topic), "test": id(&test), "cause": "misread" })).await;
    let task = add(
        &a,
        &ws,
        &c("Дела", "Обязанности"),
        json!({ "title": "Зарядка", "direction": "ort", "repeat": "day" }),
    )
    .await;
    a.put(
        &format!("/workspaces/{ws}/today/report"),
        json!({ "task": id(&task), "day": d(0), "fields": { "done": true } }),
    )
    .await
    .ok();

    // A user field with a value, and an important thing taken a step by its process.
    let topics_path = format!("/workspaces/{ws}/collections/{topics}");
    let coll = a.get(&topics_path).await.ok();
    a.post(
        &format!("{topics_path}/fields"),
        json!({ "revision": coll["revision"], "field": { "id": "source", "type": "core.text", "title": "Источник" } }),
    )
    .await
    .ok();
    let rec = a
        .get(&format!("/workspaces/{ws}/records/{}", id(&topic)))
        .await
        .ok();
    a.patch(
        &format!("/workspaces/{ws}/records/{}", id(&topic)),
        json!({ "revision": rec["revision"], "extra": { "source": "Учебник" } }),
    )
    .await
    .ok();
    let important = c("Дела", "Важные дела");
    let thing = add(&a, &ws, &important, json!({ "title": "Паспорт" })).await;
    let flow = a
        .get(&format!("/workspaces/{ws}/collections/{important}"))
        .await
        .ok()["processes"][0]["process"]
        .clone();
    assert_eq!(flow, "study.important_flow");
    let steps = format!("/workspaces/{ws}/records/{}/transitions", id(&thing));
    let thing = a
        .post(
            &steps,
            json!({ "process": flow, "transition": "start", "revision": thing["revision"] }),
        )
        .await
        .ok();

    // An archived section moves too, and comes back moved.
    let ielts = list(&sections)
        .iter()
        .find(|s| s["name"] == "IELTS")
        .map(id)
        .unwrap();
    let ielts_path = format!("/workspaces/{ws}/sections/{ielts}");
    a.post(&format!("{ielts_path}/archive"), json!({}))
        .await
        .ok();

    let before = seen(&a, &ws).await;
    let colls = collections(&a, &ws).await;
    let r = a
        .post(
            &format!("/workspaces/{ws}/convert"),
            json!({ "name": "Другое" }),
        )
        .await;
    assert_eq!(r.code(), "name_mismatch");

    // A check tells what would change and changes nothing.
    let check = convert(&a, &ws, "Учеба", true).await;
    assert_eq!(check["dry"], true);
    assert_eq!(check["tables"], colls.len());
    assert_eq!(check["processes"], 1);
    assert_eq!(check["sections"], 5);
    assert!(check["records"].as_u64().unwrap() >= 8, "{check}");
    assert_eq!(
        collections(&a, &ws).await,
        colls,
        "the check left the tables"
    );
    same(&before, &seen(&a, &ws).await, "the check");

    let done = convert(&a, &ws, "Учеба", false).await;
    assert_eq!(done, check_without_dry(&check));
    left_the_packages(&a, &ws).await;
    same(&before, &seen(&a, &ws).await, "people see what they saw");

    // IDs of fields stay; the user field is a field of the table now.
    let moved = a.get(&topics_path).await.ok();
    let ids: Vec<&str> = list(&moved["own"]["fields"])
        .iter()
        .map(|f| f["id"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&"code") && ids.contains(&"source"), "{ids:?}");
    assert_eq!(moved["fields"], json!([]));
    assert_eq!(moved["own"]["implements"], json!(["core.track_item"]));
    let rec = a
        .get(&format!("/workspaces/{ws}/records/{}", id(&topic)))
        .await
        .ok();
    assert_eq!(rec["fields"]["source"], "Учебник");

    // The process is the table's own and goes on from the state the record is in.
    let own = a
        .get(&format!("/workspaces/{ws}/collections/{important}"))
        .await
        .ok()["processes"][0]["process"]
        .clone();
    assert!(own.as_str().unwrap().starts_with("own.p"), "{own}");
    let closed = a
        .post(
            &steps,
            json!({ "process": own, "transition": "close", "revision": thing["revision"] }),
        )
        .await
        .ok();
    assert_eq!(closed["fields"]["state"], "closed");

    // New records go in with the same keys.
    add(&a, &ws, &topics, json!({ "code": "OM-02", "title": "Проценты", "exam": "ort", "track": "ort_math", "order": 2, "start_week": 0, "end_week": 1, "hours": "1", "status": "todo", "source": "Сайт" })).await;

    // «Сегодня», the stopwatch and the review of a test find the moved tables.
    a.put(
        &format!("/workspaces/{ws}/today/report"),
        json!({ "task": id(&task), "day": d(-1), "fields": { "done": true } }),
    )
    .await
    .ok();
    let sw_path = format!("/workspaces/{ws}/stopwatch");
    let sw = a.post(&sw_path, json!({ "task": id(&task) })).await.ok();
    let ws_id = ws.clone();
    app.state
        .db
        .write(move |tx| {
            tx.execute(
                "UPDATE stopwatches SET started_at = started_at - 600000 WHERE workspace_id = ?1",
                [ws_id],
            )?;
            Ok(())
        })
        .await
        .unwrap();
    let stopped = a
        .post(
            &format!("{sw_path}/stop"),
            json!({ "revision": sw["revision"], "duration": 300, "done": true }),
        )
        .await
        .ok();
    assert_eq!(stopped["session"]["record"]["fields"]["task"], task["id"]);
    assert_eq!(stopped["report"]["record"]["fields"]["done"], true);
    let weak = a
        .post(
            &format!("/workspaces/{ws}/course/weak"),
            json!({ "test": id(&test) }),
        )
        .await
        .ok();
    assert_eq!(weak[0]["topic"], id(&topic), "{weak}");

    a.post(&format!("{ielts_path}/restore"), json!({}))
        .await
        .ok();
    left_the_packages(&a, &ws).await;

    let again = convert(&a, &ws, "Учеба", false).await;
    assert_eq!(again["tables"], 0, "nothing is left to move: {again}");
    assert_eq!(again["pages"], 0);

    // Deleted for good like any other: its own tables and the old rows go.
    a.delete(&format!("/workspaces/{ws}"), json!({})).await.ok();
}

fn check_without_dry(check: &Json) -> Json {
    let mut c = check.clone();
    c["dry"] = json!(false);
    c
}

/// At start the server moves the workspaces left on packages by itself, archived ones too.
#[tokio::test]
async fn workspaces_left_move_at_start() {
    let app = TestApp::new("convert-left").await;
    let a = app.user("AZ-00000001").await;
    let mut made = Vec::new();
    for name in ["Живое", "Архив"] {
        let body = json!({ "name": name, "template": "study.ort_ielts" });
        made.push(id(&a.post("/workspaces", body).await.ok()));
    }
    let colls = collections(&a, &made[0]).await;
    let things = colls.iter().find(|c| c["name"] == "Важные дела").unwrap();
    add(&a, &made[0], &id(things), json!({ "title": "Паспорт" })).await;
    a.post(&format!("/workspaces/{}/archive", made[1]), json!({}))
        .await
        .ok();
    let before = seen(&a, &made[0]).await;

    let left = || crate::commands::convert::convert_left(&app.state.db, &app.state.registry);
    assert_eq!(left().await.unwrap(), (2, 0));
    left_the_packages(&a, &made[0]).await;
    same(
        &before,
        &seen(&a, &made[0]).await,
        "the live one reads the same",
    );

    a.post(&format!("/workspaces/{}/restore", made[1]), json!({}))
        .await
        .ok();
    left_the_packages(&a, &made[1]).await;
    assert_eq!(left().await.unwrap(), (0, 0), "nothing is left");
}
