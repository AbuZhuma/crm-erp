//! Test helpers: the whole application on a fresh database, called without a network.
//! Each test gets its own database file and its own users. abuzhuma is a small local
//! server that knows every `AZ-<digits>` account (username: the ID in lower case).

use axum::body::{to_bytes, Body};
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use axum::Router;
use serde_json::{json, Value as Json};
use std::path::Path;
use std::sync::Arc;
use tower::ServiceExt;

use crate::auth::session::{new_token, SESSION_COOKIE};
use crate::config::Config;
use crate::db::{self, sessions, users};
use crate::{app, packages, AppState};

#[derive(Clone)]
pub struct TestApp {
    pub state: AppState,
    router: Router,
}

/// How a test client signs its requests.
#[derive(Clone)]
pub enum Auth {
    Session(String),
    Token(String),
    None,
}

#[derive(Debug)]
pub struct Resp {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Json,
    /// The body as sent: files are not JSON.
    pub raw: Vec<u8>,
}

impl Resp {
    /// The error code of a failed request.
    pub fn code(&self) -> &str {
        self.body["code"].as_str().unwrap_or_default()
    }

    #[track_caller]
    pub fn ok(self) -> Json {
        assert!(self.status.is_success(), "{} {}", self.status, self.body);
        self.body
    }
}

/// Percent-encoding for a query value.
pub fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub fn config(name: &str) -> Config {
    let dir = std::env::temp_dir().join(format!("crm-api-{name}-{}", std::process::id()));
    Config {
        bind: "127.0.0.1:0".into(),
        database_path: dir.join("crm.db"),
        files: crate::files::Store {
            dir: dir.join("files"),
            max_file: 64 * 1024,
            max_workspace: 256 * 1024,
        },
        max_import: 1024 * 1024,
        static_dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("../web"),
        public_url: "http://localhost:8080".into(),
        accounts_url: MOCK.into(),
        client_id: "crm".into(),
        client_secret: "test".into(),
        default_timezone: chrono_tz::Asia::Bishkek,
        packages_dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("../packages"),
        max_own_workspaces: 50,
        rate_limit_per_minute: 1_000_000,
        dev: true,
        market_admins: vec![crate::testkit::MARKET_ADMIN.to_string()],
    }
}

/// The account that administers the marketplace in tests (docs/072).
/// Today where test users live (they sign in from Asia/Bishkek): the server counts days
/// there, so a test that names today must too, or it fails between midnight there and
/// midnight UTC.
pub fn today() -> chrono::NaiveDate {
    chrono::Utc::now()
        .with_timezone(&chrono_tz::Asia::Bishkek)
        .date_naive()
}

pub const MARKET_ADMIN: &str = "AZ-90000001";

/// `accounts_url` that asks [`TestApp::with`] to start the abuzhuma stand-in.
const MOCK: &str = "mock";

/// Answers `GET /api/v1/users/lookup?q=` like abuzhuma does.
async fn accounts_stub() -> String {
    use axum::extract::Query;
    use axum::response::IntoResponse;
    use std::collections::HashMap;
    async fn lookup(Query(q): Query<HashMap<String, String>>) -> axum::response::Response {
        let id = q.get("q").map(|s| s.to_uppercase()).unwrap_or_default();
        let known = id
            .strip_prefix("AZ-")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        if !known {
            return (
                StatusCode::NOT_FOUND,
                axum::Json(json!({ "code": "not_found" })),
            )
                .into_response();
        }
        let user = json!({ "public_id": id, "username": id.to_lowercase(), "created_at": "2026-01-01T00:00:00Z" });
        axum::Json(user).into_response()
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    let app = Router::new().route("/api/v1/users/lookup", axum::routing::get(lookup));
    tokio::spawn(async move { axum::serve(listener, app).await });
    format!("http://{addr}")
}

impl TestApp {
    pub async fn new(name: &str) -> Self {
        Self::with(config(name)).await
    }

    pub async fn with(mut config: Config) -> Self {
        if config.accounts_url == MOCK {
            config.accounts_url = accounts_stub().await;
        }
        if let Some(dir) = config.database_path.parent() {
            let _ = std::fs::remove_dir_all(dir);
        }
        let registry =
            Arc::new(packages::load(&config.packages_dir).unwrap_or_else(|e| panic!("{e}")));
        let db = db::Db::open(&config.database_path).expect("open db");
        let reg = registry.clone();
        db.write(move |tx| db::schema_sync::sync(tx, &reg))
            .await
            .expect("schema sync");
        let state = AppState::new(config, db, registry).expect("state");
        TestApp {
            router: app::router(state.clone()),
            state,
        }
    }

    /// A signed-in user: the account and a browser session.
    pub async fn user(&self, public_id: &str) -> Client<'_> {
        let (token, hash) = new_token();
        let id = public_id.to_string();
        self.state
            .db
            .write(move |c| {
                let who = users::SignedIn {
                    public_id: id.clone(),
                    username: id.to_lowercase(),
                    account_created_at: "2026-01-01T00:00:00Z".into(),
                };
                users::sign_in(c, &who, "Asia/Bishkek")?;
                sessions::create(c, &hash, &id, 1)
            })
            .await
            .expect("user");
        Client {
            app: self,
            auth: Auth::Session(token),
        }
    }

    /// `public_id` invited to `ws` by `by` with `roles` on the whole workspace and
    /// `positions`, then accepted: the member's client and member ID.
    pub async fn join(
        &self,
        by: &Client<'_>,
        ws: &str,
        public_id: &str,
        roles: &[&str],
        positions: &[&str],
    ) -> (Client<'_>, String) {
        let m = by
            .post(
                &format!("/workspaces/{ws}/members"),
                json!({ "user": public_id, "roles": roles, "positions": positions }),
            )
            .await
            .ok();
        let id = m["id"].as_str().unwrap().to_string();
        let c = self.user(public_id).await;
        c.post(&format!("/invitations/{id}/accept"), json!({}))
            .await
            .ok();
        (c, id)
    }

    /// The app on a real port, for tests that need a socket: its `host:port`.
    pub async fn serve(&self) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("addr");
        let router = self.router.clone();
        tokio::spawn(async move { axum::serve(listener, router).await });
        addr.to_string()
    }

    pub fn client(&self, auth: Auth) -> Client<'_> {
        Client { app: self, auth }
    }
}

pub struct Client<'a> {
    pub app: &'a TestApp,
    pub auth: Auth,
}

impl Client<'_> {
    pub async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<Json>,
        key: Option<&str>,
    ) -> Resp {
        let body = body.map(|b| ("application/json", b.to_string()));
        self.send_to(method, &format!("/api/v1{path}"), body, key)
            .await
    }

    /// One file as a browser uploads it: multipart with the part `file`.
    pub async fn upload(&self, path: &str, name: &str, bytes: &[u8]) -> Resp {
        self.multipart(&format!("/api/v1{path}"), name, bytes, &[])
            .await
    }

    /// A multipart form to any address: the part `file` and text parts.
    pub async fn multipart(
        &self,
        uri: &str,
        name: &str,
        bytes: &[u8],
        texts: &[(&str, &str)],
    ) -> Resp {
        let boundary = "crm-test-boundary";
        let mut body = Vec::new();
        for (key, value) in texts {
            body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{key}\"\r\n\r\n{value}\r\n").as_bytes());
        }
        body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes());
        body.extend_from_slice(bytes);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        let mut req = Request::builder().method(Method::POST).uri(uri);
        match &self.auth {
            Auth::Session(t) => req = req.header(header::COOKIE, format!("{SESSION_COOKIE}={t}")),
            Auth::Token(t) => req = req.header(header::AUTHORIZATION, format!("Bearer {t}")),
            Auth::None => {}
        }
        req = req.header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        );
        let resp = self
            .app
            .router
            .clone()
            .oneshot(req.body(Body::from(body)).unwrap())
            .await
            .unwrap();
        let status = resp.status();
        let headers = resp.headers().clone();
        let bytes = to_bytes(resp.into_body(), 64 << 20).await.unwrap();
        let body = serde_json::from_slice(&bytes).unwrap_or(Json::Null);
        Resp {
            status,
            headers,
            body,
            raw: bytes.to_vec(),
        }
    }

    /// A page of the interface (no `/api/v1` prefix), as a browser on this site asks.
    pub async fn page(&self, method: Method, path: &str) -> Resp {
        self.send_to(method, path, None, None).await
    }

    /// A form of the interface sent as a browser sends it; `form` is already encoded.
    pub async fn form(&self, path: &str, form: &str) -> Resp {
        let body = Some(("application/x-www-form-urlencoded", form.to_string()));
        self.send_to(Method::POST, path, body, None).await
    }

    async fn send_to(
        &self,
        method: Method,
        uri: &str,
        body: Option<(&str, String)>,
        key: Option<&str>,
    ) -> Resp {
        let mut req = Request::builder().method(method).uri(uri);
        match &self.auth {
            Auth::Session(t) => req = req.header(header::COOKIE, format!("{SESSION_COOKIE}={t}")),
            Auth::Token(t) => req = req.header(header::AUTHORIZATION, format!("Bearer {t}")),
            Auth::None => {}
        }
        if let Some(k) = key {
            req = req.header("idempotency-key", k);
        }
        let body = match body {
            Some((kind, b)) => {
                req = req.header(header::CONTENT_TYPE, kind);
                Body::from(b)
            }
            None => Body::empty(),
        };
        let resp = self
            .app
            .router
            .clone()
            .oneshot(req.body(body).unwrap())
            .await
            .unwrap();
        let status = resp.status();
        let headers = resp.headers().clone();
        let bytes = to_bytes(resp.into_body(), 64 << 20).await.unwrap();
        let body = if bytes.is_empty() {
            Json::Null
        } else {
            serde_json::from_slice(&bytes)
                .unwrap_or_else(|_| json!(String::from_utf8_lossy(&bytes)))
        };
        Resp {
            status,
            headers,
            body,
            raw: bytes.to_vec(),
        }
    }

    /// A read as a browser asks for it, compressed: the status, the encoding and the size.
    pub async fn get_gzip(&self, path: &str) -> (StatusCode, Option<String>, usize) {
        let Auth::Session(t) = &self.auth else {
            panic!("a browser read needs a session");
        };
        let req = Request::get(format!("/api/v1{path}"))
            .header(header::COOKIE, format!("{SESSION_COOKIE}={t}"))
            .header(header::ACCEPT_ENCODING, "gzip")
            .body(Body::empty())
            .unwrap();
        let resp = self.app.router.clone().oneshot(req).await.unwrap();
        let encoding = resp
            .headers()
            .get(header::CONTENT_ENCODING)
            .map(|v| v.to_str().unwrap().to_string());
        let status = resp.status();
        let bytes = to_bytes(resp.into_body(), 64 << 20).await.unwrap();
        (status, encoding, bytes.len())
    }

    pub async fn get(&self, path: &str) -> Resp {
        self.send(Method::GET, path, None, None).await
    }

    pub async fn post(&self, path: &str, body: Json) -> Resp {
        self.send(Method::POST, path, Some(body), None).await
    }

    pub async fn patch(&self, path: &str, body: Json) -> Resp {
        self.send(Method::PATCH, path, Some(body), None).await
    }

    pub async fn put(&self, path: &str, body: Json) -> Resp {
        self.send(Method::PUT, path, Some(body), None).await
    }

    pub async fn delete(&self, path: &str, body: Json) -> Resp {
        self.send(Method::DELETE, path, Some(body), None).await
    }

    /// A workspace with one section and one notes collection: `(ws, section, collection)`.
    pub async fn notes(&self, datasets: &[&str]) -> (String, String, String) {
        let ws = self
            .post("/workspaces", json!({ "name": "Test" }))
            .await
            .ok();
        let ws = ws["id"].as_str().unwrap().to_string();
        let sec = self
            .post(
                &format!("/workspaces/{ws}/sections"),
                json!({ "name": "Main" }),
            )
            .await
            .ok();
        let sec = sec["id"].as_str().unwrap().to_string();
        let coll = self
            .post(
                &format!("/workspaces/{ws}/collections"),
                json!({ "section_id": sec, "schema": "notes.note", "datasets": datasets }),
            )
            .await
            .ok();
        (ws, sec, coll["id"].as_str().unwrap().to_string())
    }
}
