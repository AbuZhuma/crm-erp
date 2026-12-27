//! Deleting a workspace for good (docs/060): every row it owns in every table, the data
//! tables of its own structures, nothing of other workspaces. Files on disk go after the
//! transaction commits, by the caller.

use anyhow::Result;
use rusqlite::{params, Connection};

/// Tables keyed by `workspace_id`, children before parents, so foreign keys hold at
/// every step. Rule runs and member positions have no `workspace_id`; they go first.
const OWNED: &[&str] = &[
    // What was installed here from the marketplace (docs/072): its count of installs drops.
    "market_installs",
    "files",
    "jobs",
    "stopwatches",
    "record_index",
    "changes",
    "grants",
    "visibility_rules",
    "role_assignments",
    "roles",
    "forms",
    "pages",
    "rules",
    "collections",
    "sections",
    "positions",
    "members",
];

pub fn delete(conn: &Connection, ws: &str) -> Result<()> {
    drop_own_tables(conn, ws)?;
    for table in data_tables(conn)? {
        conn.execute(
            &format!("DELETE FROM \"{table}\" WHERE workspace_id = ?1"),
            [ws],
        )?;
    }
    conn.execute(
        "DELETE FROM rule_runs WHERE rule_id IN (SELECT id FROM rules WHERE workspace_id = ?1)",
        [ws],
    )?;
    conn.execute(
        "DELETE FROM member_positions
         WHERE member_id IN (SELECT id FROM members WHERE workspace_id = ?1)",
        [ws],
    )?;
    for table in OWNED {
        conn.execute(
            &format!("DELETE FROM {table} WHERE workspace_id = ?1"),
            [ws],
        )?;
    }
    conn.execute("DELETE FROM workspaces WHERE id = ?1", [ws])?;
    Ok(())
}

/// Every table made from a schema, as `schema_tables` remembers them.
fn data_tables(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT table_name FROM schema_tables ORDER BY table_name")?;
    let names = stmt
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(names)
}

/// An own structure belongs to one collection of one workspace: its table goes whole.
fn drop_own_tables(conn: &Connection, ws: &str) -> Result<()> {
    let mut stmt = conn.prepare(
        "SELECT t.schema_id, t.table_name FROM schema_tables t
         JOIN collections c ON c.schema_id = t.schema_id
         WHERE c.workspace_id = ?1 AND c.own IS NOT NULL",
    )?;
    let own = stmt
        .query_map(params![ws], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<Vec<(String, String)>>>()?;
    for (schema, table) in own {
        conn.execute_batch(&format!("DROP TABLE IF EXISTS \"{table}\""))?;
        conn.execute("DELETE FROM schema_tables WHERE schema_id = ?1", [schema])?;
    }
    Ok(())
}
