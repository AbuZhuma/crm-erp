//! Rights and visibility through the API: hierarchy, grants, hidden fields
//! (docs/006, docs/013).

use serde_json::{json, Value as Json};

use crate::testkit::{Client, TestApp};

pub(super) const VIEWER: &str = "core.viewer";
pub(super) const EDITOR: &str = "core.editor";

pub(super) fn id(v: &Json) -> String {
    v["id"].as_str().unwrap().to_string()
}

fn titles(page: &Json) -> Vec<String> {
    let mut t: Vec<String> = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["fields"]["title"].as_str().unwrap().to_string())
        .collect();
    t.sort();
    t
}

/// Let `who` see the owner's records: without a position one sees only one's own.
pub(super) async fn sees_owner(a: &Client<'_>, ws: &str, who: &str) {
    let owner = id(&a.get(&format!("/workspaces/{ws}/members")).await.ok()[0]);
    a.post(
        &format!("/workspaces/{ws}/visibility"),
        json!({ "subject": format!("member:{who}"), "target": format!("member:{owner}"), "effect": "allow" }),
    )
    .await
    .ok();
}

async fn note(c: &Client<'_>, ws: &str, coll: &str, fields: Json) -> Json {
    c.post(
        &format!("/workspaces/{ws}/collections/{coll}/records"),
        json!({ "fields": fields }),
    )
    .await
    .ok()
}

#[tokio::test]
async fn a_boss_sees_down_the_tree_and_rules_change_it() {
    let app = TestApp::new("rights-tree").await;
    let a = app.user("AZ-00000001").await;
    let (ws, _, coll) = a.notes(&[]).await;
    let pos = format!("/workspaces/{ws}/positions");
    let boss = a.post(&pos, json!({ "name": "Boss" })).await.ok();
    let worker = a
        .post(&pos, json!({ "name": "Worker", "parent_id": boss["id"] }))
        .await
        .ok();
    let (b, b_id) = app
        .join(&a, &ws, "AZ-00000002", &[EDITOR], &[&id(&boss)])
        .await;
    let (c, c_id) = app
        .join(&a, &ws, "AZ-00000003", &[EDITOR], &[&id(&worker)])
        .await;
    let rb = note(&b, &ws, &coll, json!({ "title": "boss" })).await;
    note(&c, &ws, &coll, json!({ "title": "worker" })).await;
    note(&a, &ws, &coll, json!({ "title": "owner" })).await;

    let list = format!("/workspaces/{ws}/collections/{coll}/records");
    assert_eq!(
        titles(&a.get(&list).await.ok()),
        ["boss", "owner", "worker"]
    );
    assert_eq!(titles(&b.get(&list).await.ok()), ["boss", "worker"]);
    assert_eq!(titles(&c.get(&list).await.ok()), ["worker"]);
    let boss_rec = format!("/workspaces/{ws}/records/{}", id(&rb));
    assert_eq!(c.get(&boss_rec).await.status, 404);
    // Members are a directory: everyone sees everyone; visibility is about records.
    let members = c.get(&format!("/workspaces/{ws}/members")).await.ok();
    assert_eq!(members.as_array().unwrap().len(), 3);

    // Why not: the record's owner is above C. For C the record does not exist.
    let explain = format!(
        "/workspaces/{ws}/access/explain?member={c_id}&record={}",
        id(&rb)
    );
    assert_eq!(c.get(&explain).await.status, 404);
    let why = a.get(&explain).await.ok();
    assert_eq!(
        (
            why["visible"].as_bool(),
            why["owner_visible"]["reason"].as_str()
        ),
        (Some(false), Some("default"))
    );

    // A rule lets C see B; another hides C from B.
    let vis = format!("/workspaces/{ws}/visibility");
    a.post(&vis, json!({ "subject": format!("member:{c_id}"), "target": format!("member:{b_id}"), "effect": "allow" }))
        .await
        .ok();
    a.post(&vis, json!({ "subject": format!("position:{}", id(&boss)), "target": format!("subtree:{}", id(&worker)), "effect": "deny" }))
        .await
        .ok();
    assert_eq!(titles(&c.get(&list).await.ok()), ["boss", "worker"]);
    assert_eq!(titles(&b.get(&list).await.ok()), ["boss"]);
    let why = a.get(&explain).await.ok();
    assert_eq!(
        (
            why["visible"].as_bool(),
            why["owner_visible"]["reason"].as_str()
        ),
        (Some(true), Some("rule"))
    );
}

#[tokio::test]
async fn a_hidden_field_is_nowhere() {
    let app = TestApp::new("rights-field").await;
    let a = app.user("AZ-00000001").await;
    let (ws, _, coll) = a.notes(&[]).await;
    let (b, b_id) = app.join(&a, &ws, "AZ-00000002", &[VIEWER], &[]).await;
    let (e, e_id) = app.join(&a, &ws, "AZ-00000003", &[EDITOR], &[]).await;
    let grants = format!("/workspaces/{ws}/grants");
    let day = format!("field:{coll}:day");
    for (m, atom) in [(&b_id, "field.read"), (&e_id, "field.write")] {
        a.post(&grants, json!({ "subject": format!("member:{m}"), "permission": atom, "scope": day, "effect": "deny" }))
            .await
            .ok();
    }
    sees_owner(&a, &ws, &b_id).await;
    sees_owner(&a, &ws, &e_id).await;
    let rec = note(&a, &ws, &coll, json!({ "title": "t", "day": "2025-03-04" })).await;

    let one = b
        .get(&format!("/workspaces/{ws}/records/{}", id(&rec)))
        .await
        .ok();
    assert!(one["fields"].get("day").is_none(), "{one}");
    assert_eq!(one["fields"]["title"], "t");
    let list = format!("/workspaces/{ws}/collections/{coll}/records");
    let page = b.get(&list).await.ok();
    assert!(page["items"][0]["fields"].get("day").is_none());
    for q in ["f.day=notempty", "sort=day", "fields=day"] {
        let r = b.get(&format!("{list}?{q}")).await;
        assert_eq!(r.status, 400, "{q}: {}", r.body);
    }
    let journal = b
        .get(&format!("/workspaces/{ws}/changes?since=0"))
        .await
        .ok();
    let created = journal["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["entity_id"] == rec["id"])
        .cloned()
        .unwrap();
    assert!(created["after"]["fields"].get("day").is_none(), "{created}");
    // B is no access manager: the grants themselves are not in their journal.
    assert!(!journal.to_string().contains("\"grant\""));
    let history = b
        .get(&format!("/workspaces/{ws}/records/{}/history", id(&rec)))
        .await
        .ok();
    assert!(!history.to_string().contains("2025-03-04"));
    let doc = b.get("/discovery").await.ok();
    let props = &doc["components"]["schemas"][format!("Fields.{coll}")]["properties"];
    assert!(
        props.get("title").is_some() && props.get("day").is_none(),
        "{props}"
    );
    assert!(
        doc["paths"][&format!("/workspaces/{ws}/collections/{coll}/records")]
            .get("post")
            .is_none()
    );

    // E may read the field but not write it.
    let one = e
        .get(&format!("/workspaces/{ws}/records/{}", id(&rec)))
        .await
        .ok();
    assert_eq!(one["fields"]["day"], "2025-03-04");
    let r = e
        .post(
            &list,
            json!({ "fields": { "title": "x", "day": "2026-01-01" } }),
        )
        .await;
    assert_eq!((r.status.as_u16(), r.code()), (403, "no_permission"));
    assert_eq!(r.body["details"]["permission"], "field.write");
    note(&e, &ws, &coll, json!({ "title": "no day" })).await;
}

#[tokio::test]
async fn a_narrower_deny_beats_a_wider_allow() {
    let app = TestApp::new("rights-deny").await;
    let a = app.user("AZ-00000001").await;
    let (ws, sec, coll) = a.notes(&["notes.welcome"]).await;
    let (b, b_id) = app.join(&a, &ws, "AZ-00000002", &[], &[]).await;
    sees_owner(&a, &ws, &b_id).await;
    let grants = format!("/workspaces/{ws}/grants");
    let me = format!("member:{b_id}");
    for (atom, scope, effect) in [
        ("section.view", "workspace".to_string(), "allow"),
        ("records.read", "workspace".to_string(), "allow"),
        ("records.read", format!("section:{sec}"), "deny"),
    ] {
        a.post(
            &grants,
            json!({ "subject": me, "permission": atom, "scope": scope, "effect": effect }),
        )
        .await
        .ok();
    }
    let list = format!("/workspaces/{ws}/collections/{coll}/records");
    assert_eq!(b.get(&list).await.status, 404);
    assert_eq!(
        b.get(&format!("/workspaces/{ws}/sections"))
            .await
            .ok()
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let why = b
        .get(&format!(
            "/workspaces/{ws}/access/explain?permission=records.read&scope=collection:{coll}"
        ))
        .await
        .ok();
    assert_eq!(why["allowed"], false);
    assert_eq!(why["winner"]["scope"], format!("section:{sec}"));
    assert_eq!(why["candidates"].as_array().unwrap().len(), 2);

    // Taking the deny away opens the collection again.
    let all = a.get(&format!("/workspaces/{ws}/access")).await.ok();
    let deny = all["grants"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["effect"] == "deny")
        .cloned()
        .unwrap();
    let r = a
        .delete(&format!("{grants}/{}", id(&deny)), json!({}))
        .await;
    assert_eq!(r.body["deleted"]["id"], deny["id"]);
    assert!(!b.get(&list).await.ok()["items"]
        .as_array()
        .unwrap()
        .is_empty());
}
