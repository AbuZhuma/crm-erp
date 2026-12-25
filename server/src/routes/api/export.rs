//! A table as CSV (docs/023) or Excel (docs/032). The plan is checked first, so a wrong
//! filter is a JSON error; then CSV rows go out as they are read, Excel is sent whole. Analytics (docs/027): a block or a result of
//! the analytics screen as CSV, a page as an Excel file, built whole: they are small.

use axum::{
    body::{Body, Bytes},
    extract::{Path, State},
    http::{header, HeaderValue},
    response::IntoResponse,
};

use super::{read, ApiCaller, Cmd, Params};
use crate::commands::export_blocks::{self, File, XLSX};
use crate::commands::{export, export_sheet, metrics};
use crate::error::{ApiError, ApiResult};
use crate::AppState;

/// Query parameters: see [`export::plan`].
pub async fn csv(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, coll)): Path<(String, String)>,
    p: Params,
) -> ApiResult {
    let env = state.env();
    if p.0.iter().any(|(k, v)| k == "format" && v == "xlsx") {
        let f = read(&state, move |conn| {
            let plan = export::plan(conn, &env, &c, &ws, &coll, &p.0)?;
            let bytes = export_sheet::xlsx(conn, &env, &c, &plan)?;
            Ok(File {
                name: plan.filename,
                content_type: XLSX,
                bytes,
            })
        })
        .await?;
        return Ok(download(f));
    }
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel::<Result<String, ApiError>>();
    // Unbounded: the reader is let go as soon as the rows are read, whatever the speed of
    // the network; a file is at most 50 000 rows.
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<Bytes>();
    let db = state.db.clone();
    tokio::spawn(async move {
        let done = db
            .read(move |conn| {
                let plan = match export::plan(conn, &env, &c, &ws, &coll, &p.0) {
                    Ok(plan) => plan,
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return Ok(());
                    }
                };
                let _ = ready_tx.send(Ok(plan.filename.clone()));
                export::write(conn, &env, &c, &plan, |s| tx.send(Bytes::from(s)).is_ok())
                    .map_err(|e| anyhow::anyhow!("csv export stopped: {e:?}"))
            })
            .await;
        if let Err(e) = done {
            tracing::error!("{e:#}");
        }
    });
    let filename = match ready_rx.await {
        Ok(r) => r?,
        Err(_) => return Err(anyhow::anyhow!("csv export ended before its start").into()),
    };
    // `poll_fn`, not `unfold`: compression polls a body again after its end.
    let mut rx = rx;
    let stream = futures_util::stream::poll_fn(move |cx| {
        rx.poll_recv(cx)
            .map(|b| b.map(Ok::<_, std::convert::Infallible>))
    });
    let mut resp = Body::from_stream(stream).into_response();
    let h = resp.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    if let Ok(v) = HeaderValue::from_str(&disposition(&filename)) {
        h.insert(header::CONTENT_DISPOSITION, v);
    }
    Ok(resp)
}

/// The block's numbers, over the page's range: `from`, `to`, `period`, `range=all`.
pub async fn block_csv(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, page, n)): Path<(String, String, usize)>,
    p: Params,
) -> ApiResult {
    let env = state.env();
    let f = read(&state, move |conn| {
        export_blocks::block_csv(conn, &env, &c, &ws, &page, n, &p.0)
    })
    .await?;
    Ok(download(f))
}

/// The page with a sheet per block, over the page's range.
pub async fn page_xlsx(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, page)): Path<(String, String)>,
    p: Params,
) -> ApiResult {
    let env = state.env();
    let f = read(&state, move |conn| {
        export_blocks::page_xlsx(conn, &env, &c, &ws, &page, &p.0)
    })
    .await?;
    Ok(download(f))
}

/// The question of the analytics screen in the body, its name in `?title=`.
pub async fn query_csv(
    State(state): State<AppState>,
    ApiCaller(c): ApiCaller,
    Path((ws, coll)): Path<(String, String)>,
    p: Params,
    input: Cmd<metrics::QueryInput>,
) -> ApiResult {
    let env = state.env();
    let f = read(&state, move |conn| {
        let title =
            p.0.iter()
                .find(|(k, _)| k == "title")
                .map(|(_, v)| v.as_str());
        export_blocks::query_csv(conn, &env, &c, &ws, &coll, input.body, title)
    })
    .await?;
    Ok(download(f))
}

fn download(f: File) -> axum::response::Response {
    let mut resp = Body::from(f.bytes).into_response();
    let h = resp.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(f.content_type),
    );
    if let Ok(v) = HeaderValue::from_str(&disposition(&f.name)) {
        h.insert(header::CONTENT_DISPOSITION, v);
    }
    resp
}

/// `attachment` with the name in UTF-8 (RFC 6266) and a plain fallback.
pub(super) fn disposition(name: &str) -> String {
    named("attachment", name)
}

/// `kind` (`attachment` or `inline`) with the name in both forms.
pub(super) fn named(kind: &str, name: &str) -> String {
    let plain: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || ".-_".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let mut encoded = String::new();
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || b".-_".contains(&b) {
            encoded.push(b as char);
        } else {
            encoded.push_str(&format!("%{b:02X}"));
        }
    }
    format!("{kind}; filename=\"{plain}\"; filename*=UTF-8''{encoded}")
}

#[cfg(test)]
mod tests {
    #[test]
    fn names_the_file_in_both_forms() {
        assert_eq!(
            super::disposition("Слова 1.csv"),
            "attachment; filename=\"______1.csv\"; filename*=UTF-8''%D0%A1%D0%BB%D0%BE%D0%B2%D0%B0%201.csv"
        );
    }
}
