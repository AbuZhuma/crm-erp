//! One-time links (docs/051): an invitation into a workspace or a new password. The code
//! is shown once; only its hash is kept.

use anyhow::Result;
use rusqlite::Connection;

use super::session;
use crate::db::auth_links::{self, NewLink, RESET};
use crate::db::new_id;

pub const INVITE_MS: i64 = 7 * 24 * 3600 * 1000;
pub const RESET_MS: i64 = 24 * 3600 * 1000;

/// A new code for a link, and its hash for the database.
pub fn new_code() -> (String, String) {
    session::new_token()
}

pub fn code_hash(code: &str) -> String {
    session::token_hash(code)
}

pub fn join_url(public_url: &str, code: &str) -> String {
    format!("{public_url}/auth/join/{code}")
}

pub fn reset_url(public_url: &str, code: &str) -> String {
    format!("{public_url}/auth/reset/{code}")
}

/// A new link to set the account's password; earlier ones stop working. `created_by`
/// `None`: the server's command line. Returns the code.
pub fn make_reset(
    conn: &Connection,
    user_id: &str,
    created_by: Option<&str>,
    now: i64,
) -> Result<String> {
    auth_links::revoke_resets(conn, user_id, now)?;
    let (code, hash) = new_code();
    auth_links::insert(
        conn,
        &NewLink {
            id: &new_id(),
            code_hash: &hash,
            kind: RESET,
            user_id: Some(user_id),
            workspace_id: None,
            roles: &[],
            positions: &[],
            created_by,
            now,
            expires_at: now + RESET_MS,
        },
    )?;
    Ok(code)
}
