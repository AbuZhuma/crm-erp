//! A workspace into a file and a file into a new workspace (docs/046): a backup in the
//! user's hands and a copy with new IDs. Reading a file is done before the write
//! transaction, on a blocking thread; writing is one command of the pipeline.

mod archive;
mod check;
pub(crate) mod export;
pub(crate) mod format;
pub(crate) mod import;
mod into;
pub(crate) mod open;
mod remap;
mod values;

pub use into::write_into;

use std::path::PathBuf;

use axum::http::StatusCode;

use super::access::read_only;
use super::{clean_name, Caller};
use crate::db::new_id;
use crate::error::{ApiError, ApiResult};
use crate::files::{ensure_parent, remove_all};
use crate::AppState;

/// A file name of the server's own, for a file being written or read.
fn temp_path(state: &AppState) -> Result<PathBuf, ApiError> {
    let path = state
        .config
        .files
        .tmp_dir()
        .join(format!("{}.crm", new_id()));
    ensure_parent(&path).map_err(|e| anyhow::anyhow!("files folder: {e}"))?;
    Ok(path)
}

/// A temporary file, removed when this is dropped.
pub struct Temp(pub PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        remove_all(std::slice::from_ref(&self.0));
    }
}

/// The workspace written to a temporary file: its path and the name for the download.
/// The caller removes the file once it is sent.
pub async fn export(
    state: &AppState,
    caller: &Caller,
    ws: String,
    files: bool,
) -> Result<(PathBuf, String), ApiError> {
    let path = temp_path(state)?;
    let (env, c, out) = (state.env(), caller.clone(), path.clone());
    let done = state
        .db
        .read(move |conn| {
            export::write(conn, &env, &c, &ws, files, &out).map_err(anyhow::Error::from)
        })
        .await;
    match done {
        Ok(name) => Ok((path, name)),
        Err(e) => {
            remove_all(&[path]);
            Err(e.into())
        }
    }
}

/// Who may make a new workspace: like creating one.
pub(crate) fn may_create(caller: &Caller) -> Result<(), ApiError> {
    if caller.read_only {
        return Err(read_only());
    }
    if caller.workspaces.is_some() {
        return Err(ApiError::forbidden(
            "token_scope",
            "This API token is limited to some workspaces and cannot create new ones.",
        ));
    }
    Ok(())
}

/// A file at `path` as a new workspace of the caller, named `name` or as in the file.
/// The answer is the pipeline's: `201` with the workspace and a report. A refusal
/// lists the problems in `details.problems`.
pub async fn import(
    state: &AppState,
    caller: &Caller,
    path: PathBuf,
    file_name: String,
    name: Option<String>,
) -> ApiResult {
    may_create(caller)?;
    let name = name
        .filter(|n| !n.trim().is_empty())
        .map(|n| clean_name(&n, "name"))
        .transpose()?;
    let fresh = open::Fresh {
        workspace: new_id(),
        member: new_id(),
    };
    let (reg, store) = (state.env().reg.clone(), state.config.files.clone());
    let opened = tokio::task::spawn_blocking(move || open::open(&path, &reg, &store, fresh))
        .await
        .map_err(|e| anyhow::anyhow!("import: {e}"))??;
    let name = match name {
        Some(n) => n,
        None => clean_name(&opened.manifest.name, "name")?,
    };
    let files_dir = opened.files_dir.clone();
    let env = state.env();
    let done = super::run(state, caller, None, StatusCode::CREATED, move |tx, j, c| {
        let from = serde_json::json!({ "loaded_from": {
            "file": file_name,
            "name": opened.manifest.name,
            "exported_at": crate::db::ts::format(opened.manifest.exported_at),
        } });
        import::write(tx, j, &env, c, &opened, name, from)
    })
    .await;
    if done.is_err() {
        let _ = std::fs::remove_dir_all(&files_dir);
    }
    done
}

/// A copy of a workspace without a download: written out and loaded back.
pub async fn copy(
    state: &AppState,
    caller: &Caller,
    ws: String,
    name: Option<String>,
    files: bool,
) -> ApiResult {
    may_create(caller)?;
    let (path, file_name) = export(state, caller, ws, files).await?;
    let _temp = Temp(path.clone());
    import(state, caller, path, file_name, name).await
}

/// A temporary file for an upload, removed when the guard is dropped.
pub fn upload_path(state: &AppState) -> Result<Temp, ApiError> {
    temp_path(state).map(Temp)
}
