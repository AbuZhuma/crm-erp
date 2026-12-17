//! May the caller do this in this workspace?
//!
//! Stage 1 rule: only the workspace's creator, everyone else gets 404 (they may not even
//! know it exists). Stage 2 replaces the body of [`workspace`] with members, roles and
//! hierarchy (docs/006); the callers stay as they are.

use rusqlite::Connection;

use super::Caller;
use crate::db::workspaces::{self, Workspace};
use crate::error::ApiError;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Need {
    Read,
    Write,
    /// Writing to an archived workspace: only to restore it.
    Restore,
}

pub struct Access {
    pub ws: Workspace,
    pub member_id: String,
}

pub fn workspace(
    conn: &Connection,
    caller: &Caller,
    ws_id: &str,
    need: Need,
) -> Result<Access, ApiError> {
    if let Some(allowed) = &caller.workspaces {
        if !allowed.iter().any(|w| w == ws_id) {
            return Err(ApiError::not_found("workspace"));
        }
    }
    let Some((ws, member_id)) = workspaces::with_member(conn, ws_id, &caller.user.public_id)?
    else {
        return Err(ApiError::not_found("workspace"));
    };
    if ws.owner_user_id != caller.user.public_id {
        return Err(ApiError::not_found("workspace"));
    }
    if need != Need::Read && caller.read_only {
        return Err(ApiError::forbidden(
            "read_only_token",
            "This API token can only read.",
        ));
    }
    if need == Need::Write && ws.archived_at.is_some() {
        return Err(ApiError::conflict(
            "archived",
            "The workspace is archived; restore it first.",
        ));
    }
    Ok(Access { ws, member_id })
}
