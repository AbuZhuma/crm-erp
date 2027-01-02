//! API tokens. Only the SHA-256 of a token is stored; the token itself is shown once.

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;

use super::users::{self, User};

#[derive(Clone, Debug, Serialize)]
pub struct Token {
    pub id: String,
    #[serde(skip)]
    pub user_id: String,
    pub name: String,
    pub read_only: bool,
    /// Workspaces the token may use; `None`: all of the user's.
    pub workspaces: Option<Vec<String>>,
    #[serde(serialize_with = "super::ts::serialize")]
    pub created_at: i64,
    #[serde(serialize_with = "super::ts::option")]
    pub expires_at: Option<i64>,
    #[serde(serialize_with = "super::ts::option")]
    pub last_used_at: Option<i64>,
}

const COLS: &str = "t.id, t.user_id, t.name, t.read_only, t.workspaces, t.created_at, t.expires_at, t.last_used_at";

fn from_row(r: &Row) -> rusqlite::Result<Token> {
    let workspaces: Option<String> = r.get(4)?;
    Ok(Token {
        id: r.get(0)?,
        user_id: r.get(1)?,
        name: r.get(2)?,
        read_only: r.get(3)?,
        workspaces: workspaces.and_then(|w| serde_json::from_str(&w).ok()),
        created_at: r.get(5)?,
        expires_at: r.get(6)?,
        last_used_at: r.get(7)?,
    })
}

pub fn insert(conn: &Connection, t: &Token, token_hash: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO api_tokens (id, user_id, name, token_hash, read_only, workspaces, created_at, expires_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            t.id,
            t.user_id,
            t.name,
            token_hash,
            t.read_only,
            t.workspaces.as_ref().map(serde_json::to_string).transpose()?,
            t.created_at,
            t.expires_at
        ],
    )?;
    Ok(())
}

/// A live token (not revoked, not expired) and its owner.
pub fn find_live(conn: &Connection, token_hash: &str, now: i64) -> Result<Option<(Token, User)>> {
    let user_cols = users::COLS
        .split(", ")
        .map(|c| format!("u.{c}"))
        .collect::<Vec<_>>()
        .join(", ");
    Ok(conn
        .prepare_cached(&format!(
            "SELECT {COLS}, {user_cols} FROM api_tokens t JOIN users u ON u.public_id = t.user_id
             WHERE t.token_hash = ?1 AND t.revoked_at IS NULL AND (t.expires_at IS NULL OR t.expires_at > ?2)
               AND u.blocked_at IS NULL"
        ))?
        .query_row(params![token_hash, now], |r| {
            let token = from_row(r)?;
            let user = users::from_row_at(r, 8)?;
            Ok((token, user))
        })
        .optional()?)
}

pub fn list(conn: &Connection, user_id: &str) -> Result<Vec<Token>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLS} FROM api_tokens t WHERE t.user_id = ?1 AND t.revoked_at IS NULL ORDER BY t.id"
    ))?;
    let rows = stmt.query_map([user_id], from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn count_live(conn: &Connection, user_id: &str) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM api_tokens WHERE user_id = ?1 AND revoked_at IS NULL",
        [user_id],
        |r| r.get(0),
    )?)
}

/// `false` if there is no such live token of this user.
pub fn revoke(conn: &Connection, user_id: &str, id: &str, now: i64) -> Result<bool> {
    let n = conn.execute(
        "UPDATE api_tokens SET revoked_at = ?3 WHERE id = ?1 AND user_id = ?2 AND revoked_at IS NULL",
        params![id, user_id, now],
    )?;
    Ok(n == 1)
}

pub fn touch(conn: &Connection, id: &str, now: i64) -> Result<()> {
    conn.execute(
        "UPDATE api_tokens SET last_used_at = ?2 WHERE id = ?1",
        params![id, now],
    )?;
    Ok(())
}
