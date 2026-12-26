//! A workspace and its copy from a file (docs/046): the same structure and values under
//! new IDs, and not one old ID left anywhere.

use serde_json::{json, Value as Json};

use super::rights::id;
use super::transfer::{coll_of, export, filled, import, items, records, PDF};
use crate::testkit::TestApp;

async fn ids_and_text(app: &TestApp, ws: &str) -> (Vec<String>, String) {
    let ws = ws.to_string();
    app.state
        .db
        .read(move |c| {
            let mut ids = Vec::new();
            let mut text = String::new();
            for t in crate::db::transfer::TABLES {
                for row in crate::db::transfer::rows(c, t, &ws)? {
                    ids.push(row["id"].as_str().unwrap_or_default().to_string());
                    text += &Json::Object(row).to_string();
                }
            }
            let mut stmt = c.prepare("SELECT table_name FROM schema_tables")?;
            let tables: Vec<String> = stmt
                .query_map([], |r| r.get(0))?
                .collect::<Result<_, _>>()?;
            for t in tables {
                let mut stmt =
                    c.prepare(&format!("SELECT id FROM \"{t}\" WHERE workspace_id = ?1"))?;
                for r in stmt.query_map([&ws], |r| r.get::<_, String>(0))? {
                    ids.push(r?);
                }
                let mut stmt = c.prepare(&format!("SELECT * FROM \"{t}\" WHERE workspace_id = ?1"))?;
                let n = stmt.column_count();
                let mut rows = stmt.query([&ws])?;
                while let Some(r) = rows.next()? {
                    for i in 0..n {
                        if let rusqlite::types::ValueRef::Text(b) = r.get_ref(i)? {
                            text += &String::from_utf8_lossy(b);
                            text.push('\n');
                        }
                    }
                }
            }
            for sql in [
                "SELECT payload FROM jobs WHERE workspace_id = ?1",
                "SELECT coalesce(after, '') || coalesce(meta, '') || entity_id FROM changes WHERE workspace_id = ?1",
            ] {
                let mut stmt = c.prepare(sql)?;
                for r in stmt.query_map([&ws], |r| r.get::<_, String>(0))? {
                    text += &r?;
                }
            }
            ids.push(ws.clone());
            ids.retain(|i| !i.is_empty());
            Ok((ids, text))
        })
        .await
        .unwrap()
}

async fn count(app: &TestApp, sql: &'static str, ws: &str) -> i64 {
    let ws = ws.to_string();
    app.state
        .db
        .read(move |c| Ok(c.query_row(sql, [&ws], |r| r.get(0))?))
        .await
        .unwrap()
}

/// The requests section with a member field, a file field and records of two people:
/// a draft with a scan, a paid request with its payment, one in the trash.
#[tokio::test]
async fn a_workspace_comes_back_from_its_file_with_new_ids() {
    let app = TestApp::new("transfer-round-trip").await;
    let a = app.user("AZ-00000001").await;
    let (s, _) = filled(&app, &a).await;
    let file = export(&a, &s.ws).await;

    let done = import(&a, &file, "Копия").await;
    assert_eq!(done.status, 201, "{}", done.body);
    let ws = id(&done.body["workspace"]);
    assert_ne!(ws, s.ws);
    assert_eq!(done.body["workspace"]["name"], "Копия");
    assert_eq!(done.body["records"], 4, "the trash comes along");
    assert_eq!(done.body["files"], 1);
    assert_eq!(done.body["cleared"], json!([]));

    // The same structure.
    let names = |v: Json| {
        items(&v)
            .iter()
            .map(|x| x["name"].clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(a.get(&format!("/workspaces/{ws}/sections")).await.ok()),
        names(a.get(&format!("/workspaces/{}/sections", s.ws)).await.ok())
    );
    let requests = coll_of(&a, &ws, "requests.request").await;
    let payments = coll_of(&a, &ws, "requests.payment").await;
    let fields = a
        .get(&format!("/workspaces/{ws}/collections/{requests}"))
        .await
        .ok()["fields"]
        .clone();
    assert_eq!(fields.as_array().unwrap().len(), 2, "user fields: {fields}");

    // The same values; links lead inside the copy; people's values are the loader's.
    let list = records(&a, &ws, &requests).await;
    let mut titles: Vec<&str> = list
        .iter()
        .map(|r| r["fields"]["title"].as_str().unwrap())
        .collect();
    titles.sort_unstable();
    assert_eq!(titles, ["Оплачено", "Черновик"]);
    let members = a.get(&format!("/workspaces/{ws}/members")).await.ok();
    let members = items(&members);
    assert_eq!(members.len(), 1, "only the one who loaded it");
    let me = id(&members[0]);
    let draft = list
        .iter()
        .find(|r| r["fields"]["title"] == "Черновик")
        .unwrap();
    assert_eq!(draft["extra"]["who"], me);
    assert_eq!(draft["owner"], me);
    let paid = list
        .iter()
        .find(|r| r["fields"]["title"] == "Оплачено")
        .unwrap();
    assert_eq!(paid["fields"]["status"], "paid");
    let payment = &records(&a, &ws, &payments).await[0];
    assert_eq!(payment["fields"]["request"], paid["id"]);

    // The file is the copy's own.
    let scan = &draft["extra"]["scan"][0];
    let got = a.get(&format!("/workspaces/{ws}/files/{}", id(scan))).await;
    assert_eq!((got.status.as_u16(), got.raw.as_slice()), (200, PDF));

    // The journal starts anew; the draft's timed step is in the queue again.
    let journal = a
        .get(&format!("/workspaces/{ws}/changes?since=0"))
        .await
        .ok();
    let journal = items(&journal);
    assert_eq!(journal.len(), 1, "{journal:?}");
    assert_eq!(journal[0]["op"], "create");
    let steps = "SELECT COUNT(*) FROM jobs WHERE workspace_id = ?1 AND kind = 'step'";
    assert_eq!(count(&app, steps, &ws).await, 1);

    // Not one old ID is left anywhere in the copy.
    let (old, _) = ids_and_text(&app, &s.ws).await;
    let (_, text) = ids_and_text(&app, &ws).await;
    assert!(old.len() > 10, "{old:?}");
    for o in &old {
        assert!(!text.contains(o.as_str()), "old ID {o} is in the copy");
    }
}
