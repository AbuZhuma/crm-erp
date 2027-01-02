//! One-time links (docs/051): an invitation into a workspace, or a new password. Only
//! the SHA-256 of the code is kept; a link is used once, before it expires, unless
//! revoked.

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;

pub const INVITE: &str = "invite";
pub const RESET: &str = "reset";

#[derive(Clone, Debug, Serialize)]
pub struct Link {
    pub id: String,
    #[serde(skip)]
    pub user_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace_id: Option<String>,
    pub roles: Vec<String>,
    pub positions: Vec<String>,
    pub created_by: Option<String>,
    #[serde(serialize_with = "super::ts::serialize")]
    pub created_at: i64,
    #[serde(serialize_with = "super::ts::serialize")]
    pub expires_at: i64,
}

/// A link to store; `code_hash` is the hash of the code handed out.
pub struct NewLink<'a> {
    pub id: &'a str,
    pub code_hash: &'a str,
    pub kind: &'a str,
    pub user_id: Option<&'a str>,
    pub workspace_id: Option<&'a str>,
    pub roles: &'a [String],
    pub positions: &'a [String],
    pub created_by: Option<&'a str>,
    pub now: i64,
    pub expires_at: i64,
}

const COLS: &str =
    "id, user_id, workspace_id, roles, positions, created_by, created_at, expires_at";

fn list_of(text: String) -> Vec<String> {
    serde_json::from_str(&text).unwrap_or_default()
}

fn from_row(r: &Row) -> rusqlite::Result<Link> {
    Ok(Link {
        id: r.get(0)?,
        user_id: r.get(1)?,
        workspace_id: r.get(2)?,
        roles: list_of(r.get(3)?),
        positions: list_of(r.get(4)?),
        created_by: r.get(5)?,
        created_at: r.get(6)?,
        expires_at: r.get(7)?,
    })
}

pub fn insert(conn: &Connection, l: &NewLink) -> Result<()> {
    conn.execute(
        "INSERT INTO auth_links (id, code_hash, kind, user_id, workspace_id, roles, positions, created_by, created_at, expires_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            l.id,
            l.code_hash,
            l.kind,
            l.user_id,
            l.workspace_id,
            serde_json::to_string(l.roles)?,
            serde_json::to_string(l.positions)?,
            l.created_by,
            l.now,
            l.expires_at
        ],
    )?;
    Ok(())
}

/// The live link of `kind` with this code: not used, not revoked, not expired.
pub fn live(conn: &Connection, code_hash: &str, kind: &str, now: i64) -> Result<Option<Link>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {COLS} FROM auth_links WHERE code_hash = ?1 AND kind = ?2
                 AND used_at IS NULL AND revoked_at IS NULL AND expires_at > ?3"
            ),
            params![code_hash, kind, now],
            from_row,
        )
        .optional()?)
}

/// Mark the link used; `false` if someone used or revoked it first.
pub fn use_once(conn: &Connection, id: &str, by: &str, now: i64) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE auth_links SET used_at = ?2, used_by = ?3 WHERE id = ?1 AND used_at IS NULL AND revoked_at IS NULL",
        params![id, now, by],
    )? == 1)
}

/// Open invitation links of a workspace, the newest first.
pub fn open_invites(conn: &Connection, workspace_id: &str, now: i64) -> Result<Vec<Link>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLS} FROM auth_links WHERE workspace_id = ?1 AND kind = 'invite'
         AND used_at IS NULL AND revoked_at IS NULL AND expires_at > ?2 ORDER BY created_at DESC"
    ))?;
    let rows = stmt.query_map(params![workspace_id, now], from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn open_invite_count(conn: &Connection, workspace_id: &str, now: i64) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM auth_links WHERE workspace_id = ?1 AND kind = 'invite'
         AND used_at IS NULL AND revoked_at IS NULL AND expires_at > ?2",
        params![workspace_id, now],
        |r| r.get(0),
    )?)
}

/// Revoke an open invitation link of the workspace; `false` if there is none.
pub fn revoke_invite(conn: &Connection, workspace_id: &str, id: &str, now: i64) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE auth_links SET revoked_at = ?3 WHERE id = ?2 AND workspace_id = ?1 AND kind = 'invite'
         AND used_at IS NULL AND revoked_at IS NULL",
        params![workspace_id, id, now],
    )? == 1)
}

/// Earlier reset links of an account stop working when a new one is made.
pub fn revoke_resets(conn: &Connection, user_id: &str, now: i64) -> Result<()> {
    conn.execute(
        "UPDATE auth_links SET revoked_at = ?2 WHERE user_id = ?1 AND kind = 'reset'
         AND used_at IS NULL AND revoked_at IS NULL",
        params![user_id, now],
    )?;
    Ok(())
}

/// Failed sign-ins and registrations, counted for the limits.
pub mod attempts {
    use super::*;

    /// Rows older than this are of no use to any limit.
    const KEEP_MS: i64 = 24 * 3600 * 1000;

    pub fn count(conn: &Connection, key: &str, since: i64) -> Result<i64> {
        Ok(conn.query_row(
            "SELECT COUNT(*) FROM login_attempts WHERE key = ?1 AND at > ?2",
            params![key, since],
            |r| r.get(0),
        )?)
    }

    pub fn add(conn: &Connection, key: &str, now: i64) -> Result<()> {
        conn.execute("DELETE FROM login_attempts WHERE at < ?1", [now - KEEP_MS])?;
        conn.execute(
            "INSERT INTO login_attempts (key, at) VALUES (?1, ?2)",
            params![key, now],
        )?;
        Ok(())
    }

    pub fn clear(conn: &Connection, key: &str) -> Result<()> {
        conn.execute("DELETE FROM login_attempts WHERE key = ?1", [key])?;
        Ok(())
    }
}

/// What server administrators did to accounts.
pub mod admin_log {
    use super::*;

    pub struct Entry {
        pub at: i64,
        pub admin_login: Option<String>,
        pub action: String,
        pub target_login: String,
    }

    /// `admin_id` `None`: the server's command line.
    pub fn add(
        conn: &Connection,
        admin_id: Option<&str>,
        action: &str,
        target_id: &str,
        now: i64,
    ) -> Result<()> {
        conn.execute(
            "INSERT INTO admin_log (at, admin_id, action, target_id) VALUES (?1, ?2, ?3, ?4)",
            params![now, admin_id, action, target_id],
        )?;
        Ok(())
    }

    /// The latest entries, the newest first.
    pub fn latest(conn: &Connection, limit: i64) -> Result<Vec<Entry>> {
        let mut stmt = conn.prepare(
            "SELECT l.at, a.username, l.action, COALESCE(t.username, l.target_id)
             FROM admin_log l LEFT JOIN users a ON a.public_id = l.admin_id
             LEFT JOIN users t ON t.public_id = l.target_id
             ORDER BY l.id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit], |r| {
            Ok(Entry {
                at: r.get(0)?,
                admin_login: r.get(1)?,
                action: r.get(2)?,
                target_login: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}
