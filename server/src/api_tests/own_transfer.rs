//! Own tables in a workspace file (docs/056): a copy gets them with new IDs, its own
//! data tables, and references that lead to its own records.

use serde_json::json;

use super::own_tables::{field, id, start, table};
use super::transfer::{items, records};
use crate::testkit::TestApp;

#[tokio::test]
async fn a_copy_has_the_own_tables_with_new_ids() {
    let app = TestApp::new("own-copy").await;
    let (u, ws, sec) = start(&app).await;
    let people = table(&u, &ws, &sec, "People").await;
    field(
        &u,
        &ws,
        &people,
        json!({ "type": "core.text", "title": "Name" }),
    )
    .await;
    let posts = table(&u, &ws, &sec, "Posts").await;
    field(
        &u,
        &ws,
        &posts,
        json!({ "type": "core.ref", "title": "Person", "target": people["schema"] }),
    )
    .await;
    let al = u
        .post(
            &format!("/workspaces/{ws}/collections/{}/records", id(&people)),
            json!({ "fields": { "f1": "Al" } }),
        )
        .await
        .ok();
    let r = u
        .post(
            &format!("/workspaces/{ws}/collections/{}/records", id(&posts)),
            json!({ "fields": { "f1": al["id"] } }),
        )
        .await;
    assert_eq!(r.status, 201, "{}", r.body);

    let made = u
        .post(&format!("/workspaces/{ws}/copy"), json!({ "name": "Copy" }))
        .await;
    assert_eq!(made.status, 201, "{}", made.body);
    let copy = id(&made.body["workspace"]);
    let list = u.get(&format!("/workspaces/{copy}/collections")).await.ok();
    let find = |name: &str| {
        items(&list)
            .into_iter()
            .find(|c| c["name"] == name)
            .unwrap()
    };
    let (people2, posts2) = (find("People"), find("Posts"));
    assert_ne!(id(&people2), id(&people));
    assert_eq!(
        people2["schema"].as_str().unwrap(),
        format!("own.t{}", id(&people2).replace('-', ""))
    );
    assert_eq!(
        posts2["own"]["fields"][0]["target"], people2["schema"],
        "the reference leads to the copy's table"
    );

    let person = records(&u, &copy, &id(&people2)).await;
    let post = records(&u, &copy, &id(&posts2)).await;
    assert_eq!(person[0]["fields"]["f1"], "Al");
    assert_eq!(post[0]["fields"]["f1"], person[0]["id"]);

    // The copy's tables take new records and new fields of their own.
    let r = u
        .post(
            &format!("/workspaces/{copy}/collections/{}/records", id(&posts2)),
            json!({ "fields": { "f1": person[0]["id"] } }),
        )
        .await;
    assert_eq!(r.status, 201, "{}", r.body);
    let t = field(
        &u,
        &copy,
        &people2,
        json!({ "type": "core.date", "title": "Born" }),
    )
    .await;
    assert_eq!(t["own"]["fields"][1]["id"], "f2");
    assert_eq!(
        records(&u, &ws, &id(&posts)).await.len(),
        1,
        "the source is untouched"
    );
}

/// Own processes, actions and rules (docs/058) go into the copy with its new tables, and
/// work there.
#[tokio::test]
async fn a_copy_has_the_own_processes_buttons_and_rules() {
    use super::own_processes::{make, step, tasks, work};
    let app = TestApp::new("own-logic-copy").await;
    let (u, ws, sec) = start(&app).await;
    let t = tasks(&u, &ws, &sec).await;
    let p = make(&u, &ws, &t, work()).await;
    let log = table(&u, &ws, &sec, "Log").await;
    field(
        &u,
        &ws,
        &log,
        json!({ "type": "core.text", "title": "Note" }),
    )
    .await;
    let both = |s: &str| json!({ "ru": s, "en": s });
    let now = u
        .get(&format!("/workspaces/{ws}/collections/{}", id(&t)))
        .await
        .ok();
    let button = json!({ "title": both("Start"), "on": "record",
        "do": [{ "transition": { "process": p, "id": "start" }, "record": "@record" }] });
    let r = u
        .post(
            &format!("/workspaces/{ws}/collections/{}/own-actions", id(&t)),
            json!({ "revision": now["revision"], "action": button }),
        )
        .await;
    assert_eq!(r.status, 201, "{}", r.body);
    let a = r.body["actions"][0]["action"].as_str().unwrap().to_string();
    let rule = json!({ "title": both("Log"),
        "on": { "event": "record.created", "target": "tasks" },
        "do": [{ "create": "log", "fields": { "f1": "New: {record.f1}" } }] });
    let r = u
        .post(
            &format!("/workspaces/{ws}/sections/{sec}/own-rules"),
            json!({ "rule": rule, "targets": { "tasks": id(&t), "log": id(&log) } }),
        )
        .await;
    assert_eq!(r.status, 201, "{}", r.body);

    let made = u
        .post(&format!("/workspaces/{ws}/copy"), json!({ "name": "Copy" }))
        .await;
    assert_eq!(made.status, 201, "{}", made.body);
    let copy = id(&made.body["workspace"]);
    let list = u.get(&format!("/workspaces/{copy}/collections")).await.ok();
    let find = |name: &str| {
        items(&list)
            .into_iter()
            .find(|c| c["name"] == name)
            .unwrap()
    };
    let (t2, log2) = (find("Tasks"), find("Log"));
    let file = &t2["processes"][0]["def"]["file"];
    assert_eq!(
        file["requires"],
        json!([t2["schema"]]),
        "the process leads the copy's table"
    );
    let rules = u.get(&format!("/workspaces/{copy}/rules")).await.ok();
    assert_eq!(items(&rules)[0]["targets"]["log"], log2["id"]);

    let rec = u
        .post(
            &format!("/workspaces/{copy}/collections/{}/records", id(&t2)),
            json!({ "fields": { "f1": "Paint" } }),
        )
        .await
        .ok();
    assert_eq!(rec["fields"]["f2"], "new");
    let r = u
        .post(
            &format!("/workspaces/{copy}/records/{}/actions/{a}", id(&rec)),
            json!({ "revision": rec["revision"] }),
        )
        .await;
    assert_eq!(r.status, 200, "{}", r.body);
    step(&u, &copy, &rec, &p, "finish").await;
    let mut notes = Vec::new();
    for _ in 0..100 {
        notes = records(&u, &copy, &id(&log2)).await;
        if !notes.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
    }
    assert_eq!(
        notes[0]["fields"]["f1"], "New: Paint",
        "the rule runs in the copy"
    );
}
