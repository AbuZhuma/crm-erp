//! Metrics in SQL (docs/023): one aggregate query over a collection's live records the
//! member sees, grouped by the start of a period, by an option, or not at all.

use anyhow::Result;
use rusqlite::types::Value as Sql;
use rusqlite::{params_from_iter, Connection};

use super::record_list::{filters_sql, Filter};
use crate::metrics::def::{Agg, Part, Period};
use crate::packages::Schema;

/// How rows are grouped.
pub enum Key {
    None,
    /// By the period of a date column; `tz` turns moments into the member's days.
    Bucket {
        column: String,
        period: Period,
        tz: String,
    },
    /// By the weekday or the hour of a date column, in the zone `tz`.
    Part {
        column: String,
        part: Part,
        tz: String,
    },
    /// By the value of a choice column.
    Column(String),
}

pub struct MetricSql<'a> {
    pub schema: &'a Schema,
    pub collection_id: &'a str,
    /// Only records of these owners (JSON list of member IDs); `None`: everyone's.
    pub owners: Option<&'a str>,
    pub filters: Vec<Filter>,
    pub agg: Agg,
    /// The integer column of the value; none for counts.
    pub value: Option<String>,
    /// The currency column of a money value.
    pub currency: Option<String>,
    /// A choice column and a JSON list of its options that count negative.
    pub sign: Option<(String, String)>,
    pub key: Key,
    /// The column of the second breakdown: one group per its value.
    pub split: Option<String>,
    /// `column >= from AND column < to`: the range of the series.
    pub range: Option<(String, Sql, Sql)>,
    /// What "latest" means for `last`: a date column or `created_at`.
    pub order: String,
}

/// One group: its key (a period start or an option), its currency, the aggregate (none
/// for counts) and the number of values in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub key: Option<String>,
    /// The value of the second breakdown.
    pub group: Option<String>,
    pub currency: Option<String>,
    pub value: Option<i64>,
    pub n: i64,
}

fn q(c: &str) -> String {
    format!("\"{c}\"")
}

struct Built {
    key: String,
    group: String,
    currency: String,
    value: String,
    cond: String,
    values: Vec<Sql>,
}

fn build(m: &MetricSql) -> Built {
    let mut values = vec![Sql::Text(m.collection_id.to_string())];
    let push = |values: &mut Vec<Sql>, v: Sql| {
        values.push(v);
        format!("?{}", values.len())
    };
    let mut cond = String::from(" WHERE collection_id = ?1 AND deleted_at IS NULL");
    if let Some(list) = m.owners {
        let v = push(&mut values, Sql::Text(list.to_string()));
        cond += &format!(" AND owner_member_id IN (SELECT value FROM json_each({v}))");
    }
    cond += &filters_sql(&m.filters, &mut values);
    let key = match &m.key {
        Key::None => "NULL".to_string(),
        Key::Bucket { column, period, tz } => {
            cond += &format!(" AND {} IS NOT NULL", q(column));
            let p = push(&mut values, Sql::Text(period.name().to_string()));
            let z = push(&mut values, Sql::Text(tz.clone()));
            format!("crm_bucket({}, {p}, {z})", q(column))
        }
        Key::Part { column, part, tz } => {
            cond += &format!(" AND {} IS NOT NULL", q(column));
            let p = push(&mut values, Sql::Text(part.name().to_string()));
            let z = push(&mut values, Sql::Text(tz.clone()));
            format!("crm_part({}, {p}, {z})", q(column))
        }
        Key::Column(c) => {
            cond += &format!(" AND {} IS NOT NULL", q(c));
            q(c)
        }
    };
    let group = match &m.split {
        Some(c) => {
            cond += &format!(" AND {} IS NOT NULL", q(c));
            q(c)
        }
        None => "NULL".to_string(),
    };
    if let Some((column, from, to)) = &m.range {
        let f = push(&mut values, from.clone());
        let t = push(&mut values, to.clone());
        cond += &format!(" AND {c} >= {f} AND {c} < {t}", c = q(column));
    }
    let value = match (&m.value, &m.sign) {
        (None, _) => "1".to_string(),
        (Some(v), None) => q(v),
        (Some(v), Some((col, minus))) => {
            let list = push(&mut values, Sql::Text(minus.clone()));
            format!(
                "CASE WHEN {} IN (SELECT value FROM json_each({list})) THEN -{v} ELSE {v} END",
                q(col),
                v = q(v)
            )
        }
    };
    if let Some(v) = &m.value {
        cond += &format!(" AND {} IS NOT NULL", q(v));
    }
    let currency = m.currency.as_deref().map_or("NULL".to_string(), q);
    Built {
        key,
        group,
        currency,
        value,
        cond,
        values,
    }
}

/// The groups of a metric; `streak` is counted from [`days`] instead.
pub fn aggregate(conn: &Connection, m: &MetricSql) -> Result<Vec<Row>> {
    let b = build(m);
    let table = q(&m.schema.table);
    let sql = if m.agg == Agg::Last {
        format!(
            "SELECT k, g, c, v, 1 FROM (SELECT {k} AS k, {g} AS g, {c} AS c, {v} AS v, ROW_NUMBER() OVER \
             (PARTITION BY {k}, {g}, {c} ORDER BY {o} DESC, id DESC) AS rn FROM {table}{cond}) WHERE rn = 1",
            k = b.key,
            g = b.group,
            c = b.currency,
            v = b.value,
            o = q(&m.order),
            cond = b.cond
        )
    } else {
        let agg = match m.agg {
            Agg::Count | Agg::Streak => "NULL".to_string(),
            Agg::Sum | Agg::Avg | Agg::Last | Agg::PerDay | Agg::Best => {
                format!("SUM({})", b.value)
            }
            Agg::Min => format!("MIN({})", b.value),
            Agg::Max => format!("MAX({})", b.value),
        };
        format!(
            "SELECT {k} AS k, {g} AS g, {c} AS c, {agg}, COUNT(*) FROM {table}{cond} GROUP BY k, g, c",
            k = b.key,
            g = b.group,
            c = b.currency,
            cond = b.cond
        )
    };
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map(params_from_iter(b.values), |r| {
        Ok(Row {
            key: r.get(0)?,
            group: r.get(1)?,
            currency: r.get(2)?,
            value: r.get(3)?,
            n: r.get(4)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// The days with records, newest first, at most `limit`: for a streak.
pub fn days(conn: &Connection, m: &MetricSql, limit: usize) -> Result<Vec<String>> {
    let b = build(m);
    let sql = format!(
        "SELECT DISTINCT {k} AS k FROM {}{} ORDER BY k DESC LIMIT {limit}",
        q(&m.schema.table),
        b.cond,
        k = b.key
    );
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map(params_from_iter(b.values), |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// The number of the collection's last change: a counted metric holds while it stays.
pub fn version(conn: &Connection, collection_id: &str) -> Result<i64> {
    Ok(conn
        .prepare_cached("SELECT COALESCE(MAX(seq), 0) FROM changes WHERE collection_id = ?1")?
        .query_row([collection_id], |r| r.get(0))?)
}

/// The earliest value of a date column among a collection's live records.
pub enum Earliest {
    Text(String),
    Ms(i64),
}

pub fn earliest(
    conn: &Connection,
    table: &str,
    collection_id: &str,
    column: &str,
) -> Result<Option<Earliest>> {
    let sql = format!(
        "SELECT MIN({c}) FROM {t} WHERE collection_id = ?1 AND deleted_at IS NULL",
        c = q(column),
        t = q(table)
    );
    let v: rusqlite::types::Value = conn
        .prepare_cached(&sql)?
        .query_row([collection_id], |r| r.get(0))?;
    Ok(match v {
        Sql::Text(s) => Some(Earliest::Text(s)),
        Sql::Integer(ms) => Some(Earliest::Ms(ms)),
        _ => None,
    })
}
