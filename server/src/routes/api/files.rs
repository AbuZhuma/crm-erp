//! Files (docs/034): `POST /workspaces/{ws}/files` takes one upload (multipart, the part
//! `file`) and keeps it until a record is saved with its ID; `GET .../files/{id}` sends it
//! back to whoever reads its record and field, as a download or, with `?inline=1`, to view.

use axum::{
    body::Body,
    extract::{multipart::MultipartError, Multipart, Path, State},
    http::{header, HeaderValue, StatusCode},
    response::IntoResponse,
};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use super::export::named;
use super::{command, read, ApiCaller, Params};
use crate::commands::files::{self, Upload};
use crate::db::new_id;
use crate::error::{ApiError, ApiResult};
use crate::files::{clean_name, remove_all, sniff};
use crate::AppState;

/// Bytes enough to tell a file's kind.
const HEAD: usize = 16;

fn too_large(max: u64) -> ApiError {
    ApiError::new(
        StatusCode::PAYLOAD_TOO_LARGE,
        "file_too_large",
        format!("A file is at most {} MB.", max / 1024 / 1024),
    )
}

fn upload_error(e: MultipartError, max: u64) -> ApiError {
    if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
        too_large(max)
    } else {
        ApiError::bad_request("invalid_upload", e.body_text())
    }
}

/// Write the part to the temporary folder, counting, hashing and keeping the first bytes.
async fn save_part(
    mut part: axum::extract::multipart::Field<'_>,
    state: &AppState,
    id: &str,
) -> Result<Upload, ApiError> {
    let store = &state.config.files;
    let name = clean_name(part.file_name().unwrap_or("file"));
    let tmp = store.tmp_dir().join(id);
    crate::files::ensure_parent(&tmp).map_err(|e| anyhow::anyhow!("files folder: {e}"))?;
    let mut out = tokio::fs::File::create(&tmp)
        .await
        .map_err(|e| anyhow::anyhow!("upload: {e}"))?;
    let (mut size, mut head, mut hash) = (0u64, Vec::with_capacity(HEAD), Sha256::new());
    while let Some(chunk) = part
        .chunk()
        .await
        .map_err(|e| upload_error(e, store.max_file))?
    {
        size += chunk.len() as u64;
        if size > store.max_file {
            return Err(too_large(store.max_file));
        }
        if head.len() < HEAD {
            head.extend(chunk.iter().take(HEAD - head.len()));
        }
        hash.update(&chunk);
        out.write_all(&chunk)
            .await
            .map_err(|e| anyhow::anyhow!("upload: {e}"))?;
    }
    out.flush()
        .await
        .map_err(|e| anyhow::anyhow!("upload: {e}"))?;
    let type_ = sniff(&head).ok_or_else(|| {
        ApiError::new(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "file_type",
            "Only PDF, PNG, JPEG and WebP files are taken.",
        )
    })?;
    Ok(Upload {
        id: id.to_string(),
        tmp,
        name,
        type_,
        size,
        sha256: hex::encode(hash.finalize()),
    })
}

pub async fn upload(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    mut form: Multipart,
) -> ApiResult {
    let max = state.config.files.max_file;
    let part = loop {
        match form.next_field().await.map_err(|e| upload_error(e, max))? {
            Some(p) if p.name() == Some("file") => break p,
            Some(_) => continue,
            None => {
                return Err(ApiError::bad_request(
                    "no_file",
                    "Send the file in a part named `file`.",
                ))
            }
        }
    };
    let id = new_id();
    let tmp = state.config.files.tmp_dir().join(&id);
    let up = match save_part(part, &state, &id).await {
        Ok(up) => up,
        Err(e) => {
            remove_all(&[tmp]);
            return Err(e);
        }
    };
    let done = command(
        &state,
        &c,
        None,
        StatusCode::CREATED,
        move |tx, _j, env, c| files::register(tx, env, c, &ws, &up),
    )
    .await;
    // Whatever happened, the temporary copy is not needed now.
    remove_all(&[tmp]);
    let env = state.env();
    match state
        .db
        .write(move |tx| files::take_stale(tx, &env).map_err(anyhow::Error::from))
        .await
    {
        Ok(stale) => remove_all(&stale),
        Err(e) => tracing::warn!("stale uploads: {e:#}"),
    }
    done
}

pub async fn download(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, id)): Path<(String, String)>,
    p: Params,
) -> ApiResult {
    let inline = p.0.iter().any(|(k, v)| k == "inline" && v == "1");
    let env = state.env();
    let (meta, path) = read(&state, move |conn| files::find(conn, &env, &c, &ws, &id)).await?;
    let bytes = tokio::fs::read(&path)
        .await
        .map_err(|e| anyhow::anyhow!("file {}: {e}", path.display()))?;
    let mut resp = Body::from(bytes).into_response();
    let h = resp.headers_mut();
    if let Ok(v) = HeaderValue::from_str(&meta.type_) {
        h.insert(header::CONTENT_TYPE, v);
    }
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    // A file never changes under its ID; whoever may read it may keep it a while.
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=86400"),
    );
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(policy(&meta.type_, inline)),
    );
    if let Ok(v) = HeaderValue::from_str(&named(
        if inline { "inline" } else { "attachment" },
        &meta.name,
    )) {
        h.insert(header::CONTENT_DISPOSITION, v);
    }
    Ok(resp)
}

/// The page policy of a file shown in a tab. A picture may run nothing and reach nothing.
/// A PDF is opened by the browser's own viewer, which a sandbox would block in Chrome;
/// its bytes were checked at upload and `nosniff` keeps it a PDF.
fn policy(type_: &str, inline: bool) -> &'static str {
    match (inline, type_) {
        (true, "application/pdf") => "frame-ancestors 'none'",
        (true, _) => "sandbox; default-src 'none'; img-src 'self'; style-src 'unsafe-inline'",
        (false, _) => "default-src 'none'; frame-ancestors 'none'",
    }
}
