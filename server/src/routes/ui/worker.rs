//! `/sw.js`: the service worker (`web/js/offline/sw.js`, docs/019). It lives at the root
//! so it covers the whole site. In front of the file go the build's version, the name of
//! its file cache and the list of files to keep. The cache name also carries a hash of
//! the files' contents, so a changed file is never served from an old cache, even in a
//! development build whose version stays the same.

use axum::{
    extract::State,
    http::{header, StatusCode},
    response::{IntoResponse, Response},
};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::AppState;

const SOURCE: &str = "js/offline/sw.js";
/// Kept out of the list: tests and the worker itself.
const SKIP: &[&str] = &["tests/", SOURCE];

static SCRIPT: OnceLock<Option<String>> = OnceLock::new();

pub async fn script(State(state): State<AppState>) -> Response {
    let built = SCRIPT.get_or_init(|| {
        build(&state.config.static_dir)
            .map_err(|e| tracing::error!("service worker: {e:#}"))
            .ok()
    });
    match built {
        Some(js) => (
            [
                (header::CONTENT_TYPE, "text/javascript; charset=utf-8"),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            js.clone(),
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

fn build(dir: &Path) -> anyhow::Result<String> {
    let mut files = Vec::new();
    walk(dir, dir, &mut files)?;
    files.sort();
    let mut hash = Sha256::new();
    let mut assets = Vec::new();
    for rel in &files {
        hash.update(rel.as_bytes());
        hash.update(std::fs::read(dir.join(rel))?);
        if !SKIP.iter().any(|s| rel.starts_with(s)) {
            assets.push(format!("/static/{}/{rel}", crate::ASSET_VERSION));
        }
    }
    let source = std::fs::read_to_string(dir.join(SOURCE))?;
    let cache = format!(
        "crm-static-{}-{}",
        crate::ASSET_VERSION,
        hex::encode(&hash.finalize()[..6])
    );
    Ok(format!(
        "const VERSION = {};\nconst STATIC = {};\nconst ASSETS = {};\n{source}",
        serde_json::to_string(crate::ASSET_VERSION)?,
        serde_json::to_string(&cache)?,
        serde_json::to_string(&assets)?,
    ))
}

/// Every file under `dir`, as a path relative to `root` with `/` between parts.
fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) -> anyhow::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path: PathBuf = entry?.path();
        if path.is_dir() {
            walk(root, &path, out)?;
        } else if let Ok(rel) = path.strip_prefix(root) {
            let parts: Vec<_> = rel.iter().map(|p| p.to_string_lossy()).collect();
            out.push(parts.join("/"));
        }
    }
    Ok(())
}
