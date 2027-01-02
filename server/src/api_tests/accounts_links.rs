//! Invitation links (docs/051): made with roles and positions, used once, within 7 days,
//! revocable; the one who follows one registers and joins at once.

use axum::http::{Method, StatusCode};
use serde_json::{json, Value as Json};

use super::accounts::{account_form, anon, html, register, session_of};
use crate::testkit::{Auth, TestApp};

const EDITOR: &str = "core.editor";

fn path_of(link: &Json) -> String {
    let url = link["url"].as_str().unwrap();
    url.strip_prefix("http://localhost:8080")
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn a_link_joins_one_person_with_its_roles() {
    let app = TestApp::new("links-join").await;
    let owner = register(&app, "owner").await;
    let (ws, _, coll) = owner.notes(&[]).await;
    let links = format!("/workspaces/{ws}/invite-links");
    let link = owner.post(&links, json!({ "roles": [EDITOR] })).await;
    assert_eq!(link.status, 201, "{}", link.body);
    let link = link.body;
    assert!(link["url"].as_str().unwrap().contains("/auth/join/"));
    let open = owner.get(&links).await.ok();
    assert_eq!(open[0]["id"], link["id"]);
    assert!(open[0].get("url").is_none(), "the address is shown once");

    // Someone new: the page names the workspace, the form makes the account and joins.
    let path = path_of(&link);
    let page = anon(&app).page(Method::GET, &path).await;
    assert_eq!(page.status, 200);
    assert!(html(&page).contains("Test"), "{}", html(&page));
    let r = anon(&app)
        .form(&path, &account_form("newbie", "a long password 1"))
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER, "{}", html(&r));
    assert_eq!(r.headers["location"], format!("/w/{ws}"));
    let newbie = app.client(Auth::Session(session_of(&r).unwrap()));
    let note = newbie
        .post(
            &format!("/workspaces/{ws}/collections/{coll}/records"),
            json!({ "fields": { "title": "by the newbie" } }),
        )
        .await;
    assert_eq!(note.status, 201, "an editor at once: {}", note.body);

    // Used once: the next one finds it gone, and it leaves the open list.
    let again = anon(&app).page(Method::GET, &path).await;
    assert_eq!(again.status, 404);
    assert_eq!(owner.get(&links).await.ok(), json!([]));
    let journal = owner.get(&format!("/workspaces/{ws}/changes")).await.ok();
    assert!(journal.to_string().contains("\"join\""), "{journal}");
}

#[tokio::test]
async fn a_signed_in_person_joins_with_one_button() {
    let app = TestApp::new("links-signed-in").await;
    let owner = register(&app, "owner").await;
    let (ws, _, _) = owner.notes(&[]).await;
    let links = format!("/workspaces/{ws}/invite-links");
    let link = owner.post(&links, json!({})).await.ok();
    let guest = register(&app, "guest").await;
    let path = path_of(&link);
    let page = guest.page(Method::GET, &path).await;
    assert!(html(&page).contains("Вы вошли как"));
    let r = guest.form(&path, "").await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    let mine = guest.get("/workspaces").await.ok();
    assert_eq!(mine[0]["id"], ws.as_str());

    // The owner already is a member: a link of theirs is not spent on them.
    let link = owner.post(&links, json!({})).await.ok();
    owner.form(&path_of(&link), "").await;
    assert_eq!(owner.get(&links).await.ok().as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn links_are_revoked_expire_and_need_the_right() {
    let app = TestApp::new("links-revoke").await;
    let owner = register(&app, "owner").await;
    let (ws, _, _) = owner.notes(&[]).await;
    let links = format!("/workspaces/{ws}/invite-links");

    let link = owner.post(&links, json!({})).await.ok();
    let id = link["id"].as_str().unwrap();
    owner
        .post(&format!("{links}/{id}/revoke"), json!({}))
        .await
        .ok();
    assert_eq!(
        anon(&app).page(Method::GET, &path_of(&link)).await.status,
        404
    );
    let r = owner.post(&format!("{links}/{id}/revoke"), json!({})).await;
    assert_eq!(r.status, 404);

    let link = owner.post(&links, json!({})).await.ok();
    let id = link["id"].as_str().unwrap().to_string();
    app.state
        .db
        .write(move |c| {
            c.execute("UPDATE auth_links SET expires_at = 1 WHERE id = ?1", [&id])?;
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(
        anon(&app).page(Method::GET, &path_of(&link)).await.status,
        404
    );

    // A member without `members.invite` neither makes nor sees links; roles need
    // `access.manage`.
    let (member, _) = app.join(&owner, &ws, "AZ-00000009", &[], &[]).await;
    let r = member.post(&links, json!({})).await;
    assert_eq!((r.status.as_u16(), r.code()), (403, "no_permission"));
    assert_eq!(member.get(&links).await.status, 403);
    let r = owner.post(&links, json!({ "roles": ["nonsense"] })).await;
    assert_eq!(r.code(), "invalid_role");
}
