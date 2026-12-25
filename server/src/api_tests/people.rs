//! «Сотрудники» through the API (docs/023, 6.4): departments, an employee through the
//! «Employment» process, the link to a member by abuzhuma login, and people counted by
//! department.

use serde_json::{json, Value as Json};

use super::rights::{id, VIEWER};
use crate::testkit::{Client, TestApp};

const WORK: &str = "people.work";
const LINK: &str = "people.link_member";

struct Staff {
    ws: String,
    employees: String,
    departments: String,
    page: Json,
}

async fn staff(a: &Client<'_>) -> Staff {
    let ws = id(&a.post("/workspaces", json!({ "name": "Firm" })).await.ok());
    let made = a
        .post(
            &format!("/workspaces/{ws}/sections/from-template"),
            json!({ "template": "people.staff" }),
        )
        .await
        .ok();
    let coll = |key: &str| {
        let c = made["collections"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["schema"] == key)
            .unwrap();
        id(c)
    };
    Staff {
        employees: coll("people.employee"),
        departments: coll("people.department"),
        // The overview page with the counts (docs/032).
        page: made["pages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == "Обзор")
            .unwrap()
            .clone(),
        ws,
    }
}

async fn add(a: &Client<'_>, ws: &str, coll: &str, fields: Json) -> Json {
    a.post(
        &format!("/workspaces/{ws}/collections/{coll}/records"),
        json!({ "fields": fields }),
    )
    .await
    .ok()
}

async fn take(
    a: &Client<'_>,
    ws: &str,
    r: &Json,
    transition: &str,
    comment: Option<&str>,
) -> crate::testkit::Resp {
    let mut body = json!({ "process": WORK, "transition": transition, "revision": r["revision"] });
    if let Some(c) = comment {
        body["comment"] = json!(c);
    }
    a.post(
        &format!("/workspaces/{ws}/records/{}/transitions", id(r)),
        body,
    )
    .await
}

#[tokio::test]
async fn an_employee_is_hired_linked_and_leaves() {
    let app = TestApp::new("people-work").await;
    let a = app.user("AZ-00000001").await;
    let s = staff(&a).await;
    let ws = &s.ws;
    let (_b, b_id) = app.join(&a, ws, "AZ-00000002", &[VIEWER], &[]).await;
    let dev = add(&a, ws, &s.departments, json!({ "name": "Разработка" })).await;
    let back = add(
        &a,
        ws,
        &s.departments,
        json!({ "name": "Бэкенд", "parent": id(&dev) }),
    )
    .await;
    assert_eq!(back["fields"]["parent"], id(&dev));

    let emp = add(
        &a,
        ws,
        &s.employees,
        json!({ "name": "Борис", "department": id(&back), "account": " AZ-00000002 " }),
    )
    .await;
    assert_eq!(emp["fields"]["state"], "candidate");
    let hired = take(&a, ws, &emp, "hire", None).await.ok();
    assert_eq!(hired["fields"]["state"], "working");
    assert!(hired["fields"]["hired"].is_string(), "{hired}");

    // The login names a member of the workspace, in any case.
    let run = format!("/workspaces/{ws}/records/{}/actions/{LINK}", id(&emp));
    let linked = a.post(&run, json!({})).await;
    assert_eq!(linked.status, 200, "{}", linked.body);
    let now = a
        .get(&format!("/workspaces/{ws}/records/{}", id(&emp)))
        .await
        .ok();
    assert_eq!(now["fields"]["member"], json!(b_id));

    // Nobody with that login: nothing changes.
    let stranger = add(
        &a,
        ws,
        &s.employees,
        json!({ "name": "Гость", "account": "az-00000009" }),
    )
    .await;
    let run2 = format!("/workspaces/{ws}/records/{}/actions/{LINK}", id(&stranger));
    let none = a.post(&run2, json!({})).await;
    assert_eq!(
        (none.status.as_u16(), none.code()),
        (422, "member_not_found"),
        "{}",
        none.body
    );
    assert_eq!(none.body["field"], "account");
    let same = a
        .get(&format!("/workspaces/{ws}/records/{}", id(&stranger)))
        .await
        .ok();
    assert!(same["fields"]["member"].is_null());
    assert_eq!(same["revision"], stranger["revision"]);

    // Who left is read-only and has no link button; coming back needs a comment.
    let left = take(&a, ws, &now, "dismiss", None).await.ok();
    assert_eq!(left["fields"]["state"], "left");
    assert!(left["fields"]["left_on"].is_string());
    let edit = a
        .patch(
            &format!("/workspaces/{ws}/records/{}", id(&left)),
            json!({ "revision": left["revision"], "fields": { "phone": "+996" } }),
        )
        .await;
    assert_eq!(edit.status.as_u16() / 100, 4, "{}", edit.body);
    let blocked = a.post(&run, json!({})).await;
    assert_eq!(blocked.code(), "action_blocked", "{}", blocked.body);
    let silent = take(&a, ws, &left, "rehire", None).await;
    assert_eq!(silent.status.as_u16() / 100, 4, "{}", silent.body);
    let back_again = take(&a, ws, &left, "rehire", Some("Вернулся")).await.ok();
    assert_eq!(back_again["fields"]["state"], "working");
}

#[tokio::test]
async fn people_are_counted_by_department() {
    let app = TestApp::new("people-chart").await;
    let a = app.user("AZ-00000001").await;
    let s = staff(&a).await;
    let ws = &s.ws;
    let sales = id(&add(&a, ws, &s.departments, json!({ "name": "Продажи" })).await);
    let dev = id(&add(&a, ws, &s.departments, json!({ "name": "Разработка" })).await);
    for (name, dept) in [
        ("Айбек", &dev),
        ("Нур", &dev),
        ("Эля", &sales),
        ("Тимур", &dev),
    ] {
        let e = add(
            &a,
            ws,
            &s.employees,
            json!({ "name": name, "department": dept }),
        )
        .await;
        take(&a, ws, &e, "hire", None).await.ok();
    }
    add(
        &a,
        ws,
        &s.employees,
        json!({ "name": "Кандидат", "department": &sales }),
    )
    .await;
    add(&a, ws, &s.employees, json!({ "name": "Без отдела" })).await;

    let block = |n: usize| format!("/workspaces/{ws}/pages/{}/blocks/{n}/data", id(&s.page));
    let number = a.get(&block(0)).await.ok();
    assert_eq!(
        number["series"][0]["result"]["series"][0]["points"][0]["v"], "4",
        "{number}"
    );
    let chart = a.get(&block(1)).await.ok();
    let points = &chart["series"][0]["result"]["series"][0]["points"];
    assert_eq!(
        points,
        &json!([{ "x": dev, "v": "3" }, { "x": sales, "v": "1" }]),
        "{chart}"
    );
}
