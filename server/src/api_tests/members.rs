//! Members from invitation to leaving, and handing a workspace over (docs/013).

use serde_json::{json, Value as Json};

use crate::testkit::{Client, TestApp};

const EDITOR: &str = "core.editor";

fn id(v: &Json) -> String {
    v["id"].as_str().unwrap().to_string()
}

async fn note(c: &Client<'_>, ws: &str, coll: &str, title: &str) -> Json {
    c.post(
        &format!("/workspaces/{ws}/collections/{coll}/records"),
        json!({ "fields": { "title": title } }),
    )
    .await
    .ok()
}

#[tokio::test]
async fn invitations_are_answered_revoked_and_expire() {
    let app = TestApp::new("members-invite").await;
    let a = app.user("AZ-00000001").await;
    let (ws, _, coll) = a.notes(&[]).await;
    let members = format!("/workspaces/{ws}/members");

    let r = a.post(&members, json!({ "user": "nobody" })).await;
    assert_eq!((r.status.as_u16(), r.code()), (422, "unknown_user"));
    // An account of this server, by its login or its ID in any case.
    let b = app.user("AZ-00000002").await;
    let m = a.post(&members, json!({ "user": "az-00000002" })).await;
    assert_eq!(m.status, 201);
    let m = m.body;
    assert_eq!(m["status"], "invited");
    assert_eq!(m["user"]["public_id"], "AZ-00000002");
    let r = a.post(&members, json!({ "user": "AZ-00000002" })).await;
    assert_eq!((r.status.as_u16(), r.code()), (409, "already_invited"));

    // Until they accept, the workspace does not exist for them.
    assert_eq!(b.get(&format!("/workspaces/{ws}")).await.status, 404);
    let inv = b.get("/invitations").await.ok();
    assert_eq!(inv[0]["id"], m["id"]);
    assert_eq!(inv[0]["workspace"]["name"], "Test");
    assert_eq!(inv[0]["invited_by"], "az-00000001");

    let r = b
        .post(&format!("/invitations/{}/decline", id(&m)), json!({}))
        .await
        .ok();
    assert_eq!(r["status"], "declined");
    assert_eq!(b.get("/invitations").await.ok(), json!([]));

    // Invited again, the old row comes back; once accepted, they are a member.
    let again = a
        .post(&members, json!({ "user": "AZ-00000002" }))
        .await
        .ok();
    assert_eq!(again["id"], m["id"]);
    let r = b
        .post(&format!("/invitations/{}/accept", id(&m)), json!({}))
        .await
        .ok();
    assert_eq!(r["status"], "active");
    let mine = b.get("/workspaces").await.ok();
    assert_eq!(mine[0]["id"], ws.as_str());
    let r = a.post(&members, json!({ "user": "AZ-00000002" })).await;
    assert_eq!(r.code(), "already_member");

    // A member without roles sees the workspace, but no section or collection.
    assert_eq!(
        b.get(&format!("/workspaces/{ws}/sections")).await.ok(),
        json!([])
    );
    let r = b
        .get(&format!("/workspaces/{ws}/collections/{coll}/records"))
        .await;
    assert_eq!(r.status, 404);
    // ...and may not invite.
    let r = b.post(&members, json!({ "user": "AZ-00000005" })).await;
    assert_eq!((r.status.as_u16(), r.code()), (403, "no_permission"));
    assert_eq!(r.body["details"]["permission"], "members.invite");

    // Revoked: the invitation is gone.
    let c = app.user("AZ-00000003").await;
    let m3 = a
        .post(&members, json!({ "user": "AZ-00000003" }))
        .await
        .ok();
    a.post(&format!("{members}/{}/revoke", id(&m3)), json!({}))
        .await
        .ok();
    assert_eq!(c.get("/invitations").await.ok(), json!([]));
    let r = c
        .post(&format!("/invitations/{}/accept", id(&m3)), json!({}))
        .await;
    assert_eq!(r.status, 404);

    // Not answered in 30 days: expired.
    let d = app.user("AZ-00000004").await;
    let m4 = a
        .post(&members, json!({ "user": "AZ-00000004" }))
        .await
        .ok();
    let m4_id = id(&m4);
    app.state
        .db
        .write(move |c| {
            c.execute(
                "UPDATE members SET invited_at = invited_at - 31 * 86400000 WHERE id = ?1",
                [&m4_id],
            )?;
            Ok(())
        })
        .await
        .unwrap();
    let r = d
        .post(&format!("/invitations/{}/accept", id(&m4)), json!({}))
        .await;
    assert_eq!((r.status.as_u16(), r.code()), (409, "expired"));
    let m4 = a.get(&format!("{members}/{}", id(&m4))).await.ok();
    assert_eq!(m4["status"], "expired");
}

#[tokio::test]
async fn removed_and_leaving_members_hand_their_records_over() {
    let app = TestApp::new("members-remove").await;
    let a = app.user("AZ-00000001").await;
    let (ws, _, coll) = a.notes(&[]).await;
    let all = a.get(&format!("/workspaces/{ws}/members")).await.ok();
    let owner = id(&all[0]);
    assert_eq!(all[0]["owner"], true);

    let (b, b_id) = app.join(&a, &ws, "AZ-00000002", &[EDITOR], &[]).await;
    let (c, c_id) = app.join(&a, &ws, "AZ-00000003", &[EDITOR], &[]).await;
    let rb = note(&b, &ws, &coll, "by B").await;
    assert_eq!(rb["owner"], b_id.as_str());
    let rc = note(&c, &ws, &coll, "by C").await;

    // Neither the owner nor yourself can be removed.
    let remove = |m: &str| format!("/workspaces/{ws}/members/{m}/remove");
    assert_eq!(a.post(&remove(&owner), json!({})).await.code(), "owner");
    let r = b.post(&remove(&b_id), json!({})).await;
    assert!(r.status.is_client_error(), "{}", r.body);

    // Removed: records go to whoever removes, by default.
    let r = a.post(&remove(&b_id), json!({})).await.ok();
    assert_eq!(r["status"], "removed");
    assert_eq!(b.get(&format!("/workspaces/{ws}")).await.status, 404);
    let rec = a
        .get(&format!("/workspaces/{ws}/records/{}", id(&rb)))
        .await
        .ok();
    assert_eq!(rec["owner"], owner.as_str());
    let journal = a
        .get(&format!("/workspaces/{ws}/changes?since=0"))
        .await
        .ok();
    let entry = journal["items"]
        .as_array()
        .unwrap()
        .iter()
        .rfind(|e| e["op"] == "remove")
        .cloned()
        .unwrap();
    assert_eq!(entry["after"]["records"], 1);

    // The owner cannot leave; anyone else can, records go to the owner.
    let r = a.post(&format!("/workspaces/{ws}/leave"), json!({})).await;
    assert_eq!(r.code(), "owner");
    let r = c
        .post(&format!("/workspaces/{ws}/leave"), json!({}))
        .await
        .ok();
    assert_eq!(
        (r["id"].as_str(), r["status"].as_str()),
        (Some(c_id.as_str()), Some("left"))
    );
    let rec = a
        .get(&format!("/workspaces/{ws}/records/{}", id(&rc)))
        .await
        .ok();
    assert_eq!(rec["owner"], owner.as_str());
    assert_eq!(c.get("/workspaces").await.ok(), json!([]));
}

#[tokio::test]
async fn the_owner_hands_the_workspace_over() {
    let app = TestApp::new("members-transfer").await;
    let a = app.user("AZ-00000001").await;
    let (ws, _, _) = a.notes(&[]).await;
    let (b, b_id) = app.join(&a, &ws, "AZ-00000002", &[], &[]).await;
    let transfer = format!("/workspaces/{ws}/transfer");

    let r = b.post(&transfer, json!({ "member": b_id })).await;
    assert_eq!((r.status.as_u16(), r.code()), (403, "owner_only"));
    let r = a.post(&transfer, json!({ "member": "nobody" })).await;
    assert_eq!(r.code(), "invalid_member");

    let w = a.post(&transfer, json!({ "member": b_id })).await.ok();
    assert_eq!(w["owner"], "AZ-00000002");
    // The new owner may everything, the old one is a plain member now.
    b.patch(
        &format!("/workspaces/{ws}"),
        json!({ "revision": w["revision"], "name": "B's" }),
    )
    .await
    .ok();
    let r = a
        .post(&format!("/workspaces/{ws}/archive"), json!({}))
        .await;
    assert_eq!(r.status, 403);
    let r = a
        .post(&format!("/workspaces/{ws}/leave"), json!({}))
        .await
        .ok();
    assert_eq!(r["status"], "left");
}

#[tokio::test]
async fn the_invitations_page_lists_and_answers() {
    use axum::http::Method;
    let app = TestApp::new("members-page").await;
    let a = app.user("AZ-00000001").await;
    let (ws, _, _) = a.notes(&[]).await;
    let b = app.user("AZ-00000002").await;
    let empty = b.page(Method::GET, "/invitations").await;
    assert_eq!(empty.status, 200);
    let m = a
        .post(
            &format!("/workspaces/{ws}/members"),
            json!({ "user": "AZ-00000002" }),
        )
        .await
        .ok();
    let html = b.page(Method::GET, "/invitations").await.body.to_string();
    assert!(
        html.contains(&format!("/invitations/{}/accept", id(&m))),
        "{html}"
    );
    assert!(html.contains("az-00000001"));

    let r = b
        .page(Method::POST, &format!("/invitations/{}/accept", id(&m)))
        .await;
    assert_eq!(r.status, 303);
    assert_eq!(r.headers["location"], "/invitations?done=accept");
    assert_eq!(b.get("/workspaces").await.ok()[0]["id"], ws.as_str());
    let r = b
        .page(Method::POST, &format!("/invitations/{}/accept", id(&m)))
        .await;
    assert_eq!(r.headers["location"], "/invitations?done=failed");
    let html = b
        .page(Method::GET, "/invitations?done=failed")
        .await
        .body
        .to_string();
    assert!(html.contains("message-error"));
}
