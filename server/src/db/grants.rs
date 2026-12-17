//! Role assignments, point grants and visibility rules of a workspace. Each is a small
//! row of strings (see migration 3); they are created and deleted, never edited.

use anyhow::Result;
use rusqlite::{params, Connection};
use serde::Serialize;

/// A role given to a subject on an object.
#[derive(Clone, Debug, Serialize)]
pub struct Assignment {
    pub id: String,
    pub role: String,
    pub subject: String,
    pub scope: String,
    #[serde(serialize_with = "super::ts::serialize")]
    pub created_at: i64,
}

/// Allow or deny one permission to a subject on an object.
#[derive(Clone, Debug, Serialize)]
pub struct Grant {
    pub id: String,
    pub subject: String,
    pub permission: String,
    pub scope: String,
    /// `allow` or `deny`.
    pub effect: String,
    #[serde(serialize_with = "super::ts::serialize")]
    pub created_at: i64,
}

/// See (`allow`) or hide (`deny`) the records of a target.
#[derive(Clone, Debug, Serialize)]
pub struct VisibilityRule {
    pub id: String,
    pub subject: String,
    pub target: String,
    pub effect: String,
    #[serde(serialize_with = "super::ts::serialize")]
    pub created_at: i64,
}

pub fn insert_assignment(conn: &Connection, ws: &str, a: &Assignment) -> Result<bool> {
    Ok(conn.execute(
        "INSERT INTO role_assignments (id, workspace_id, role_id, subject, scope, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT DO NOTHING",
        params![a.id, ws, a.role, a.subject, a.scope, a.created_at],
    )? == 1)
}

pub fn insert_grant(conn: &Connection, ws: &str, g: &Grant) -> Result<bool> {
    Ok(conn.execute(
        "INSERT INTO grants (id, workspace_id, subject, permission, scope, effect, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT DO NOTHING",
        params![g.id, ws, g.subject, g.permission, g.scope, g.effect, g.created_at],
    )? == 1)
}

pub fn insert_rule(conn: &Connection, ws: &str, v: &VisibilityRule) -> Result<bool> {
    Ok(conn.execute(
        "INSERT INTO visibility_rules (id, workspace_id, subject, target, effect, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT DO NOTHING",
        params![v.id, ws, v.subject, v.target, v.effect, v.created_at],
    )? == 1)
}

pub fn assignments(conn: &Connection, ws: &str) -> Result<Vec<Assignment>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, role_id, subject, scope, created_at FROM role_assignments WHERE workspace_id = ?1 ORDER BY id",
    )?;
    let rows = stmt.query_map([ws], |r| {
        Ok(Assignment {
            id: r.get(0)?,
            role: r.get(1)?,
            subject: r.get(2)?,
            scope: r.get(3)?,
            created_at: r.get(4)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn grants(conn: &Connection, ws: &str) -> Result<Vec<Grant>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, subject, permission, scope, effect, created_at FROM grants WHERE workspace_id = ?1 ORDER BY id",
    )?;
    let rows = stmt.query_map([ws], |r| {
        Ok(Grant {
            id: r.get(0)?,
            subject: r.get(1)?,
            permission: r.get(2)?,
            scope: r.get(3)?,
            effect: r.get(4)?,
            created_at: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn rules(conn: &Connection, ws: &str) -> Result<Vec<VisibilityRule>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, subject, target, effect, created_at FROM visibility_rules WHERE workspace_id = ?1 ORDER BY id",
    )?;
    let rows = stmt.query_map([ws], |r| {
        Ok(VisibilityRule {
            id: r.get(0)?,
            subject: r.get(1)?,
            target: r.get(2)?,
            effect: r.get(3)?,
            created_at: r.get(4)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Which of the three tables a row lives in.
#[derive(Clone, Copy)]
pub enum Kind {
    Assignment,
    Grant,
    Rule,
}

impl Kind {
    fn table(self) -> &'static str {
        match self {
            Kind::Assignment => "role_assignments",
            Kind::Grant => "grants",
            Kind::Rule => "visibility_rules",
        }
    }
}

/// Delete one row; the row as JSON for the journal, or `None` if there is none.
pub fn delete(
    conn: &Connection,
    kind: Kind,
    ws: &str,
    id: &str,
) -> Result<Option<serde_json::Value>> {
    let found = match kind {
        Kind::Assignment => assignments(conn, ws)?
            .into_iter()
            .find(|a| a.id == id)
            .map(serde_json::to_value),
        Kind::Grant => grants(conn, ws)?
            .into_iter()
            .find(|g| g.id == id)
            .map(serde_json::to_value),
        Kind::Rule => rules(conn, ws)?
            .into_iter()
            .find(|v| v.id == id)
            .map(serde_json::to_value),
    };
    let Some(value) = found.transpose()? else {
        return Ok(None);
    };
    conn.execute(
        &format!(
            "DELETE FROM {} WHERE id = ?1 AND workspace_id = ?2",
            kind.table()
        ),
        params![id, ws],
    )?;
    Ok(Some(value))
}

/// Everything given to or about a member: dropped when they leave or are removed.
pub fn delete_about(conn: &Connection, ws: &str, member_id: &str) -> Result<usize> {
    let who = format!("member:{member_id}");
    let mut n = 0;
    for sql in [
        "DELETE FROM role_assignments WHERE workspace_id = ?1 AND subject = ?2",
        "DELETE FROM grants WHERE workspace_id = ?1 AND subject = ?2",
        "DELETE FROM visibility_rules WHERE workspace_id = ?1 AND (subject = ?2 OR target = ?2)",
    ] {
        n += conn.execute(sql, params![ws, who])?;
    }
    Ok(n)
}
