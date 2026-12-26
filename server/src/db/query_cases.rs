//! The examples of `web/tests/query-cases.json`, run through SQLite the way record lists
//! are: values stored as their field types store them, filters and order built by
//! [`op_sql`] and [`order_sql`]. The offline client's tests read the same file, so a
//! difference between the two shows up on whichever side moved.

use chrono::NaiveDate;
use rusqlite::types::Value as Sql;
use rusqlite::{params_from_iter, Connection};
use serde_json::{Map, Value as Json};

use super::configure;
use super::record_list::{op_sql, order_sql};
use crate::fields::relative::{self, Now};
use crate::fields::{parse_datetime, Field, FieldDef, Op, Options, Title};

const CASES: &str = include_str!("../../../web/tests/query-cases.json");
const COMMON: &[&str] = &["created_at", "updated_at"];

fn field(def: &Json) -> Field {
    let mut rest: Map<String, Json> = def.as_object().unwrap().clone();
    let id = rest.remove("id").unwrap().as_str().unwrap().to_string();
    let type_id = rest.remove("type").unwrap().as_str().unwrap().to_string();
    rest.remove("source");
    let options: Options = serde_json::from_value(Json::Object(rest)).unwrap();
    Field::new(FieldDef {
        id,
        type_id,
        title: Title::Plain("x".into()),
        required: false,
        index: false,
        options,
    })
    .unwrap()
}

/// Each field in one column: the first column of its type is what lists compare.
fn table(conn: &Connection, fields: &[(Field, bool)], records: &[Json]) {
    let mut cols: Vec<String> = COMMON.iter().map(|c| format!("\"{c}\"")).collect();
    cols.extend(fields.iter().map(|(f, _)| format!("\"{}\"", f.id())));
    conn.execute_batch(&format!("CREATE TABLE t (id TEXT, {})", cols.join(", ")))
        .unwrap();
    let marks: Vec<String> = (1..=cols.len() + 1).map(|i| format!("?{i}")).collect();
    let sql = format!("INSERT INTO t VALUES ({})", marks.join(", "));
    for r in records {
        let mut values = vec![Sql::Text(r["id"].as_str().unwrap().into())];
        for c in COMMON {
            values.push(Sql::Integer(
                parse_datetime(r[c].as_str().unwrap()).unwrap(),
            ));
        }
        for (f, extra) in fields {
            let v = &r[if *extra { "extra" } else { "fields" }][f.id()];
            let cols = f.to_columns(v).unwrap();
            values.push(cols.map_or(Sql::Null, |mut c| c.swap_remove(0)));
        }
        conn.execute(&sql, params_from_iter(values)).unwrap();
    }
}

fn run(conn: &Connection, fields: &[(Field, bool)], params: &[Json], now: &Now) -> Vec<String> {
    let common: Vec<Field> = COMMON
        .iter()
        .map(|c| field(&serde_json::json!({ "id": c, "type": "core.datetime" })))
        .collect();
    let find = |id: &str| {
        fields
            .iter()
            .map(|(f, _)| f)
            .chain(common.iter())
            .find(|f| f.id() == id)
            .unwrap_or_else(|| panic!("no field {id}"))
    };
    let (mut wheres, mut values, mut sort, mut desc) = (Vec::new(), Vec::new(), None, false);
    for p in params {
        let (key, value) = (p[0].as_str().unwrap(), p[1].as_str().unwrap());
        if key == "sort" {
            let (d, id) = value
                .strip_prefix('-')
                .map_or((false, value), |v| (true, v));
            desc = d;
            sort = (id != "id").then(|| format!("\"{id}\""));
            continue;
        }
        let f = find(key.strip_prefix("f.").unwrap());
        let (op, raw) = value
            .split_once(':')
            .map_or((value, None), |(o, r)| (o, Some(r)));
        let op = Op::parse(op).filter(|op| f.ty.ops().contains(op)).unwrap();
        let v = match raw {
            Some(raw) => {
                values.push(f.ty.filter(&relative::resolve(f, raw, now)).unwrap());
                format!("?{}", values.len())
            }
            None => String::new(),
        };
        wheres.push(op_sql(op, &format!("\"{}\"", f.id()), &v));
    }
    let mut sql = String::from("SELECT id FROM t");
    if !wheres.is_empty() {
        sql += &format!(" WHERE {}", wheres.join(" AND "));
    }
    sql += &order_sql(sort.as_deref(), desc);
    let mut stmt = conn.prepare(&sql).unwrap();
    let ids = stmt
        .query_map(params_from_iter(values), |r| r.get(0))
        .unwrap()
        .collect::<Result<Vec<String>, _>>()
        .unwrap();
    ids
}

#[test]
fn query_cases_hold_in_sqlite() {
    let cases: Json = serde_json::from_str(CASES).unwrap();
    let fields: Vec<(Field, bool)> = cases["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| (field(d), d["source"] == "extra"))
        .collect();
    let conn = Connection::open_in_memory().unwrap();
    configure(&conn).unwrap();
    table(&conn, &fields, cases["records"].as_array().unwrap());
    let today = NaiveDate::parse_from_str(cases["today"].as_str().unwrap(), "%Y-%m-%d").unwrap();
    let now = Now { member: "m", today };
    let mut wrong = Vec::new();
    for case in cases["cases"].as_array().unwrap() {
        let got = run(&conn, &fields, case["params"].as_array().unwrap(), &now);
        let want: Vec<String> = serde_json::from_value(case["expect"].clone()).unwrap();
        if got != want {
            wrong.push(format!("{}: got {got:?}", case["name"]));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
