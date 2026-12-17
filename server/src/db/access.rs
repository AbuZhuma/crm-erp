//! Loading the access data of a workspace in one go (see `crate::access`), and the
//! version that tells when it must be loaded again.

use anyhow::Result;
use rusqlite::Connection;
use std::collections::{BTreeMap, HashMap};

use super::grants;
use crate::access::model::{Assignment, Grant, MemberInfo, Rule};
use crate::access::{Data, Scope, Subject, Target};

/// Something about access changed: members, positions, roles, grants, rules, or the place
/// of a section or collection. Cached snapshots of older versions are no longer used.
pub fn bump(conn: &Connection, workspace_id: &str) -> Result<()> {
    conn.prepare_cached("UPDATE workspaces SET access_version = access_version + 1 WHERE id = ?1")?
        .execute([workspace_id])?;
    Ok(())
}

fn pairs(conn: &Connection, sql: &str, ws: &str) -> Result<Vec<(String, Option<String>)>> {
    let mut stmt = conn.prepare_cached(sql)?;
    let rows = stmt.query_map([ws], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Everything the rules need. `package_roles` are the roles of the packages.
pub fn load(
    conn: &Connection,
    ws: &str,
    package_roles: &BTreeMap<String, Vec<String>>,
) -> Result<Data> {
    let owner: String = conn
        .prepare_cached(
            "SELECT m.id FROM members m JOIN workspaces w ON w.id = m.workspace_id AND w.owner_user_id = m.user_id WHERE w.id = ?1",
        )?
        .query_row([ws], |r| r.get(0))?;
    let mut members: HashMap<String, MemberInfo> = pairs(
        conn,
        "SELECT id, status FROM members WHERE workspace_id = ?1",
        ws,
    )?
    .into_iter()
    .map(|(id, status)| {
        let info = MemberInfo {
            active: status.as_deref() == Some("active"),
            positions: Vec::new(),
        };
        (id, info)
    })
    .collect();
    let held = pairs(
        conn,
        "SELECT mp.member_id, mp.position_id FROM member_positions mp
         JOIN positions p ON p.id = mp.position_id AND p.archived_at IS NULL WHERE p.workspace_id = ?1",
        ws,
    )?;
    for (member, position) in held {
        if let (Some(m), Some(p)) = (members.get_mut(&member), position) {
            m.positions.push(p);
        }
    }
    let positions = pairs(
        conn,
        "SELECT id, parent_id FROM positions WHERE workspace_id = ?1 AND archived_at IS NULL",
        ws,
    )?
    .into_iter()
    .collect();
    let sections = pairs(
        conn,
        "SELECT id, parent_id FROM sections WHERE workspace_id = ?1",
        ws,
    )?
    .into_iter()
    .collect();
    let collections = pairs(
        conn,
        "SELECT id, section_id FROM collections WHERE workspace_id = ?1",
        ws,
    )?
    .into_iter()
    .filter_map(|(c, s)| Some((c, s?)))
    .collect();
    let mut roles: HashMap<String, Vec<String>> = package_roles
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    for r in super::roles::list(conn, ws)? {
        if r.archived_at.is_none() {
            roles.insert(r.id, r.permissions);
        }
    }
    let assignments = grants::assignments(conn, ws)?
        .into_iter()
        .filter_map(|a| {
            Some(Assignment {
                subject: Subject::parse(&a.subject)?,
                scope: Scope::parse(&a.scope)?,
                id: a.id,
                role: a.role,
            })
        })
        .collect();
    let grants_ = grants::grants(conn, ws)?
        .into_iter()
        .filter_map(|g| {
            Some(Grant {
                subject: Subject::parse(&g.subject)?,
                scope: Scope::parse(&g.scope)?,
                allow: g.effect == "allow",
                id: g.id,
                permission: g.permission,
            })
        })
        .collect();
    let rules = grants::rules(conn, ws)?
        .into_iter()
        .filter_map(|v| {
            Some(Rule {
                subject: Subject::parse(&v.subject)?,
                target: Target::parse(&v.target)?,
                allow: v.effect == "allow",
                id: v.id,
            })
        })
        .collect();
    Ok(Data {
        owner,
        members,
        positions,
        sections,
        collections,
        roles,
        assignments,
        grants: grants_,
        rules,
    })
}
