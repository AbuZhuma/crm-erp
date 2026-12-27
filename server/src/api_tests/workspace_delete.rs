//! Deleting a workspace for good (docs/060): everything of it goes, nothing of others.

use serde_json::json;

use super::own_tables::{field, id, table};
use crate::testkit::TestApp;

const PDF: &[u8] = b"%PDF-1.4\n% a tiny test file\n";

/// Rows of `ws` left in any table that has a `workspace_id` column.
async fn rows_left(app: &TestApp, ws: &str) -> Vec<String> {
    let ws = ws.to_string();
    app.state
        .db
        .read(move |c| {
            let tables: Vec<String> = c
                .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")?
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let mut left = Vec::new();
            for t in tables {
                let has = c
                    .prepare(&format!(
                        "SELECT 1 FROM pragma_table_info('{t}') WHERE name = 'workspace_id'"
                    ))?
                    .exists([])?;
                let id_col = if t == "workspaces" {
                    "id"
                } else {
                    "workspace_id"
                };
                if !has && t != "workspaces" {
                    continue;
                }
                let n: i64 = c.query_row(
                    &format!("SELECT count(*) FROM \"{t}\" WHERE {id_col} = ?1"),
                    [&ws],
                    |r| r.get(0),
                )?;
                if n > 0 {
                    left.push(format!("{t}: {n}"));
                }
            }
            Ok(left)
        })
        .await
        .unwrap()
}

async fn table_exists(app: &TestApp, name: String) -> bool {
    app.state
        .db
        .read(move |c| {
            Ok(
                c.prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1")?
                    .exists([&name])?,
            )
        })
        .await
        .unwrap()
}

#[tokio::test]
async fn a_deleted_workspace_leaves_nothing_and_others_stay() {
    let app = TestApp::new("ws-delete").await;
    let a = app.user("AZ-00000001").await;
    let ws = a
        .post(
            "/workspaces",
            json!({ "name": "Учеба", "template": "study.ort_ielts" }),
        )
        .await
        .ok();
    let ws = id(&ws);
    let other = a
        .post(
            "/workspaces",
            json!({ "name": "Работа", "template": "study.ort_ielts" }),
        )
        .await
        .ok();
    let other = id(&other);
    for w in [&ws, &other] {
        let colls = a.get(&format!("/workspaces/{w}/collections")).await.ok();
        let weeks = colls
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["schema"] == "study.week")
            .unwrap();
        a.post(
            &format!("/workspaces/{w}/collections/{}/records", id(weeks)),
            json!({ "fields": { "number": 1, "start": "2026-12-28", "end": "2027-01-03" } }),
        )
        .await
        .ok();
    }
    // An own table with a record, a file, a member: all of them go with the workspace.
    let sec = a
        .post(
            &format!("/workspaces/{ws}/sections"),
            json!({ "name": "S" }),
        )
        .await
        .ok();
    let own = table(&a, &ws, &id(&sec), "Свои").await;
    let own = field(
        &a,
        &ws,
        &own,
        json!({ "type": "core.text", "title": "Имя" }),
    )
    .await;
    let name = own["own"]["fields"][0]["id"].as_str().unwrap().to_string();
    a.post(
        &format!("/workspaces/{ws}/collections/{}/records", id(&own)),
        json!({ "fields": { name: "x" } }),
    )
    .await
    .ok();
    let own_table = format!(
        "d_own__{}",
        own["schema"].as_str().unwrap().trim_start_matches("own.")
    );
    assert!(table_exists(&app, own_table.clone()).await);
    let up = a
        .upload(&format!("/workspaces/{ws}/files"), "a.pdf", PDF)
        .await;
    assert_eq!(up.status, 201, "{}", up.body);
    let dir = app.state.env().files.workspace_dir(&ws);
    assert!(dir.exists());
    let (b, _) = app.join(&a, &ws, "AZ-00000002", &["core.admin"], &[]).await;

    // Only the owner.
    let r = b.delete(&format!("/workspaces/{ws}"), json!({})).await;
    assert_eq!((r.status.as_u16(), r.code()), (403, "owner_only"));

    // One call, archived or not.
    let r = a.delete(&format!("/workspaces/{ws}"), json!({})).await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert_eq!(r.body["deleted"], true);
    assert_eq!(a.get(&format!("/workspaces/{ws}")).await.status, 404);
    assert_eq!(b.get(&format!("/workspaces/{ws}")).await.status, 404);
    assert_eq!(rows_left(&app, &ws).await, Vec::<String>::new());
    assert!(!table_exists(&app, own_table).await);
    assert!(!dir.exists());

    // The other workspace is whole.
    let colls = a
        .get(&format!("/workspaces/{other}/collections"))
        .await
        .ok();
    let weeks = colls
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["schema"] == "study.week")
        .unwrap();
    let list = a
        .get(&format!(
            "/workspaces/{other}/collections/{}/records",
            id(weeks)
        ))
        .await
        .ok();
    assert_eq!(list["items"].as_array().unwrap().len(), 1);
}
