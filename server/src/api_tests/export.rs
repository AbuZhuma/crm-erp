//! Exports of analytics through the API (docs/027): a block and a result of the analytics
//! screen as CSV, a page as an Excel file, with the numbers of the data API.

use std::io::Read;

use serde_json::json;

use super::rights::id;
use super::today::{add, prep};
use crate::testkit::{Client, Resp, TestApp};

fn text(r: Resp) -> String {
    assert!(r.status.is_success(), "{} {}", r.status, r.body);
    String::from_utf8(r.raw).unwrap()
}

fn lines(csv: &str) -> Vec<&str> {
    csv.trim_start_matches('\u{feff}').lines().collect()
}

/// The page «Время и цели» and the place of a widget on it.
async fn block(a: &Client<'_>, ws: &str, section: &str, widget: &str) -> (String, usize) {
    let pages = a
        .get(&format!("/workspaces/{ws}/sections/{section}/pages"))
        .await
        .ok();
    let page = pages
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "Время и цели")
        .unwrap();
    let blocks = page["blocks"].as_array().unwrap();
    let n = blocks
        .iter()
        .position(|b| super::copy_of(a.app, b, widget))
        .unwrap();
    (id(page).to_string(), n)
}

/// A part of the Excel file, as text.
fn part(xlsx: &[u8], name: &str) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(xlsx)).unwrap();
    let mut out = String::new();
    zip.by_name(name).unwrap().read_to_string(&mut out).unwrap();
    out
}

#[tokio::test]
async fn blocks_pages_and_questions_go_to_files() {
    let app = TestApp::new("export_analytics").await;
    let a = app.user("AZ-00000001").await;
    let s = prep(&a).await;
    let ws = &s.ws;
    let sessions = s.coll("Расписание", "study.session");
    let goals = s.coll("Расписание", "study.goal");
    for (start, duration, direction) in [
        ("2026-12-08T09:00:00Z", 3600, "ort"),
        ("2026-12-14T09:00:00Z", 5400, "ort"),
        ("2026-12-15T09:00:00Z", 1800, "ielts"),
    ] {
        add(
            &a,
            ws,
            &sessions,
            json!({ "start": start, "duration": duration, "direction": direction }),
        )
        .await;
    }
    add(
        &a,
        ws,
        &goals,
        json!({ "metric": "time_total", "value": "10", "period": "week" }),
    )
    .await;
    let section = s.section("Обзор");
    let week = "from=2026-12-14&to=2026-12-20";

    // One value: the week, the week before and the goal, time as hours and minutes.
    let (page, n) = block(&a, ws, &section, "study.time_number").await;
    let url = format!("/workspaces/{ws}/pages/{page}/blocks/{n}");
    let data = a.get(&format!("{url}/data?{week}")).await.ok();
    assert_eq!(
        data["series"][0]["result"]["series"][0]["points"][0]["v"],
        "7200"
    );
    let r = a.get(&format!("{url}/export?{week}")).await;
    assert_eq!(r.headers["content-type"], "text/csv; charset=utf-8");
    let disposition = r.headers["content-disposition"]
        .to_str()
        .unwrap()
        .to_string();
    assert!(disposition.contains("filename*=UTF-8''"), "{disposition}");
    let csv = text(r);
    let rows = lines(&csv);
    assert_eq!(
        rows[0],
        "Показатель,Значение,Значение (прошлый период 07.12.2026 – 13.12.2026),Цель"
    );
    assert!(rows[1].ends_with(",2:00,1:00,10:00"), "{csv}");

    // Groups by week: a row per week with its last day, a column per direction.
    let (_, n) = block(&a, ws, &section, "study.time_stacked").await;
    let url = format!("/workspaces/{ws}/pages/{page}/blocks/{n}/export");
    let csv = text(a.get(&format!("{url}?from=2026-12-07&to=2026-12-20")).await);
    assert_eq!(
        lines(&csv),
        [
            "С,По,ОРТ,IELTS",
            "2026-12-07,2026-12-13,1:00,0:00",
            "2026-12-14,2026-12-20,1:30,0:30"
        ],
        "{csv}"
    );

    // Plan and fact of duties: by direction, the total, missed and left for today.
    let (_, n) = block(&a, ws, &section, "today.plan_fact").await;
    let url = format!("/workspaces/{ws}/pages/{page}/blocks/{n}/export");
    let csv = text(a.get(&url).await);
    assert!(
        csv.contains("Запланировано,Выполнено,\"Выполнено, %\""),
        "{csv}"
    );
    assert!(csv.contains("\r\nИтого,0,0,"), "{csv}");

    // The report builder: a question in the body, its name in the address.
    let q = json!({ "op": "sum", "field": "duration", "date": "start", "by": "direction", "from": "2026-12-01", "to": "2026-12-31" });
    let r = a
        .post(
            &format!("/workspaces/{ws}/collections/{sessions}/query/export?title=Время"),
            q.clone(),
        )
        .await;
    let csv = text(r);
    assert_eq!(lines(&csv)[0], "Направление,Время", "{csv}");
    assert!(csv.contains("\r\nОРТ,2:30\r\n"), "{csv}");
    assert!(csv.contains("\r\nIELTS,0:30\r\n"), "{csv}");

    // The page: a summary and a sheet per block with numbers, numbers as numbers.
    let r = a
        .get(&format!("/workspaces/{ws}/pages/{page}/export?{week}"))
        .await;
    assert_eq!(
        r.headers["content-type"],
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
    );
    assert!(r.status.is_success(), "{}", r.status);
    let book = part(&r.raw, "xl/workbook.xml");
    let sheets = book.matches("<sheet ").count();
    assert!(book.contains("name=\"Сводка\""), "{book}");
    // Every block of the page has numbers.
    let blocks = 13;
    assert_eq!(sheets, 1 + blocks, "{book}");
    let strings = part(&r.raw, "xl/sharedStrings.xml");
    assert!(strings.contains("Время и цели"), "the page in the summary");
    assert!(strings.contains("14.12.2026 – 20.12.2026"), "its range");
    // The first block's sheet: 2 hours as a fraction of a day.
    let first = part(&r.raw, "xl/worksheets/sheet2.xml");
    assert!(first.contains("<v>0.08333333333333333</v>"), "{first}");

    // Not a widget with numbers; not a member.
    let r = a
        .get(&format!("/workspaces/{ws}/pages/{page}/blocks/99/export"))
        .await;
    assert_eq!(r.code(), "not_found");
    let stranger = app.user("AZ-00000009").await;
    let r = stranger
        .get(&format!("/workspaces/{ws}/pages/{page}/export"))
        .await;
    assert!(!r.status.is_success());
    let r = stranger
        .post(
            &format!("/workspaces/{ws}/collections/{sessions}/query/export"),
            q,
        )
        .await;
    assert!(!r.status.is_success());
}

#[tokio::test]
async fn a_table_goes_to_excel_with_numbers_kept() {
    let app = TestApp::new("export_table_xlsx").await;
    let a = app.user("AZ-00000001").await;
    let s = prep(&a).await;
    let ws = &s.ws;
    let sessions = s.coll("Расписание", "study.session");
    for (start, duration, direction) in [
        ("2026-12-14T09:00:00Z", 5400, "ort"),
        ("2026-12-15T09:00:00Z", 1800, "ielts"),
    ] {
        add(
            &a,
            ws,
            &sessions,
            json!({ "start": start, "duration": duration, "direction": direction }),
        )
        .await;
    }
    let url = format!("/workspaces/{ws}/collections/{sessions}/export");

    let r = a
        .get(&format!(
            "{url}?format=xlsx&columns=direction,duration&f.direction=eq:ort"
        ))
        .await;
    assert!(r.status.is_success(), "{} {}", r.status, r.body);
    assert_eq!(
        r.headers["content-type"],
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
    );
    assert!(r.headers["content-disposition"]
        .to_str()
        .unwrap()
        .contains(".xlsx"));
    let strings = part(&r.raw, "xl/sharedStrings.xml");
    assert!(strings.contains("ОРТ"), "choices by title: {strings}");
    assert!(!strings.contains("IELTS"), "the filter holds: {strings}");
    let sheet = part(&r.raw, "xl/worksheets/sheet1.xml");
    // 1.5 hours as a fraction of a day, a number Excel counts with.
    assert!(sheet.contains("<v>0.0625</v>"), "{sheet}");

    let wrong = a.get(&format!("{url}?format=pdf")).await;
    assert_eq!(
        (wrong.status.as_u16(), wrong.code()),
        (400, "unknown_format")
    );
}
