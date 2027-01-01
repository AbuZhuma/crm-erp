//! What a workspace leaving the packages (docs/076) writes: records copied from a package
//! table into the table of their own structure, values of user fields moved from `extra`
//! into columns, and the names of package details replaced where the workspace keeps
//! them. The rows in package tables stay as they were, until the package tables go.

use anyhow::Result;
use rusqlite::types::Value as Sql;
use rusqlite::{params, params_from_iter, Connection};

/// Columns every record table has, before the columns of its fields.
const COMMON: &[&str] = &[
    "id",
    "workspace_id",
    "collection_id",
    "revision",
    "owner_member_id",
    "created_at",
    "created_by",
    "updated_at",
    "updated_by",
    "deleted_at",
    "extra",
];

/// Copy every record of the collection, deleted ones too, with `columns` of its fields.
pub fn copy_rows(
    conn: &Connection,
    from: &str,
    to: &str,
    collection_id: &str,
    columns: &[String],
) -> Result<usize> {
    let list: Vec<String> = COMMON
        .iter()
        .map(|c| (*c).to_string())
        .chain(columns.iter().cloned())
        .map(|c| format!("\"{c}\""))
        .collect();
    let list = list.join(", ");
    Ok(conn.execute(
        &format!(
            "INSERT INTO \"{to}\" ({list}) SELECT {list} FROM \"{from}\" WHERE collection_id = ?1"
        ),
        [collection_id],
    )?)
}

/// Does any record of the collection, deleted ones too, have a value in `column`?
pub fn has_values(
    conn: &Connection,
    table: &str,
    collection_id: &str,
    column: &str,
) -> Result<bool> {
    Ok(conn.query_row(
        &format!(
            "SELECT EXISTS (SELECT 1 FROM \"{table}\" WHERE collection_id = ?1 AND \"{column}\" IS NOT NULL)"
        ),
        [collection_id],
        |r| r.get(0),
    )?)
}

/// Records of the collection with something in `extra`, and what.
pub fn extras(
    conn: &Connection,
    table: &str,
    collection_id: &str,
) -> Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT id, extra FROM \"{table}\" WHERE collection_id = ?1 AND extra <> '{{}}'"
    ))?;
    let rows = stmt.query_map([collection_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Write columns of one record and what stays in its `extra`.
pub fn set_columns(
    conn: &Connection,
    table: &str,
    id: &str,
    columns: &[(String, Sql)],
    extra: &str,
) -> Result<()> {
    let sets: Vec<String> = columns
        .iter()
        .enumerate()
        .map(|(n, (c, _))| format!("\"{c}\" = ?{}", n + 3))
        .collect();
    let mut sql = format!("UPDATE \"{table}\" SET extra = ?2");
    for s in sets {
        sql.push_str(", ");
        sql.push_str(&s);
    }
    sql.push_str(" WHERE id = ?1");
    let values = [Sql::Text(id.to_string()), Sql::Text(extra.to_string())]
        .into_iter()
        .chain(columns.iter().map(|(_, v)| v.clone()));
    conn.execute(&sql, params_from_iter(values))?;
    Ok(())
}

/// The collection is an own table now: its schema, structure, processes and actions;
/// user fields are part of the structure.
pub fn set_structure(
    conn: &Connection,
    id: &str,
    schema_id: &str,
    own: &str,
    processes: &str,
    actions: &str,
) -> Result<()> {
    conn.execute(
        "UPDATE collections SET schema_id = ?2, own = ?3, fields = '[]', processes = ?4, actions = ?5,
                                revision = revision + 1
         WHERE id = ?1",
        params![id, schema_id, own, processes, actions],
    )?;
    Ok(())
}

/// Sections no longer name the package template they were made from.
pub fn forget_templates(conn: &Connection, workspace_id: &str) -> Result<usize> {
    Ok(conn.execute(
        "UPDATE sections SET template_id = NULL, revision = revision + 1
         WHERE workspace_id = ?1 AND template_id IS NOT NULL",
        [workspace_id],
    )?)
}

/// A rule of a package turned on in a section becomes an own rule.
pub fn set_rule(conn: &Connection, id: &str, rule: &str, def: &str) -> Result<()> {
    conn.execute(
        "UPDATE rules SET rule = ?2, def = ?3, revision = revision + 1 WHERE id = ?1",
        params![id, rule, def],
    )?;
    Ok(())
}

/// Timed steps waiting for records of the collection follow the process's new ID; when
/// they are due does not change.
pub fn rename_steps(conn: &Connection, collection_id: &str, from: &str, to: &str) -> Result<()> {
    conn.execute(
        "UPDATE jobs SET key = replace(key, ':' || ?2 || ':', ':' || ?3 || ':'),
                         payload = json_set(payload, '$.process', ?3)
         WHERE kind = 'step' AND json_extract(payload, '$.collection') = ?1
           AND json_extract(payload, '$.process') = ?2",
        params![collection_id, from, to],
    )?;
    Ok(())
}

/// Grants of `<kind>.<from>` and everything under it name `<kind>.<to>` instead.
pub fn rename_grants(conn: &Connection, workspace_id: &str, from: &str, to: &str) -> Result<()> {
    conn.execute(
        "UPDATE grants SET permission = ?3 || substr(permission, length(?2) + 1)
         WHERE workspace_id = ?1
           AND (permission = ?2 OR substr(permission, 1, length(?2) + 1) = ?2 || '.')",
        params![workspace_id, from, to],
    )?;
    Ok(())
}

/// Assignments of a package role go to the workspace's role made from it.
pub fn reassign_role(conn: &Connection, workspace_id: &str, from: &str, to: &str) -> Result<()> {
    conn.execute(
        "UPDATE role_assignments SET role_id = ?3 WHERE workspace_id = ?1 AND role_id = ?2",
        params![workspace_id, from, to],
    )?;
    Ok(())
}

/// Package roles given in the workspace.
pub fn package_roles(conn: &Connection, workspace_id: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT role_id FROM role_assignments
         WHERE workspace_id = ?1 AND role_id NOT IN (SELECT id FROM roles WHERE workspace_id = ?1)
         ORDER BY role_id",
    )?;
    let rows = stmt.query_map([workspace_id], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Workspaces with a table still made from a package schema, or a section that still
/// names its package template.
pub fn on_packages(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT workspace_id FROM collections WHERE own IS NULL
         UNION SELECT workspace_id FROM sections WHERE template_id IS NOT NULL
         ORDER BY 1",
    )?;
    let rows = stmt.query_map([], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}
