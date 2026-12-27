//! Settings from environment variables, read once at start. A missing required value
//! stops the server with a clear message instead of failing later.

use anyhow::{bail, Context, Result};
use std::path::PathBuf;

pub struct Config {
    pub bind: String,
    pub database_path: PathBuf,
    pub static_dir: PathBuf,
    /// Public address of this service: `https://crm.abuzhuma.com`.
    pub public_url: String,
    /// Address of the account service: `https://abuzhuma.com`.
    pub accounts_url: String,
    /// Credentials of this service at `accounts_url/admin/services`.
    pub client_id: String,
    pub client_secret: String,
    /// Time zone for new users until they choose one.
    pub default_timezone: chrono_tz::Tz,
    /// Folder of packages (docs/004).
    pub packages_dir: PathBuf,
    /// Active workspaces one user may own.
    pub max_own_workspaces: i64,
    /// API requests per minute per token or session.
    pub rate_limit_per_minute: u32,
    /// Plain-http cookies for local runs.
    pub dev: bool,
    /// Uploaded files and their limits (docs/034).
    pub files: crate::files::Store,
    /// Bytes a workspace file to load may have (docs/046).
    pub max_import: u64,
    /// Accounts that administer the marketplace (docs/072): IDs, not secrets.
    pub market_admins: Vec<String>,
}

fn var(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.trim().is_empty())
}

fn var_or(key: &str, default: &str) -> String {
    var(key).unwrap_or_else(|| default.to_string())
}

fn number<T: std::str::FromStr>(key: &str, default: T) -> Result<T> {
    match var(key) {
        Some(v) => v
            .parse()
            .map_err(|_| anyhow::anyhow!("{key} must be a number, got {v:?}")),
        None => Ok(default),
    }
}

fn required(key: &str) -> Result<String> {
    var(key).with_context(|| format!("{key} is not set"))
}

fn without_trailing_slash(url: String) -> String {
    url.trim_end_matches('/').to_string()
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let default_timezone = var_or("DEFAULT_TIMEZONE", "Asia/Bishkek");
        let default_timezone: chrono_tz::Tz = default_timezone
            .parse()
            .map_err(|_| anyhow::anyhow!("DEFAULT_TIMEZONE {default_timezone:?} is unknown"))?;
        let database_path: PathBuf = var_or("DATABASE_PATH", "data/crm.db").into();
        let files_dir = match var("FILES_DIR") {
            Some(d) => PathBuf::from(d),
            None => database_path
                .parent()
                .map_or_else(|| PathBuf::from("files"), |d| d.join("files")),
        };
        let mb = |key: &str, default: u64| number(key, default).map(|n: u64| n * 1024 * 1024);
        let files = crate::files::Store {
            dir: files_dir,
            max_file: mb("MAX_FILE_MB", 25)?,
            max_workspace: mb("MAX_WORKSPACE_FILES_MB", 5120)?,
        };
        let config = Config {
            bind: var_or("BIND", "0.0.0.0:8080"),
            database_path,
            static_dir: var_or("STATIC_DIR", "web").into(),
            public_url: without_trailing_slash(required("PUBLIC_URL")?),
            accounts_url: without_trailing_slash(var_or("ACCOUNTS_URL", "https://abuzhuma.com")),
            client_id: var_or("CLIENT_ID", "crm"),
            client_secret: required("CLIENT_SECRET")?,
            default_timezone,
            packages_dir: var_or("PACKAGES_DIR", "packages").into(),
            max_own_workspaces: number("MAX_OWN_WORKSPACES", 50)?,
            rate_limit_per_minute: number("RATE_LIMIT_PER_MINUTE", 1200)?,
            dev: var("DEV").is_some_and(|v| v == "1"),
            files,
            max_import: mb("MAX_IMPORT_MB", 2048)?,
            market_admins: var("MARKET_ADMINS")
                .map(|v| {
                    v.split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default(),
        };
        if !config.dev && !config.public_url.starts_with("https://") {
            bail!("PUBLIC_URL must be https outside DEV=1");
        }
        Ok(config)
    }

    /// Where the account service sends the browser back after sign-in. Must be registered
    /// for this service at `accounts_url/admin/services`.
    pub fn callback_url(&self) -> String {
        format!("{}/auth/callback", self.public_url)
    }

    /// Where the account service sends the browser back after signing out. It must be on
    /// the same site as `callback_url` (docs/028).
    pub fn signed_out_url(&self) -> String {
        format!("{}/auth/signed-out", self.public_url)
    }
}
