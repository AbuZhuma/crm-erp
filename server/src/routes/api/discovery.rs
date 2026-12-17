//! `/discovery`: the caller's own OpenAPI document.

use axum::extract::State;

use super::{json, read, ApiCaller};
use crate::commands::read as q;
use crate::discovery::{self, Scope};
use crate::error::ApiResult;
use crate::AppState;

pub async fn openapi(State(state): State<AppState>, ApiCaller(c): ApiCaller) -> ApiResult {
    let caller = c.clone();
    let env = state.env();
    let scope = read(&state, move |conn| {
        let mut workspaces = Vec::new();
        for ws in q::workspaces(conn, &caller)?
            .into_iter()
            .filter(|w| w.archived_at.is_none())
        {
            let sections = q::sections(conn, &env, &caller, &ws.id)?;
            let collections = q::readable_collections(conn, &env, &caller, &ws.id)?;
            workspaces.push((ws, sections, collections));
        }
        Ok(Scope { workspaces })
    })
    .await?;
    json(discovery::build(
        &state.registry,
        &state.config.public_url,
        &c,
        &scope,
    ))
}
