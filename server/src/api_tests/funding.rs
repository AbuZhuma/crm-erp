//! «Финансирование и поступление» through the API (docs/034): the workspace template
//! makes its sections, records link to each other across them, a document keeps its
//! files, and deadlines show in «Сегодня» until a closing state.

use serde_json::{json, Value as Json};

use super::rights::id;
use crate::testkit::{Client, TestApp};

const PDF: &[u8] = b"%PDF-1.4\n% a scan\n";

struct Space {
    ws: String,
    sections: Vec<Json>,
    collections: Vec<Json>,
}

impl Space {
    /// The records path of the one collection of the section named `section`.
    fn records(&self, section: &str) -> String {
        let sec = self
            .sections
            .iter()
            .find(|s| s["name"] == section)
            .unwrap_or_else(|| panic!("no section {section}"));
        let c = self
            .collections
            .iter()
            .find(|c| c["section_id"] == sec["id"])
            .unwrap_or_else(|| panic!("no table in {section}"));
        format!("/workspaces/{}/collections/{}/records", self.ws, id(c))
    }
}

async fn funding(c: &Client<'_>) -> Space {
    let ws = c
        .post(
            "/workspaces",
            json!({ "name": "Funding", "template": "funding.funding" }),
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

async fn add(c: &Client<'_>, path: &str, fields: Json) -> Json {
    c.post(path, json!({ "fields": fields })).await.ok()
}

fn usd(amount: &str) -> Json {
    json!({ "amount": amount, "currency": "USD" })
}

#[tokio::test]
async fn the_funding_workspace_has_its_sections_and_tables() {
    let app = TestApp::new("funding-template").await;
    let a = app.user("AZ-00000001").await;
    let s = funding(&a).await;
    let names: Vec<&str> = s
        .sections
        .iter()
        .map(|x| x["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "Сегодня",
            "Программы",
            "Заявки",
            "Тексты для заявок",
            "Люди",
            "Обязательства",
            "Заявки на учёбу",
            "Экзамены",
            "Документы"
        ]
    );
    let mut schemas: Vec<&str> = s
        .collections
        .iter()
        .map(|c| c["schema"].as_str().unwrap())
        .collect();
    schemas.sort_unstable();
    assert_eq!(
        schemas,
        [
            "funding.admission",
            "funding.application",
            "funding.contact",
            "funding.document",
            "funding.exam",
            "funding.material",
            "funding.obligation",
            "funding.program"
        ]
    );

    // «Программы»: current, preparing, all.
    let programs = s
        .sections
        .iter()
        .find(|x| x["name"] == "Программы")
        .unwrap();
    let pages = a
        .get(&format!(
            "/workspaces/{}/sections/{}/pages",
            s.ws,
            id(programs)
        ))
        .await
        .ok();
    let page_names: Vec<&str> = pages
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(page_names, ["Актуальные", "Готовлю", "Все"]);
}

#[tokio::test]
async fn funding_records_link_across_sections_and_keep_files() {
    let app = TestApp::new("funding-records").await;
    let a = app.user("AZ-00000001").await;
    let s = funding(&a).await;

    let program = add(
        &a,
        &s.records("Программы"),
        json!({ "title": "Emergent Ventures", "kind": "grant", "state": "preparing", "amount": usd("5000"),
                "region": "kyrgyzstan", "tags": ["ai", "young"], "site": "https://example.org", "due": "2027-02-01" }),
    )
    .await;
    // An open choice takes a value of one's own; a link must look like one.
    assert_eq!(program["fields"]["region"], "kyrgyzstan");
    let bad = a
        .post(
            &s.records("Программы"),
            json!({ "fields": { "title": "X", "site": "example.org" } }),
        )
        .await;
    assert_eq!(bad.body["field"], "fields.site", "{}", bad.body);

    let application = add(
        &a,
        &s.records("Заявки"),
        json!({ "title": "EV 2027", "program": id(&program), "state": "draft", "requested": usd("5000") }),
    )
    .await;
    let contact = add(
        &a,
        &s.records("Люди"),
        json!({ "name": "Айбек", "role": "recommender", "program": id(&program), "email": "a@example.org" }),
    )
    .await;
    let admission = add(
        &a,
        &s.records("Заявки на учёбу"),
        json!({ "title": "KAUST", "school": "KAUST", "country": "saudi", "degree": "bachelor", "state": "watch", "fee": usd("0") }),
    )
    .await;
    add(
        &a,
        &s.records("Экзамены"),
        json!({ "title": "IELTS Academic", "kind": "ielts", "planned_on": "2027-06-20", "due": "2027-05-20", "state": "planned" }),
    )
    .await;
    add(
        &a,
        &s.records("Обязательства"),
        json!({ "title": "Отчёт", "application": id(&application), "due": "2027-09-01", "state": "open" }),
    )
    .await;
    add(
        &a,
        &s.records("Тексты для заявок"),
        json!({ "title": "Одной строкой", "kind": "one_line", "lang": "en", "approved": true, "body": "..." }),
    )
    .await;

    // A document: a recommendation for the admission, with two scans.
    let files = format!("/workspaces/{}/files", s.ws);
    let mut scans = Vec::new();
    for name in ["page1.pdf", "page2.pdf"] {
        let up = a.upload(&files, name, PDF).await;
        assert_eq!(up.status, 201, "{}", up.body);
        scans.push(up.body["id"].as_str().unwrap().to_string());
    }
    let doc = add(
        &a,
        &s.records("Документы"),
        json!({ "title": "Рекомендация", "kind": "recommendation", "admission": id(&admission),
                "contact": id(&contact), "file": scans, "state": "requested", "due": "2027-01-15" }),
    )
    .await;
    let kept: Vec<&str> = doc["fields"]["file"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["name"].as_str().unwrap())
        .collect();
    assert_eq!(kept, ["page1.pdf", "page2.pdf"]);
    let got = a.get(&format!("{files}/{}", scans[0])).await;
    assert_eq!(got.status, 200);
    assert_eq!(got.raw, PDF);

    // A link to a record of the wrong kind is refused.
    let wrong = a
        .post(
            &s.records("Документы"),
            json!({ "fields": { "title": "X", "admission": id(&program) } }),
        )
        .await;
    assert_eq!(wrong.body["field"], "fields.admission", "{}", wrong.body);
}

fn titles(list: &Json) -> Vec<&str> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|i| i["record"]["fields"]["title"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn funding_deadlines_show_in_today_until_a_closing_state() {
    let app = TestApp::new("funding-today").await;
    let a = app.user("AZ-00000001").await;
    let s = funding(&a).await;
    let day = "2027-01-10";
    let today = format!("/workspaces/{}/today?day={day}", s.ws);

    // Many old closed programs do not push the open ones out of the list.
    for n in 0..25 {
        add(
            &a,
            &s.records("Программы"),
            json!({ "title": format!("Старая {n}"), "state": "skipped", "due": "2026-06-01" }),
        )
        .await;
    }
    let program = add(
        &a,
        &s.records("Программы"),
        json!({ "title": "Программа", "state": "preparing", "due": "2027-01-09" }),
    )
    .await;
    let application = add(
        &a,
        &s.records("Заявки"),
        json!({ "title": "Заявка", "program": id(&program), "state": "draft", "due": "2027-01-12" }),
    )
    .await;
    let exam = add(
        &a,
        &s.records("Экзамены"),
        json!({ "title": "IELTS", "state": "planned", "planned_on": "2027-03-01", "due": "2027-01-15" }),
    )
    .await;
    for (section, title, state, due) in [
        ("Заявки на учёбу", "Вуз", "watch", "2027-01-13"),
        ("Документы", "Паспорт", "needed", "2027-01-11"),
        ("Обязательства", "Отчёт", "open", "2027-01-20"),
    ] {
        let mut f = json!({ "title": title, "state": state, "due": due });
        if section == "Заявки на учёбу" {
            f["school"] = json!("Вуз");
        }
        add(&a, &s.records(section), f).await;
    }
    // Beyond the 14 days of «Сегодня».
    add(
        &a,
        &s.records("Документы"),
        json!({ "title": "Далеко", "state": "needed", "due": "2027-03-01" }),
    )
    .await;

    let d = a.get(&today).await.ok();
    let mut shown = titles(&d["deadlines"]);
    shown.sort_unstable();
    assert_eq!(
        shown,
        ["IELTS", "Вуз", "Заявка", "Отчёт", "Паспорт", "Программа"],
        "{}",
        d["deadlines"]
    );

    // A closing state takes a deadline away: submitted, registered, applied.
    for (rec, state) in [
        (&application, "submitted"),
        (&exam, "registered"),
        (&program, "applied"),
    ] {
        a.patch(
            &format!("/workspaces/{}/records/{}", s.ws, id(rec)),
            json!({ "revision": rec["revision"], "fields": { "state": state } }),
        )
        .await
        .ok();
    }
    let d = a.get(&today).await.ok();
    let mut shown = titles(&d["deadlines"]);
    shown.sort_unstable();
    assert_eq!(shown, ["Вуз", "Отчёт", "Паспорт"], "{}", d["deadlines"]);
}
