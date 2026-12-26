//! A workspace into a file and back (docs/046):
//! `GET /workspaces/{ws}/export?files=true|false` sends the file as it is read from disk;
//! `POST /workspaces/import` (multipart: `file`, `name`) and `POST /workspaces/{ws}/copy`
//! make a new workspace.

use std::pin::Pin;
use std::task::Poll;

use axum::{
    body::{Body, Bytes},
    extract::{multipart::MultipartError, Multipart, Path, State},
    http::{header, HeaderValue, StatusCode},
    response::IntoResponse,
};
use serde::Deserialize;
use tokio::io::{AsyncRead, AsyncWriteExt, ReadBuf};

use super::export::disposition;
use super::{ApiCaller, Cmd, Params};
use crate::commands::transfer::{self, Temp};
use crate::error::{ApiError, ApiResult};
use crate::AppState;

pub async fn export(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    p: Params,
) -> ApiResult {
    p.only(&["files"])?;
    let files = match p.get("files") {
        None | Some("true") => true,
        Some("false") => false,
        Some(_) => {
            return Err(
                ApiError::invalid("invalid_query", "`files` is true or false").field("files"),
            )
        }
    };
    let (path, name) = transfer::export(&state, &c, ws, files).await?;
    let temp = Temp(path);
    let file = tokio::fs::File::open(&temp.0)
        .await
        .map_err(|e| anyhow::anyhow!("export file: {e}"))?;
    let size = file
        .metadata()
        .await
        .map_err(|e| anyhow::anyhow!("export file: {e}"))?
        .len();
    let mut resp = Body::from_stream(chunks(file, temp)).into_response();
    let h = resp.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/zip"),
    );
    h.insert(header::CONTENT_LENGTH, HeaderValue::from(size));
    // Already compressed: the response layer must not pack it again.
    h.insert(
        header::CONTENT_ENCODING,
        HeaderValue::from_static("identity"),
    );
    if let Ok(v) = HeaderValue::from_str(&disposition(&name)) {
        h.insert(header::CONTENT_DISPOSITION, v);
    }
    Ok(resp)
}

/// The file in pieces; the temporary file goes when the body is done or dropped.
/// `poll_fn`, not `unfold`: a body may be polled again after its end.
fn chunks(
    mut file: tokio::fs::File,
    temp: Temp,
) -> impl futures_util::Stream<Item = std::io::Result<Bytes>> {
    let mut buf = vec![0u8; 64 * 1024];
    let mut done = false;
    futures_util::stream::poll_fn(move |cx| {
        let _keep = &temp;
        if done {
            return Poll::Ready(None);
        }
        let mut rb = ReadBuf::new(&mut buf);
        match Pin::new(&mut file).poll_read(cx, &mut rb) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(Err(e)) => {
                done = true;
                Poll::Ready(Some(Err(e)))
            }
            Poll::Ready(Ok(())) if rb.filled().is_empty() => {
                done = true;
                Poll::Ready(None)
            }
            Poll::Ready(Ok(())) => Poll::Ready(Some(Ok(Bytes::copy_from_slice(rb.filled())))),
        }
    })
}

/// An uploaded workspace file and the name asked for it.
pub struct Received {
    pub temp: Temp,
    pub file_name: String,
    pub name: Option<String>,
}

fn too_large(max: u64) -> ApiError {
    ApiError::new(
        StatusCode::PAYLOAD_TOO_LARGE,
        "file_too_large",
        format!("A workspace file is at most {} MB.", max / 1024 / 1024),
    )
}

fn upload_error(e: MultipartError, max: u64) -> ApiError {
    if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
        too_large(max)
    } else {
        ApiError::bad_request("invalid_upload", e.body_text())
    }
}

/// Read the parts `file` (to a temporary file, at most `MAX_IMPORT_MB`) and `name`.
pub async fn receive(state: &AppState, mut form: Multipart) -> Result<Received, ApiError> {
    let max = state.config.max_import;
    let (mut got, mut name) = (None, None);
    while let Some(mut part) = form.next_field().await.map_err(|e| upload_error(e, max))? {
        match part.name() {
            Some("name") => {
                let text = part.text().await.map_err(|e| upload_error(e, max))?;
                name = Some(text.chars().take(1000).collect());
            }
            Some("file") if got.is_none() => {
                let file_name = crate::files::clean_name(part.file_name().unwrap_or("file"));
                let temp = transfer::upload_path(state)?;
                let mut out = tokio::fs::File::create(&temp.0)
                    .await
                    .map_err(|e| anyhow::anyhow!("upload: {e}"))?;
                let mut size = 0u64;
                while let Some(chunk) = part.chunk().await.map_err(|e| upload_error(e, max))? {
                    size += chunk.len() as u64;
                    if size > max {
                        return Err(too_large(max));
                    }
                    out.write_all(&chunk)
                        .await
                        .map_err(|e| anyhow::anyhow!("upload: {e}"))?;
                }
                out.flush()
                    .await
                    .map_err(|e| anyhow::anyhow!("upload: {e}"))?;
                got = Some((temp, file_name));
            }
            _ => {}
        }
    }
    let (temp, file_name) = got.ok_or_else(|| {
        ApiError::bad_request("no_file", "Send the workspace file in a part named `file`.")
    })?;
    Ok(Received {
        temp,
        file_name,
        name,
    })
}

pub async fn import(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    form: Multipart,
) -> ApiResult {
    let r = receive(&state, form).await?;
    transfer::import(&state, &c, r.temp.0.clone(), r.file_name, r.name).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CopyInput {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default = "yes")]
    pub files: bool,
}

fn yes() -> bool {
    true
}

pub async fn copy(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path(ws): Path<String>,
    body: Cmd<CopyInput>,
) -> ApiResult {
    transfer::copy(&state, &c, ws, body.body.name, body.body.files).await
}
