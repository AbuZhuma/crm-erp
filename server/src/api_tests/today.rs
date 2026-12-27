//! «Сегодня», workspace templates and CSV through the API (docs/023): a workspace made
//! from «Подготовка к ОРТ, IELTS, SAT», the day from its tables, one report per task and
//! day, and the dictionary as CSV for Anki without fields one may not read.

use axum::http::Method;
use chrono::{Duration, NaiveDate};
use serde_json::{json, Value as Json};

use super::rights::{id, VIEWER};
use crate::testkit::{Client, TestApp};

pub(super) struct Space {
    pub ws: String,
    sections: Vec<Json>,
    collections: Vec<Json>,
}

impl Space {
    /// The ID of the section named `name`.
    pub fn section(&self, name: &str) -> String {
        let s = self
            .sections
            .iter()
            .find(|s| s["name"] == name)
            .unwrap_or_else(|| panic!("no section {name}"));
        id(s)
    }

    /// The collection of `schema` in the section named `section`.
    pub fn coll(&self, section: &str, schema: &str) -> String {
        let sec = self
            .sections
            .iter()
            .find(|s| s["name"] == section)
            .unwrap_or_else(|| panic!("no section {section}"));
        let c = self
            .collections
            .iter()
            .find(|c| c["section_id"] == sec["id"] && c["schema"] == schema)
            .unwrap_or_else(|| panic!("no {schema} in {section}"));
        id(c)
    }
}

pub(super) async fn prep(c: &Client<'_>) -> Space {
    let ws = c
        .post(
            "/workspaces",
            json!({ "name": "Prep", "template": "study.prep" }),
        )
        .await
        .ok();
    let ws = id(&ws);
    let sections = c.get(&format!("/workspaces/{ws}/sections")).await.ok();
    let collections = c.get(&format!("/workspaces/{ws}/collections")).await.ok();
    Space {
        sections: sections.as_array().unwrap().clone(),
        collections: collections.as_array().unwrap().clone(),
        ws,
    }
}

pub(super) async fn add(c: &Client<'_>, ws: &str, coll: &str, fields: Json) -> Json {
    c.post(
        &format!("/workspaces/{ws}/collections/{coll}/records"),
        json!({ "fields": fields }),
    )
    .await
    .ok()
}

fn day(s: &Json) -> NaiveDate {
    NaiveDate::parse_from_str(s.as_str().unwrap(), "%Y-%m-%d").unwrap()
}

fn titles(list: &Json) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|i| {
            i["record"]["fields"]["title"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        })
        .collect()
}

#[tokio::test]
async fn a_workspace_starts_from_its_template() {
    let app = TestApp::new("space-template").await;
    let a = app.user("AZ-00000001").await;
    let s = prep(&a).await;
    let names: Vec<&str> = s
        .sections
        .iter()
        .map(|x| x["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "Сегодня",
            "Расписание",
            "ОРТ",
            "IELTS",
            "SAT",
            "Кыргызский",
            "Школа и экстернат",
            "Rust",
            "Важные вещи",
            "Обзор"
        ]
    );
    // «Обзор» has no tables; its widgets look at the tables of other sections.
    let overview = s.sections.iter().find(|x| x["name"] == "Обзор").unwrap();
    let pages = a
        .get(&format!(
            "/workspaces/{}/sections/{}/pages",
            s.ws,
            id(overview)
        ))
        .await
        .ok();
    let blocks = &pages[0]["blocks"];
    let chart = blocks
        .as_array()
        .unwrap()
        .iter()
        .find(|b| super::copy_of(&app, b, "study.mistakes_chart"))
        .unwrap();
    assert_eq!(chart["targets"]["ort"], s.coll("ОРТ", "study.mistake"));
    assert_eq!(
        chart["targets"]["kyrgyz"],
        s.coll("Кыргызский", "study.mistake")
    );
    let ort = blocks
        .as_array()
        .unwrap()
        .iter()
        .find(|b| super::copy_of(&app, b, "study.ort_chart"))
        .unwrap();
    assert_eq!(ort["targets"]["mocks"], s.coll("ОРТ", "study.ort_mock"));
    let data = a
        .get(&format!(
            "/workspaces/{}/pages/{}/blocks/0/data",
            s.ws,
            id(&pages[0])
        ))
        .await
        .ok();
    assert!(data["series"][0]["result"].is_object(), "{data}");

    // Only into a workspace without sections; only a template that exists.
    let again = a
        .post(
            &format!("/workspaces/{}/template", s.ws),
            json!({ "template": "study.prep" }),
        )
        .await;
    assert_eq!(
        (again.status.as_u16(), again.code()),
        (409, "workspace_not_empty")
    );
    let empty = a.post("/workspaces", json!({ "name": "Empty" })).await.ok();
    let wrong = a
        .post(
            &format!("/workspaces/{}/template", id(&empty)),
            json!({ "template": "study.nope" }),
        )
        .await;
    assert_eq!(wrong.code(), "unknown_template");
    let made = a
        .post(
            &format!("/workspaces/{}/template", id(&empty)),
            json!({ "template": "study.prep" }),
        )
        .await
        .ok();
    assert_eq!(made["sections"].as_array().unwrap().len(), 10);

    // «Обзор» alone, later: its widgets find the tables made before, or are left out.
    let lone = a.post("/workspaces", json!({ "name": "Lone" })).await.ok();
    let lone = id(&lone);
    let from = format!("/workspaces/{lone}/sections/from-template");
    a.post(&from, json!({ "template": "study.ort" })).await.ok();
    let o = a
        .post(&from, json!({ "template": "study.overview" }))
        .await
        .ok();
    let blocks = o["pages"][0]["blocks"].as_array().unwrap();
    assert_eq!(blocks.len(), 1, "only the ORT tables exist");
    assert!(super::copy_of(&app, &blocks[0], "study.ort_chart"));
}

#[tokio::test]
async fn a_block_of_today_leaves_out_only_the_tables_it_shows() {
    let app = TestApp::new("today-skip").await;
    let a = app.user("AZ-00000001").await;
    let s = prep(&a).await;
    let today = s.sections.iter().find(|x| x["name"] == "Сегодня").unwrap();
    let pages = a
        .get(&format!(
            "/workspaces/{}/sections/{}/pages",
            s.ws,
            id(today)
        ))
        .await
        .ok();
    let page = &pages[0];
    let url = format!("/workspaces/{}/pages/{}", s.ws, id(page));
    let n = page["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .position(|b| super::copy_of(&app, b, "today.records"))
        .unwrap();
    let with_skip = |skip: Json| {
        let mut blocks = page["blocks"].clone();
        blocks[n]["skip"] = skip;
        json!({ "revision": page["revision"], "blocks": blocks })
    };
    let exams = s.coll("Расписание", "study.exam");
    let wrong = a.patch(&url, with_skip(json!([exams]))).await;
    assert_eq!(
        (wrong.status.as_u16(), wrong.code()),
        (422, "invalid_block"),
        "{}",
        wrong.body
    );
    let mistakes = s.coll("ОРТ", "study.mistake");
    let saved = a.patch(&url, with_skip(json!([mistakes]))).await.ok();
    assert_eq!(saved["blocks"][n]["skip"], json!([mistakes]));
    let kinds = a.get("/catalog").await.ok();
    let of_day = kinds["widget_kinds"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["id"] == "core.day_records")
        .unwrap();
    assert_eq!(of_day["reads"], json!(["core.dated"]));
}

#[tokio::test]
async fn today_shows_the_day_and_a_task_gets_one_report() {
    let app = TestApp::new("today-day").await;
    let a = app.user("AZ-00000001").await;
    let s = prep(&a).await;
    let ws = &s.ws;
    let tasks = s.coll("Расписание", "study.task");
    let first = a.get(&format!("/workspaces/{ws}/today")).await.ok();
    let today = day(&first["today"]);
    let yesterday = today - Duration::days(1);
    assert!(first["tasks"].as_array().unwrap().is_empty());
    assert!(first["sources"]
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["role"] == "report"));

    let math = add(&a, ws, &tasks, json!({ "title": "Математика", "direction": "ort", "repeat": "day", "start": "09:00", "end": "10:30" })).await;
    add(&a, ws, &tasks, json!({ "title": "Anki", "repeat": "day" })).await;
    let once = add(
        &a,
        ws,
        &tasks,
        json!({ "title": "Пробник", "repeat": format!("once:{yesterday}") }),
    )
    .await;
    add(
        &a,
        ws,
        &s.coll("ОРТ", "study.mistake"),
        json!({ "title": "Знак при переносе", "day": today.to_string(), "cause": "misread" }),
    )
    .await;
    add(
        &a,
        ws,
        &s.coll("Расписание", "study.exam"),
        json!({ "title": "ОРТ", "date": (today + Duration::days(30)).to_string() }),
    )
    .await;
    let items = s.coll("Важные вещи", "study.important");
    let soon = add(
        &a,
        ws,
        &items,
        json!({ "title": "Позвонить в школу", "due": (today + Duration::days(3)).to_string() }),
    )
    .await;
    add(
        &a,
        ws,
        &items,
        json!({ "title": "Далеко", "due": (today + Duration::days(40)).to_string() }),
    )
    .await;

    let d = a.get(&format!("/workspaces/{ws}/today")).await.ok();
    let task_titles: Vec<&str> = d["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["record"]["fields"]["title"].as_str().unwrap())
        .collect();
    assert_eq!(
        task_titles,
        ["Математика", "Anki"],
        "timed first, the one of yesterday left out"
    );
    assert_eq!(titles(&d["dated"]), ["Знак при переносе"]);
    assert_eq!(titles(&d["deadlines"]), ["Позвонить в школу"]);
    assert_eq!(titles(&d["countdowns"]), ["ОРТ"]);
    let past = a
        .get(&format!("/workspaces/{ws}/today?day={yesterday}"))
        .await
        .ok();
    assert!(past["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["record"]["id"] == once["id"]));

    // Marked twice: one report, the direction taken from the task.
    let path = format!("/workspaces/{ws}/today/report");
    let report = |fields: Json| {
        let body = json!({ "task": id(&math), "day": today.to_string(), "fields": fields });
        a.send(Method::PUT, &path, Some(body), None)
    };
    let r1 = report(json!({ "done": true, "fact": "Дроби" })).await.ok();
    let r2 = report(json!({ "done": false })).await.ok();
    assert_eq!(r1["record"]["id"], r2["record"]["id"]);
    assert_eq!(r2["record"]["fields"]["direction"], "ort");
    assert_eq!(r2["record"]["fields"]["fact"], "Дроби");
    let reports = s.coll("Расписание", "study.report");
    let all = a
        .get(&format!("/workspaces/{ws}/collections/{reports}/records"))
        .await
        .ok();
    assert_eq!(all["items"].as_array().unwrap().len(), 1);
    let d = a.get(&format!("/workspaces/{ws}/today")).await.ok();
    assert_eq!(d["tasks"][0]["report"]["record"]["fields"]["done"], false);

    // Two windows marking at once: still one report.
    let anki = d["tasks"][1]["record"]["id"].as_str().unwrap().to_string();
    let body = json!({ "task": anki, "day": today.to_string(), "fields": { "done": true } });
    let (x, y) = tokio::join!(
        a.send(Method::PUT, &path, Some(body.clone()), None),
        a.send(Method::PUT, &path, Some(body), None)
    );
    assert_eq!(x.ok()["record"]["id"], y.ok()["record"]["id"]);
    let all = a
        .get(&format!("/workspaces/{ws}/collections/{reports}/records"))
        .await
        .ok();
    assert_eq!(all["items"].as_array().unwrap().len(), 2);

    // Not ahead of today, not on a day the task does not happen.
    let put = |task: String, on: NaiveDate| {
        let body = json!({ "task": task, "day": on.to_string(), "fields": { "done": true } });
        a.send(Method::PUT, &path, Some(body), None)
    };
    let ahead = put(id(&math), today + Duration::days(1)).await;
    assert_eq!((ahead.status.as_u16(), ahead.code()), (409, "future_day"));
    let off = put(id(&once), today).await;
    assert_eq!(off.code(), "not_on_day");

    // A closed item leaves the deadlines.
    a.post(
        &format!("/workspaces/{ws}/records/{}/transitions", id(&soon)),
        json!({ "process": "study.important_flow", "transition": "close", "revision": soon["revision"] }),
    )
    .await
    .ok();
    let d = a.get(&format!("/workspaces/{ws}/today")).await.ok();
    assert!(
        d["deadlines"].as_array().unwrap().is_empty(),
        "{}",
        d["deadlines"]
    );
}

#[tokio::test]
async fn csv_has_a_format_for_anki_and_no_hidden_fields() {
    let app = TestApp::new("csv-export").await;
    let a = app.user("AZ-00000001").await;
    let s = prep(&a).await;
    let ws = &s.ws;
    let words = s.coll("IELTS", "study.word");
    add(
        &a,
        ws,
        &words,
        json!({ "word": "=cmd", "translation": "a;b", "example": "one\ntwo", "status": "known" }),
    )
    .await;
    add(
        &a,
        ws,
        &words,
        json!({ "word": "ubiquitous", "translation": "вездесущий", "status": "new" }),
    )
    .await;
    let url = format!("/workspaces/{ws}/collections/{words}/export");

    let anki = a.get(&format!("{url}?view=study.words&sort=word")).await;
    assert_eq!(anki.headers["content-type"], "text/csv; charset=utf-8");
    assert_eq!(
        anki.body.as_str().unwrap(),
        "'=cmd;\"a;b\";\"one\ntwo\"\r\nubiquitous;вездесущий;\r\n"
    );
    // The same format as a block keeps it (docs/070): columns, no header, its separator.
    let kept = a
        .get(&format!(
            "{url}?columns=word,translation,example&header=false&separator=;&sort=word"
        ))
        .await;
    assert_eq!(kept.body, anki.body);
    let r = a.get(&format!("{url}?separator=|")).await;
    assert_eq!(r.code(), "invalid_parameter");
    // Compressed, as a browser downloads it: the stream ends once.
    let (status, encoding, size) = a.get_gzip(&format!("{url}?view=study.words")).await;
    assert_eq!((status.as_u16(), encoding.as_deref()), (200, Some("gzip")));
    assert!(size > 0);
    let plain = a.get(&format!("{url}?f.status=eq:known")).await.ok();
    let plain = plain.as_str().unwrap();
    assert!(
        plain.starts_with("\u{feff}Слово,Перевод,Пример,Статус,Метки\r\n"),
        "{plain}"
    );
    assert!(plain.contains(",Знаю,"), "choices by title: {plain}");
    assert_eq!(
        plain.lines().count(),
        3,
        "header and one record over two lines"
    );

    // A reader without the translation: not in the file, and not to be asked for.
    let (b, b_id) = app.join(&a, ws, "AZ-00000002", &[VIEWER], &[]).await;
    a.post(
        &format!("/workspaces/{ws}/grants"),
        json!({ "subject": format!("member:{b_id}"), "permission": "field.read", "scope": format!("field:{words}:translation"), "effect": "deny" }),
    )
    .await
    .ok();
    let theirs = b.get(&url).await.ok();
    assert!(theirs
        .as_str()
        .unwrap()
        .starts_with("\u{feff}Слово,Пример,Статус,Метки\r\n"));
    let asked = b.get(&format!("{url}?columns=word,translation")).await;
    assert_eq!(
        (asked.status.as_u16(), asked.code()),
        (400, "unknown_field")
    );
    let wrong = a.get(&format!("{url}?f.nope=eq:1")).await;
    assert_eq!(wrong.code(), "unknown_field");
}
