//! Members: a user in a workspace, from invitation to leaving. A member row is never
//! deleted (the journal refers to it); someone invited again gets their old row back.

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;

/// An invitation not answered in this time is no longer valid.
pub const INVITATION_TTL_MS: i64 = 30 * 24 * 3600 * 1000;

#[derive(Clone, Debug, Serialize)]
pub struct Member {
    pub id: String,
    pub user: MemberUser,
    /// `active`, `invited`, `expired` (invited too long ago), `declined`, `revoked`,
    /// `left` or `removed`.
    pub status: String,
    pub owner: bool,
    pub positions: Vec<String>,
    pub revision: i64,
    /// Member who sent the invitation.
    pub invited_by: Option<String>,
    #[serde(serialize_with = "super::ts::option")]
    pub invited_at: Option<i64>,
    #[serde(serialize_with = "super::ts::serialize")]
    pub joined_at: i64,
    #[serde(serialize_with = "super::ts::option")]
    pub left_at: Option<i64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct MemberUser {
    pub public_id: String,
    pub username: String,
}

impl Member {
    pub fn is(&self, status: &str) -> bool {
        self.status == status
    }
}

const COLS: &str = "m.id, u.public_id, u.username, m.status, m.revision, m.invited_by, m.invited_at, m.joined_at, m.left_at,
     (w.owner_user_id = m.user_id),
     (SELECT json_group_array(mp.position_id) FROM member_positions mp WHERE mp.member_id = m.id)";
const FROM: &str = "FROM members m JOIN users u ON u.public_id = m.user_id JOIN workspaces w ON w.id = m.workspace_id";

fn from_row(r: &Row, now: i64) -> rusqlite::Result<Member> {
    let mut status: String = r.get(3)?;
    let invited_at: Option<i64> = r.get(6)?;
    if status == "invited" && invited_at.is_some_and(|t| now - t > INVITATION_TTL_MS) {
        status = "expired".into();
    }
    let positions: String = r.get(10)?;
    let mut positions: Vec<String> = serde_json::from_str(&positions).unwrap_or_default();
    positions.sort();
    Ok(Member {
        id: r.get(0)?,
        user: MemberUser {
            public_id: r.get(1)?,
            username: r.get(2)?,
        },
        status,
        revision: r.get(4)?,
        invited_by: r.get(5)?,
        invited_at,
        joined_at: r.get(7)?,
        left_at: r.get(8)?,
        owner: r.get(9)?,
        positions,
    })
}

/// The creator of a workspace: active from the start.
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

pub fn get(conn: &Connection, workspace_id: &str, id: &str, now: i64) -> Result<Option<Member>> {
    Ok(conn
        .prepare_cached(&format!(
            "SELECT {COLS} {FROM} WHERE m.id = ?1 AND m.workspace_id = ?2"
        ))?
        .query_row(params![id, workspace_id], |r| from_row(r, now))
        .optional()?)
}

pub fn find_by_user(
    conn: &Connection,
    workspace_id: &str,
    user_id: &str,
    now: i64,
) -> Result<Option<Member>> {
    Ok(conn
        .prepare_cached(&format!(
            "SELECT {COLS} {FROM} WHERE m.workspace_id = ?1 AND m.user_id = ?2"
        ))?
        .query_row(params![workspace_id, user_id], |r| from_row(r, now))
        .optional()?)
}

/// The member ID of the workspace's owner.
pub fn owner(conn: &Connection, workspace_id: &str) -> Result<String> {
    Ok(conn.query_row(
        "SELECT m.id FROM members m JOIN workspaces w
           ON w.id = m.workspace_id AND w.owner_user_id = m.user_id
         WHERE w.id = ?1",
        [workspace_id],
        |r| r.get(0),
    )?)
}

pub fn list(conn: &Connection, workspace_id: &str, now: i64) -> Result<Vec<Member>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLS} {FROM} WHERE m.workspace_id = ?1 ORDER BY m.joined_at, m.id"
    ))?;
    let rows = stmt.query_map([workspace_id], |r| from_row(r, now))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Active members and invitations still waiting for an answer.
pub fn count_taken(conn: &Connection, workspace_id: &str, now: i64) -> Result<(i64, i64)> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FILTER (WHERE status = 'active'),
                COUNT(*) FILTER (WHERE status = 'invited' AND invited_at >= ?2)
         FROM members WHERE workspace_id = ?1",
        params![workspace_id, now - INVITATION_TTL_MS],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?)
}

/// Invite: a new row, or the old row of someone who was a member or invited before.
pub fn invite(
    conn: &Connection,
    id: &str,
    workspace_id: &str,
    user_id: &str,
    invited_by: &str,
    at: i64,
) -> Result<String> {
    Ok(conn.query_row(
        "INSERT INTO members (id, workspace_id, user_id, status, joined_at, invited_by, invited_at)
         VALUES (?1, ?2, ?3, 'invited', ?5, ?4, ?5)
         ON CONFLICT (workspace_id, user_id) DO UPDATE SET status = 'invited', invited_by = ?4,
             invited_at = ?5, left_at = NULL, revision = revision + 1
         RETURNING id",
        params![id, workspace_id, user_id, invited_by, at],
        |r| r.get(0),
    )?)
}

/// A new status. `active` also sets the joining time; `left` and `removed` the leaving one.
pub fn set_status(conn: &Connection, id: &str, status: &str, at: i64) -> Result<()> {
    conn.execute(
        "UPDATE members SET status = ?2, revision = revision + 1,
             joined_at = CASE WHEN ?2 = 'active' THEN ?3 ELSE joined_at END,
             left_at = CASE WHEN ?2 IN ('left', 'removed') THEN ?3 ELSE left_at END
         WHERE id = ?1",
        params![id, status, at],
    )?;
    Ok(())
}

pub fn set_positions(conn: &Connection, id: &str, positions: &[String]) -> Result<()> {
    conn.execute("DELETE FROM member_positions WHERE member_id = ?1", [id])?;
    let mut stmt = conn
        .prepare_cached("INSERT INTO member_positions (member_id, position_id) VALUES (?1, ?2)")?;
    for p in positions {
        stmt.execute(params![id, p])?;
    }
    conn.execute(
        "UPDATE members SET revision = revision + 1 WHERE id = ?1",
        [id],
    )?;
    Ok(())
}

/// An invitation as its addressee sees it.
#[derive(Debug, Serialize)]
pub struct Invitation {
    /// The member ID: accept or decline by it.
    pub id: String,
    pub workspace: InvitedTo,
    /// Username of who invited.
    pub invited_by: Option<String>,
    #[serde(serialize_with = "super::ts::serialize")]
    pub invited_at: i64,
    #[serde(serialize_with = "super::ts::serialize")]
    pub expires_at: i64,
}

#[derive(Debug, Serialize)]
pub struct InvitedTo {
    pub id: String,
    pub name: String,
}

/// Open invitations of a user, newest first.
pub fn invitations(conn: &Connection, user_id: &str, now: i64) -> Result<Vec<Invitation>> {
    let mut stmt = conn.prepare_cached(
        "SELECT m.id, w.id, w.name, iu.username, m.invited_at
         FROM members m JOIN workspaces w ON w.id = m.workspace_id
         LEFT JOIN members im ON im.id = m.invited_by
         LEFT JOIN users iu ON iu.public_id = im.user_id
         WHERE m.user_id = ?1 AND m.status = 'invited' AND m.invited_at >= ?2
         ORDER BY m.invited_at DESC",
    )?;
    let rows = stmt.query_map(params![user_id, now - INVITATION_TTL_MS], |r| {
        let at: i64 = r.get(4)?;
        Ok(Invitation {
            id: r.get(0)?,
            workspace: InvitedTo {
                id: r.get(1)?,
                name: r.get(2)?,
            },
            invited_by: r.get(3)?,
            invited_at: at,
            expires_at: at + INVITATION_TTL_MS,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// A member by ID for its user, in any workspace: for answering an invitation.
pub fn find_for_user(
    conn: &Connection,
    id: &str,
    user_id: &str,
    now: i64,
) -> Result<Option<(String, Member)>> {
    Ok(conn
        .prepare_cached(&format!(
            "SELECT {COLS}, m.workspace_id {FROM} WHERE m.id = ?1 AND m.user_id = ?2"
        ))?
        .query_row(params![id, user_id], |r| {
            Ok((r.get(11)?, from_row(r, now)?))
        })
        .optional()?)
}
