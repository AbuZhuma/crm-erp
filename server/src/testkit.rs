//! Test helpers: the whole application on a fresh database, called without a network.
//! Each test gets its own database file and its own users.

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
    Config {
        bind: "127.0.0.1:0".into(),
        database_path: std::env::temp_dir()
            .join(format!("crm-api-{name}-{}", std::process::id()))
            .join("crm.db"),
        static_dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("../web"),
        public_url: "http://localhost:8080".into(),
        accounts_url: "http://localhost:1".into(),
        client_id: "crm".into(),
        client_secret: "test".into(),
        default_timezone: chrono_tz::Asia::Bishkek,
        packages_dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("../packages"),
        max_own_workspaces: 50,
        rate_limit_per_minute: 1_000_000,
        dev: true,
    }
}

impl TestApp {
    pub async fn new(name: &str) -> Self {
        Self::with(config(name)).await
    }

    pub async fn with(config: Config) -> Self {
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
        let mut req = Request::builder()
            .method(method)
            .uri(format!("/api/v1{path}"));
        match &self.auth {
            Auth::Session(t) => req = req.header(header::COOKIE, format!("{SESSION_COOKIE}={t}")),
            Auth::Token(t) => req = req.header(header::AUTHORIZATION, format!("Bearer {t}")),
            Auth::None => {}
        }
        if let Some(k) = key {
            req = req.header("idempotency-key", k);
        }
        let body = match body {
            Some(b) => {
                req = req.header(header::CONTENT_TYPE, "application/json");
                Body::from(b.to_string())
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
        }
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
