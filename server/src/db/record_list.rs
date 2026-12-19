//! Record lists: filters, sorting and keyset cursors over one schema table (docs/007).

use anyhow::Result;
use rusqlite::types::Value as Sql;
use rusqlite::{params_from_iter, Connection};

use super::records::{from_row, owner_index, select, Record};
use crate::fields::Op;
use crate::packages::Schema;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Deleted {
    Exclude,
    Include,
    Only,
}

/// What a filter or the sort compares: a column of the schema table, or a user field
/// read from `extra` (see [`super::extra`]).
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Column(String),
    /// The user field's definition as JSON.
    Extra(String),
}

impl Target {
    /// The SQL expression; a user field's definition becomes a bound parameter.
    fn sql(&self, values: &mut Vec<Sql>) -> String {
        match self {
            Target::Column(c) => format!("\"{c}\""),
            Target::Extra(def) => {
                values.push(Sql::Text(def.clone()));
                format!("crm_extra(extra, ?{})", values.len())
            }
        }
    }
}

pub struct Filter {
    pub target: Target,
    pub op: Op,
    pub value: Option<Sql>,
}

pub struct ListQuery {
    pub collection_id: String,
    pub filters: Vec<Filter>,
    /// What to sort on; `None`: by ID (creation order). Ties are broken by ID.
    pub sort: Option<Target>,
    pub desc: bool,
    /// Keyset cursor: the sort value and ID of the last record of the previous page.
    pub after: Option<(Sql, String)>,
    pub limit: usize,
    pub deleted: Deleted,
    /// Only records of these owners (JSON list of member IDs); `None`: everyone's.
    pub owners: Option<String>,
}

/// Up to this many owners, the owner index reads only their records; SQLite would
/// otherwise walk the whole collection in ID order (3.6 ms against 0.15 ms on 100k
/// records with two visible owners). With more owners its own plan is as fast.
const FEW_OWNERS: usize = 100;

/// `INDEXED BY` for few visible owners; the index holds only live records.
fn index_hint(q: &ListQuery, schema: &Schema) -> String {
    match &q.owners {
        Some(list) if q.deleted == Deleted::Exclude && list.matches(',').count() < FEW_OWNERS => {
            format!(" INDEXED BY \"{}\"", owner_index(&schema.table))
        }
        _ => String::new(),
    }
}

/// One filter over the SQL expression `c` and the bound value `v`. Offline clients
/// filter the same way (`web/js/offline/local-query.js`); both are checked against the
/// examples in `web/tests/query-cases.json`.
pub fn op_sql(op: Op, c: &str, v: &str) -> String {
    match op {
        Op::Eq => format!("{c} = {v}"),
        Op::Ne => format!("({c} IS NULL OR {c} <> {v})"),
        Op::Lt => format!("{c} < {v}"),
        Op::Lte => format!("{c} <= {v}"),
        Op::Gt => format!("{c} > {v}"),
        Op::Gte => format!("{c} >= {v}"),
        Op::Empty => format!("{c} IS NULL"),
        Op::NotEmpty => format!("{c} IS NOT NULL"),
        Op::Contains => format!("crm_contains({c}, {v})"),
    }
}

/// The order of a list: by the sorted expression (SQLite puts NULL first ascending),
/// ties by ID; without one by ID, which is creation order.
pub fn order_sql(sort: Option<&str>, desc: bool) -> String {
    let dir = if desc { "DESC" } else { "ASC" };
    match sort {
        Some(c) => format!(" ORDER BY {c} {dir}, id {dir}"),
        None => format!(" ORDER BY id {dir}"),
    }
}

/// ` AND <filter>` for each filter, binding their values after `values`.
pub fn filters_sql(filters: &[Filter], values: &mut Vec<Sql>) -> String {
    let mut sql = String::new();
    for f in filters {
        let c = f.target.sql(values);
        let v = match &f.value {
            Some(v) => {
                values.push(v.clone());
                format!("?{}", values.len())
            }
            None => String::new(),
        };
        sql += &format!(" AND {}", op_sql(f.op, &c, &v));
    }
    sql
}

/// Does one record pass the filters? The same SQL as lists use, so a process step's
/// conditions mean what a view's filters mean.
pub fn matches(conn: &Connection, schema: &Schema, id: &str, filters: &[Filter]) -> Result<bool> {
    let mut values = vec![Sql::Text(id.to_string())];
    let cond = filters_sql(filters, &mut values);
    let sql = format!(
        "SELECT EXISTS (SELECT 1 FROM \"{}\" WHERE id = ?1{cond})",
        schema.table
    );
    Ok(conn
        .prepare_cached(&sql)?
        .query_row(params_from_iter(values), |r| r.get(0))?)
}

fn conditions(q: &ListQuery, with_cursor: bool) -> (String, Vec<Sql>) {
    let mut sql = String::from(" WHERE collection_id = ?1");
    let mut values = vec![Sql::Text(q.collection_id.clone())];
    let push = |values: &mut Vec<Sql>, v: Sql| {
        values.push(v);
        format!("?{}", values.len())
    };
    match q.deleted {
        Deleted::Exclude => sql += " AND deleted_at IS NULL",
        Deleted::Only => sql += " AND deleted_at IS NOT NULL",
        Deleted::Include => {}
    }
    if let Some(list) = &q.owners {
        let v = push(&mut values, Sql::Text(list.clone()));
        sql += &format!(" AND owner_member_id IN (SELECT value FROM json_each({v}))");
    }
    sql += &filters_sql(&q.filters, &mut values);
    if let (true, Some((value, id))) = (with_cursor, &q.after) {
        let id = push(&mut values, Sql::Text(id.clone()));
        let gt = if q.desc { "<" } else { ">" };
        let sort = q.sort.as_ref().map(|t| t.sql(&mut values));
        sql += &match (sort, value) {
            (None, _) => format!(" AND id {gt} {id}"),
            // SQLite sorts NULL first ascending, last descending.
            (Some(c), Sql::Null) if !q.desc => {
                format!(" AND (({c} IS NULL AND id > {id}) OR {c} IS NOT NULL)")
            }
            (Some(c), Sql::Null) => format!(" AND {c} IS NULL AND id < {id}"),
            (Some(c), v) => {
                let v = push(&mut values, v.clone());
                let nulls = if q.desc {
                    format!(" OR {c} IS NULL")
                } else {
                    String::new()
                };
                format!(" AND ({c} {gt} {v} OR ({c} = {v} AND id {gt} {id}){nulls})")
            }
        };
    }
    (sql, values)
}

/// One page; `limit + 1` rows are read so the caller knows whether more follow.
pub fn list(conn: &Connection, schema: &Schema, q: &ListQuery) -> Result<Vec<Record>> {
    let (cond, mut values) = conditions(q, true);
    let sort = q.sort.as_ref().map(|t| t.sql(&mut values));
    let order = order_sql(sort.as_deref(), q.desc);
    values.push(Sql::Integer(q.limit as i64 + 1));
    let sql = format!(
        "{}{}{cond}{order} LIMIT ?{}",
        select(schema),
        index_hint(q, schema),
        values.len()
    );
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map(params_from_iter(values), |r| from_row(schema, r))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn count(conn: &Connection, schema: &Schema, q: &ListQuery) -> Result<i64> {
    let (cond, values) = conditions(q, false);
    let sql = format!(
        "SELECT COUNT(*) FROM \"{}\"{}{cond}",
        schema.table,
        index_hint(q, schema)
    );
    Ok(conn
        .prepare_cached(&sql)?
        .query_row(params_from_iter(values), |r| r.get(0))?)
}

/// The sorted value of a record, for building a cursor.
pub fn sort_value(conn: &Connection, schema: &Schema, id: &str, target: &Target) -> Result<Sql> {
    let mut values = vec![Sql::Text(id.to_string())];
    let expr = target.sql(&mut values);
    Ok(conn
        .prepare_cached(&format!(
            "SELECT {expr} FROM \"{}\" WHERE id = ?1",
            schema.table
        ))?
        .query_row(params_from_iter(values), |r| r.get(0))?)
}
