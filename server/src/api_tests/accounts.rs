//! Own accounts (docs/051): registering, signing in, limits, new passwords, blocking and
//! the server administrator's page.

use axum::http::{header, Method, StatusCode};
use serde_json::json;

use crate::testkit::{enc, Auth, Client, Resp, TestApp};

pub const PASSWORD: &str = "a long password 1";

/// The session token a response sets, if any.
pub fn session_of(r: &Resp) -> Option<String> {
    r.headers
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find_map(|v| v.strip_prefix("crm_sid="))
        .map(|v| v.split(';').next().unwrap_or_default().to_string())
        .filter(|t| !t.is_empty())
}

pub fn html(r: &Resp) -> &str {
    r.body.as_str().unwrap_or_default()
}

pub fn anon(app: &TestApp) -> Client<'_> {
    app.client(Auth::None)
}

pub fn account_form(login: &str, password: &str) -> String {
    format!(
        "login={}&name=&password={}&password2={}",
        enc(login),
        enc(password),
        enc(password)
    )
}

/// Register `login` and come back signed in.
pub async fn register<'a>(app: &'a TestApp, login: &str) -> Client<'a> {
    let r = anon(app)
        .form("/auth/register", &account_form(login, PASSWORD))
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER, "{}", html(&r));
    app.client(Auth::Session(session_of(&r).expect("a session")))
}

async fn sign_in(app: &TestApp, login: &str, password: &str) -> Resp {
    let form = format!(
        "login={}&password={}&next=%2Fprofile",
        enc(login),
        enc(password)
    );
    anon(app).form("/auth/login", &form).await
}

#[tokio::test]
async fn the_first_account_administers_the_server() {
    let app = TestApp::new("acc-first").await;
    let page = anon(&app).page(Method::GET, "/auth/register").await;
    assert!(html(&page).contains("первый станет администратором"));
    let first = register(&app, "Boss").await;
    let me = first.get("/me").await.ok();
    assert!(me["public_id"].as_str().unwrap().starts_with("U-"), "{me}");
    let second = register(&app, "worker").await;
    assert_eq!(first.page(Method::GET, "/admin/users").await.status, 200);
    assert_eq!(second.page(Method::GET, "/admin/users").await.status, 404);
    let page = anon(&app).page(Method::GET, "/auth/register").await;
    assert!(!html(&page).contains("первый станет администратором"));

    // Each may make a workspace at once.
    let ws = second.post("/workspaces", json!({ "name": "Mine" })).await;
    assert_eq!(ws.status, 201, "{}", ws.body);
}

#[tokio::test]
async fn registering_checks_the_login_and_the_password() {
    let app = TestApp::new("acc-register").await;
    register(&app, "Aibek").await;
    let taken = anon(&app)
        .form("/auth/register", &account_form("aibek", PASSWORD))
        .await;
    assert_eq!(taken.status, StatusCode::CONFLICT);
    assert!(html(&taken).contains("занят"));
    let weak = anon(&app)
        .form("/auth/register", &account_form("other", "short"))
        .await;
    assert_eq!(weak.status, StatusCode::UNPROCESSABLE_ENTITY);
    let form = "login=other&name=&password=a+long+password+1&password2=a+long+password+2";
    let differ = anon(&app).form("/auth/register", form).await;
    assert_eq!(differ.status, StatusCode::UNPROCESSABLE_ENTITY);
    let bad = anon(&app)
        .form("/auth/register", &account_form("not a login", PASSWORD))
        .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(session_of(&bad).is_none());

    // At most 5 registrations an hour from one address; one was made above.
    for n in 0..4 {
        register(&app, &format!("user{n}")).await;
    }
    let limited = anon(&app)
        .form("/auth/register", &account_form("one-more", PASSWORD))
        .await;
    assert_eq!(limited.status, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn signing_in_tells_nothing_and_stops_guessing() {
    let app = TestApp::new("acc-sign-in").await;
    register(&app, "Aibek").await;
    let ok = sign_in(&app, "AIBEK", PASSWORD).await;
    assert_eq!(ok.status, StatusCode::SEE_OTHER);
    assert_eq!(ok.headers[header::LOCATION], "/profile");
    let c = app.client(Auth::Session(session_of(&ok).unwrap()));
    assert_eq!(c.get("/me").await.ok()["username"], "Aibek");

    let wrong = sign_in(&app, "aibek", "not the password").await;
    let nobody = sign_in(&app, "nobody", "not the password").await;
    assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
    assert_eq!(nobody.status, StatusCode::UNAUTHORIZED);
    assert!(html(&wrong).contains("Неверный логин или пароль"));
    assert!(html(&nobody).contains("Неверный логин или пароль"));
    assert!(session_of(&wrong).is_none());

    // Five failures for a login stop even the right password for a while.
    for _ in 0..4 {
        sign_in(&app, "aibek", "not the password").await;
    }
    let stopped = sign_in(&app, "aibek", PASSWORD).await;
    assert_eq!(stopped.status, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn an_account_from_abuzhuma_has_no_password_until_a_reset_link() {
    let app = TestApp::new("acc-old").await;
    let old = app.user("AZ-00000001").await;
    let no = sign_in(&app, "az-00000001", PASSWORD).await;
    assert_eq!(no.status, StatusCode::UNAUTHORIZED);

    // The server's terminal: a link, and with --admin the right to administer.
    let db = app.state.db.clone();
    let url = crate::cli::reset_link(&db, "http://localhost:8080", "AZ-00000001".into(), true)
        .await
        .unwrap()
        .unwrap();
    assert!(crate::cli::reset_link(&db, "x", "nobody".into(), false)
        .await
        .unwrap()
        .is_none());
    let path = url
        .strip_prefix("http://localhost:8080")
        .unwrap()
        .to_string();
    let page = anon(&app).page(Method::GET, &path).await;
    assert_eq!(page.status, 200);
    assert!(html(&page).contains("az-00000001"));
    let form = format!("password={0}&password2={0}", enc(PASSWORD));
    let set = anon(&app).form(&path, &form).await;
    assert_eq!(set.status, StatusCode::SEE_OTHER);
    assert!(session_of(&set).is_some());
    assert_eq!(
        old.get("/me").await.status,
        401,
        "a new password closes sessions"
    );
    let again = anon(&app).form(&path, &form).await;
    assert_eq!(again.status, StatusCode::NOT_FOUND, "a link works once");

    let ok = sign_in(&app, "az-00000001", PASSWORD).await;
    let me = app.client(Auth::Session(session_of(&ok).unwrap()));
    assert_eq!(me.page(Method::GET, "/admin/users").await.status, 200);
}

#[tokio::test]
async fn a_password_change_keeps_only_this_session() {
    let app = TestApp::new("acc-change").await;
    let a = register(&app, "aibek").await;
    let other = sign_in(&app, "aibek", PASSWORD).await;
    let other = app.client(Auth::Session(session_of(&other).unwrap()));
    let wrong = a
        .form(
            "/profile/password",
            "current=nope+nope+nope&password=new+password+22&password2=new+password+22",
        )
        .await;
    assert_eq!(wrong.status, StatusCode::UNPROCESSABLE_ENTITY);
    let form = format!(
        "current={}&password=new+password+22&password2=new+password+22",
        enc(PASSWORD)
    );
    let done = a.form("/profile/password", &form).await;
    assert_eq!(done.headers[header::LOCATION], "/profile?saved=password");
    assert_eq!(a.get("/me").await.status, 200);
    assert_eq!(other.get("/me").await.status, 401);
    assert_eq!(sign_in(&app, "aibek", PASSWORD).await.status, 401);
    assert_eq!(sign_in(&app, "aibek", "new password 22").await.status, 303);

    // «Sign out on other devices».
    let third = app.client(Auth::Session(
        session_of(&sign_in(&app, "aibek", "new password 22").await).unwrap(),
    ));
    a.form("/profile/sessions", "").await;
    assert_eq!(third.get("/me").await.status, 401);
    assert_eq!(a.get("/me").await.status, 200);
}

#[tokio::test]
async fn blocking_closes_sessions_and_tokens_but_keeps_the_member() {
    let app = TestApp::new("acc-block").await;
    let admin = register(&app, "boss").await;
    let (ws, _, _) = admin.notes(&[]).await;
    let worker = register(&app, "worker").await;
    let worker_id = worker.get("/me").await.ok()["public_id"]
        .as_str()
        .unwrap()
        .to_string();
    let token = worker.post("/tokens", json!({ "name": "bot" })).await.ok()["token"]
        .as_str()
        .unwrap()
        .to_string();
    let bot = app.client(Auth::Token(token));
    let m = admin
        .post(
            &format!("/workspaces/{ws}/members"),
            json!({ "user": "WORKER" }),
        )
        .await
        .ok();
    worker
        .post(
            &format!("/invitations/{}/accept", m["id"].as_str().unwrap()),
            json!({}),
        )
        .await
        .ok();

    let r = worker
        .page(Method::POST, &format!("/admin/users/{worker_id}/block"))
        .await;
    assert_eq!(r.status, 404, "only administrators");
    let r = admin
        .page(Method::POST, &format!("/admin/users/{worker_id}/block"))
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert_eq!(worker.get("/me").await.status, 401);
    assert_eq!(bot.get("/me").await.status, 401);
    let blocked = sign_in(&app, "worker", PASSWORD).await;
    assert_eq!(blocked.status, StatusCode::FORBIDDEN);
    let members = admin.get(&format!("/workspaces/{ws}/members")).await.ok();
    assert!(members.to_string().contains("worker"), "still a member");

    let page = admin.page(Method::GET, "/admin/users").await;
    assert!(html(&page).contains("заблокирован"));
    admin
        .page(Method::POST, &format!("/admin/users/{worker_id}/unblock"))
        .await;
    assert_eq!(bot.get("/me").await.status, 200, "the token works again");

    // An administrator does not block themself.
    let boss = admin.get("/me").await.ok()["public_id"]
        .as_str()
        .unwrap()
        .to_string();
    let r = admin
        .page(Method::POST, &format!("/admin/users/{boss}/block"))
        .await;
    assert_eq!(r.status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn an_administrator_makes_accounts_with_a_password_link() {
    let app = TestApp::new("acc-admin").await;
    let admin = register(&app, "boss").await;
    let page = admin
        .form("/admin/users", "login=newbie&name=New+One")
        .await;
    assert_eq!(page.status, 200);
    let body = html(&page);
    let at = body.find("/auth/reset/").expect("a link on the page");
    let path: String = body[at..].chars().take_while(|c| *c != '<').collect();
    let form = format!("password={0}&password2={0}", enc(PASSWORD));
    assert_eq!(anon(&app).form(&path, &form).await.status, 303);
    assert_eq!(sign_in(&app, "newbie", PASSWORD).await.status, 303);
    let taken = admin.form("/admin/users", "login=NEWBIE&name=").await;
    assert_eq!(taken.status, StatusCode::CONFLICT);
    let log = admin.page(Method::GET, "/admin/users").await;
    assert!(html(&log).contains("создан аккаунт"), "{}", html(&log));
}
