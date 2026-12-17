//! Members: a user in a workspace. Stage 1 has only the creator; invitations, positions
//! and roles come in stage 2 (docs/006).

use anyhow::Result;
use rusqlite::{params, Connection};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct Member {
    pub id: String,
    pub user: MemberUser,
    pub status: String,
    #[serde(serialize_with = "super::ts::serialize")]
    pub joined_at: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct MemberUser {
    pub public_id: String,
    pub username: String,
}

pub fn insert(
    conn: &Connection,
    id: &str,
    workspace_id: &str,
    user_id: &str,
    at: i64,
) -> Result<()> {
    conn.execute(
        "INSERT INTO members (id, workspace_id, user_id, status, joined_at) VALUES (?1, ?2, ?3, 'active', ?4)",
        params![id, workspace_id, user_id, at],
    )?;
    Ok(())
}

pub fn list(conn: &Connection, workspace_id: &str) -> Result<Vec<Member>> {
    let mut stmt = conn.prepare_cached(
        "SELECT m.id, u.public_id, u.username, m.status, m.joined_at
         FROM members m JOIN users u ON u.public_id = m.user_id
         WHERE m.workspace_id = ?1 ORDER BY m.joined_at, m.id",
    )?;
    let rows = stmt.query_map([workspace_id], |r| {
        Ok(Member {
            id: r.get(0)?,
            user: MemberUser {
                public_id: r.get(1)?,
                username: r.get(2)?,
            },
            status: r.get(3)?,
            joined_at: r.get(4)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}
