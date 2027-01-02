//! Shared state and the router: which address goes to which handler, and the layers
//! every response passes through.

use axum::{
    extract::{Request, State},
    http::{header, HeaderValue, Method, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Router,
};
use std::sync::Arc;

use tower::ServiceBuilder;
use tower_http::{
    compression::CompressionLayer, services::ServeDir, set_header::SetResponseHeaderLayer,
    trace::TraceLayer,
};

use crate::config::Config;
use crate::db::Db;
use crate::events::Bus;
use crate::packages::Registry;
use crate::ratelimit::Limiter;
use crate::routes;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub db: Arc<Db>,
    /// Packages and their details, loaded at start.
    pub registry: Arc<Registry>,
    /// The catalog as JSON text: it never changes while the server runs.
    pub catalog: Arc<String>,
    pub events: Arc<Bus>,
    /// Who follows which workspace in real time (docs/019).
    pub live: Arc<crate::live::Live>,
    /// Access snapshots of workspaces (docs/013).
    pub access: Arc<crate::access::Cache>,
    /// Edit locks (docs/019).
    pub locks: Arc<crate::locks::Table>,
    /// Counted metrics (docs/023).
    pub metrics: Arc<crate::metrics::cache::Cache>,
    pub limiter: Arc<Limiter>,
    /// Runs rules after the changes that set them off (docs/021).
    pub rules: Arc<crate::rules::Runner>,
    /// Scheduled rules, timed steps, retries.
    pub jobs: Arc<crate::jobs::Runner>,
}

impl AppState {
    pub fn new(config: Config, db: Arc<Db>, registry: Arc<Registry>) -> anyhow::Result<Self> {
        let catalog = Arc::new(crate::catalog::build(&registry).to_string());
        let limiter = Arc::new(Limiter::new(config.rate_limit_per_minute));
        let events = Arc::new(Bus::new());
        let access: Arc<crate::access::Cache> = Arc::default();
        let locks: Arc<crate::locks::Table> = Arc::default();
        let metrics: Arc<crate::metrics::cache::Cache> = Arc::default();
        let env = env_of(&config, &registry, &access, &locks, &metrics);
        let live = crate::live::Live::new(db.clone(), env.clone(), events.clone());
        let rules = crate::rules::Runner::start(db.clone(), env.clone(), events.clone());
        let jobs = crate::jobs::Runner::start(db.clone(), env, events.clone());
        Ok(AppState {
            config: Arc::new(config),
            db,
            registry,
            catalog,
            events,
            live,
            access,
            locks,
            metrics,
            limiter,
            rules,
            jobs,
        })
    }
}

impl AppState {
    pub fn env(&self) -> crate::commands::Env {
        env_of(
            &self.config,
            &self.registry,
            &self.access,
            &self.locks,
            &self.metrics,
        )
    }
}

fn env_of(
    config: &Config,
    registry: &Arc<Registry>,
    access: &Arc<crate::access::Cache>,
    locks: &Arc<crate::locks::Table>,
    metrics: &Arc<crate::metrics::cache::Cache>,
) -> crate::commands::Env {
    crate::commands::Env {
        reg: registry.clone(),
        access: access.clone(),
        locks: locks.clone(),
        metrics: metrics.clone(),
        max_own_workspaces: config.max_own_workspaces,
        default_timezone: config.default_timezone.name().to_string(),
        files: config.files.clone(),
        market_admins: Arc::new(config.market_admins.clone()),
    }
}

/// Content Security Policy: everything from this origin only; no inline scripts.
const CSP: &str = "default-src 'self'; img-src 'self' data:; style-src 'self'; script-src 'self'; \
                   connect-src 'self'; frame-ancestors 'none'; base-uri 'self'; form-action 'self'";

pub fn router(state: AppState) -> Router {
    let header = |name, value: &'static str| {
        SetResponseHeaderLayer::if_not_present(name, HeaderValue::from_static(value))
    };

    let pages = Router::new()
        .route("/", get(routes::ui::home::show))
        .route("/workspaces/new", post(routes::ui::home::create))
        .route(
            "/workspaces/import",
            post(routes::ui::home::import).layer(axum::extract::DefaultBodyLimit::disable()),
        )
        .route("/w/{ws}", get(routes::ui::workspace::root))
        .route("/w/{ws}/restore", post(routes::ui::home::restore))
        .route("/w/{ws}/delete", post(routes::ui::home::delete))
        .route("/w/{ws}/{*rest}", get(routes::ui::workspace::nested))
        .route(
            "/profile",
            get(routes::profile::show).post(routes::profile::save),
        )
        .route("/invitations", get(routes::invitations::show))
        .route(
            "/invitations/{id}/{answer}",
            post(routes::invitations::answer),
        )
        .route("/profile/password", post(routes::profile::password))
        .route("/profile/sessions", post(routes::profile::sessions))
        .route(
            "/auth/login",
            get(routes::auth::login_page).post(routes::auth::login),
        )
        .route(
            "/auth/register",
            get(routes::auth::register_page).post(routes::auth::register),
        )
        .route(
            "/auth/join/{code}",
            get(routes::auth_links::join_page).post(routes::auth_links::join),
        )
        .route(
            "/auth/reset/{code}",
            get(routes::auth_links::reset_page).post(routes::auth_links::reset),
        )
        .route("/auth/logout", post(routes::auth::logout))
        .route(
            "/admin/users",
            get(routes::admin::show).post(routes::admin::create),
        )
        .route("/admin/users/{id}/{action}", post(routes::admin::act))
        .route("/lang/{code}", get(routes::pages::switch_lang))
        .route("/api/docs", get(routes::pages::api_docs))
        .route("/read/{ws}/{record}/{field}", get(routes::read::show))
        .route("/wiki", get(routes::wiki::index))
        .route("/wiki/{id}", get(routes::wiki::page))
        .route("/market", get(routes::market::list))
        .route("/market/b/{id}", get(routes::market::build))
        .route("/market/mine", get(routes::market::mine))
        .route("/market/admin", get(routes::market::admin))
        .route("/collection", get(routes::market::collection))
        .fallback(routes::pages::not_found)
        .layer(header(header::CACHE_CONTROL, "private, no-cache"));

    // Scripts' strings and the catalog: fixed per version, cached for good.
    let ui_assets = Router::new()
        .route("/strings/{lang}", get(routes::ui::assets::strings))
        .route("/catalog", get(routes::ui::assets::catalog));

    let api = routes::api::router().layer(header(header::CACHE_CONTROL, "no-store"));

    let static_files = ServiceBuilder::new()
        // Asset URLs carry the build version in the path, so a long cache is safe, and
        // relative `import`s inside JS modules get the version too.
        .layer(header(
            header::CACHE_CONTROL,
            "public, max-age=31536000, immutable",
        ))
        .service(ServeDir::new(&state.config.static_dir));

    Router::new()
        .merge(pages)
        .route("/sw.js", get(routes::ui::worker::script))
        .nest("/api/v1", api)
        .nest(&format!("/ui/{}", crate::ASSET_VERSION), ui_assets)
        .route("/healthz", get(routes::pages::health))
        .nest_service(&format!("/static/{}", crate::ASSET_VERSION), static_files)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            same_origin_writes,
        ))
        .layer(header(header::CONTENT_SECURITY_POLICY, CSP))
        .layer(header(header::X_CONTENT_TYPE_OPTIONS, "nosniff"))
        .layer(header(header::REFERRER_POLICY, "same-origin"))
        .layer(header(header::X_FRAME_OPTIONS, "DENY"))
        .layer(CompressionLayer::new())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// Requests that change something must come from this service's own pages. Browsers send
/// `Origin` with every such request; a foreign one (even another subdomain) is refused.
/// Requests without `Origin` (API clients, curl) are not from a browser page.
async fn same_origin_writes(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let changes = !matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    let origin = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok());
    match origin {
        Some(origin) if changes && origin != state.config.public_url => {
            tracing::warn!(
                "refused {} {} from origin {origin}",
                req.method(),
                req.uri()
            );
            (StatusCode::FORBIDDEN, "Cross-origin request refused").into_response()
        }
        _ => next.run(req).await,
    }
}
