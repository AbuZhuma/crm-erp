//! Record lists through the API: query parameters → [`ListQuery`], pages with cursors.

use rusqlite::types::Value as Sql;
use rusqlite::Connection;
use serde::Serialize;
use serde_json::{json, Value as Json};

use super::access::{self, Need};
use super::{values, Caller, Env};
use crate::access::atoms::RECORDS_READ;
use crate::access::Scope;
use crate::db::extra;
use crate::db::record_list::{self, Deleted, Filter, ListQuery, Target};
use crate::error::ApiError;
use crate::fields::relative::{self, Now};
use crate::fields::{self, Field, FieldDef, Op, Options, Title};

pub const PAGE_DEFAULT: usize = 50;
pub const PAGE_MAX: usize = 500;

#[derive(Serialize)]
pub struct RecordPage {
    pub items: Vec<Json>,
    pub next_cursor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<i64>,
}

fn bad(code: &'static str, message: impl Into<String>, param: &str) -> ApiError {
    ApiError::bad_request(code, message).field(param)
}

/// `created_at` and `updated_at` can be filtered and sorted like datetime fields.
fn common_field(id: &str) -> Option<Field> {
    if id != "created_at" && id != "updated_at" {
        return None;
    }
    let def = FieldDef {
        id: id.into(),
        type_id: "core.datetime".into(),
        title: Title::Plain(id.into()),
        required: true,
        index: false,
        options: Options::default(),
    };
    Field::new(def).ok()
}

fn sql_to_json(v: &Sql) -> Json {
    match v {
        Sql::Integer(n) => json!(n),
        Sql::Text(s) => json!(s),
        _ => Json::Null,
    }
}

fn json_to_sql(v: &Json) -> Option<Sql> {
    match v {
        Json::Null => Some(Sql::Null),
        Json::Number(n) => n.as_i64().map(Sql::Integer),
        Json::String(s) => Some(Sql::Text(s.clone())),
        _ => None,
    }
}

/// A cursor: hex of `{"s": sort, "v": last sort value, "i": last ID}`. Opaque to clients.
fn encode_cursor(sort: &str, value: &Sql, id: &str) -> String {
    hex::encode(json!({ "s": sort, "v": sql_to_json(value), "i": id }).to_string())
}

fn decode_cursor(raw: &str, sort: &str) -> Result<(Sql, String), ApiError> {
    let invalid = || {
        bad(
            "invalid_cursor",
            "the cursor is broken or belongs to another sort",
            "cursor",
        )
    };
    let bytes = hex::decode(raw).map_err(|_| invalid())?;
    let v: Json = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    if v["s"] != json!(sort) {
        return Err(invalid());
    }
    let value = json_to_sql(&v["v"]).ok_or_else(invalid)?;
    let id = v["i"].as_str().ok_or_else(invalid)?;
    Ok((value, fields::parse_id(id).map_err(|_| invalid())?))
}

/// List records from query parameters:
/// `f.<field>=<op>:<value>` (repeatable), `sort=<field>` or `sort=-<field>`, `limit`,
/// `cursor`, `deleted=exclude|include|only`, `fields=a,b`, `count=true`.
pub fn records(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    coll_id: &str,
    params: &[(String, String)],
) -> Result<RecordPage, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    a.find_collection(coll_id)?;
    a.require(RECORDS_READ, &Scope::Collection(coll_id.to_string()))?;
    let t = values::load(conn, &env.reg, ws, coll_id)?;
    let hidden = a.hidden(coll_id, &t.schema, &t.coll.fields);
    let schema = &t.schema;
    let common: Vec<Field> = ["created_at", "updated_at"]
        .into_iter()
        .filter_map(common_field)
        .collect();
    // Fields the member may not read do not exist for filters, sorting and `fields`.
    let readable = |id: &str| schema.field(id).filter(|_| !hidden.hides(id));
    let target = |id: &str| -> Option<(Target, &Field)> {
        if let Some(f) = readable(id) {
            return Some((Target::Column(f.column_names()[0].clone()), f));
        }
        if let Some(f) = t.user_fields.iter().find(|f| f.id() == id) {
            return (!hidden.hides(id)).then(|| (Target::Extra(extra::def_param(&f.def)), f));
        }
        common
            .iter()
            .find(|f| f.id() == id)
            .map(|f| (Target::Column(id.to_string()), f))
    };

    let mut q = ListQuery {
        collection_id: coll_id.to_string(),
        filters: Vec::new(),
        sort: None,
        desc: false,
        after: None,
        limit: PAGE_DEFAULT,
        deleted: Deleted::Exclude,
        owners: a.owners_filter(),
    };
    let now = Now {
        member: &a.member_id,
        today: chrono::Utc::now()
            .with_timezone(&super::metrics::tz_of(caller))
            .date_naive(),
    };
    let (mut sort_key, mut cursor, mut pick, mut want_count) =
        (String::from("id"), None, None::<Vec<String>>, false);
    for (key, value) in params {
        if let Some(id) = key.strip_prefix("f.") {
            let (target, field) = target(id)
                .ok_or_else(|| bad("unknown_field", "no such field to filter on", key))?;
            let (op_name, raw) = value
                .split_once(':')
                .map_or((value.as_str(), None), |(o, r)| (o, Some(r)));
            let op = Op::parse(op_name)
                .filter(|op| field.ty.ops().contains(op))
                .ok_or_else(|| {
                    let ops: Vec<&str> = field.ty.ops().iter().map(|o| o.name()).collect();
                    bad(
                        "invalid_filter",
                        format!("write <op>:<value>; ops for this field: {}", ops.join(", ")),
                        key,
                    )
                })?;
            // `me`, `today` and the like stand for the caller and their day.
            let raw = raw.map(|r| relative::resolve(field, r, &now));
            let raw = raw.as_deref();
            let value = match (op.takes_value(), raw) {
                (true, Some(raw)) => Some(
                    field
                        .ty
                        .filter(raw)
                        .map_err(|e| bad("invalid_filter", e.message, key))?,
                ),
                (true, None) => {
                    return Err(bad(
                        "invalid_filter",
                        format!("`{}` needs a value: {}:<value>", op.name(), op.name()),
                        key,
                    ))
                }
                (false, _) => None,
            };
            q.filters.push(Filter { target, op, value });
            continue;
        }
        match key.as_str() {
            "sort" => {
                let (desc, id) = value
                    .strip_prefix('-')
                    .map_or((false, value.as_str()), |v| (true, v));
                q.desc = desc;
                sort_key = value.clone();
                if id != "id" {
                    let (target, _) = target(id)
                        .ok_or_else(|| bad("unknown_field", "no such field to sort on", "sort"))?;
                    q.sort = Some(target);
                }
            }
            "limit" => {
                q.limit = value
                    .parse::<usize>()
                    .ok()
                    .filter(|n| (1..=PAGE_MAX).contains(n))
                    .ok_or_else(|| bad("invalid_limit", format!("1..={PAGE_MAX}"), "limit"))?;
            }
            "cursor" => cursor = Some(value.clone()),
            "deleted" => {
                q.deleted = match value.as_str() {
                    "exclude" => Deleted::Exclude,
                    "include" => Deleted::Include,
                    "only" => Deleted::Only,
                    _ => {
                        return Err(bad(
                            "invalid_parameter",
                            "exclude, include or only",
                            "deleted",
                        ))
                    }
                }
            }
            "fields" => {
                let list: Vec<String> = value
                    .split(',')
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
                if let Some(f) = list.iter().find(|f| readable(f).is_none()) {
                    return Err(bad("unknown_field", format!("no field `{f}`"), "fields"));
                }
                pick = Some(list);
            }
            "count" => want_count = value == "true",
            _ => return Err(bad("unknown_parameter", "unknown query parameter", key)),
        }
    }
    if let Some(raw) = &cursor {
        q.after = Some(decode_cursor(raw, &sort_key)?);
    }
    let count = if want_count {
        Some(record_list::count(conn, schema, &q)?)
    } else {
        None
    };
    let mut rows = record_list::list(conn, schema, &q)?;
    let more = rows.len() > q.limit;
    rows.truncate(q.limit);
    let next_cursor = match (more, rows.last()) {
        (true, Some(last)) => {
            let value = match &q.sort {
                Some(target) => record_list::sort_value(conn, schema, &last.id, target)?,
                None => Sql::Null,
            };
            Some(encode_cursor(&sort_key, &value, &last.id))
        }
        _ => None,
    };
    let items = rows
        .into_iter()
        .map(|mut r| {
            a.cut_record(&mut r, &hidden);
            if let Some(keep) = &pick {
                r.fields.retain(|k, _| keep.contains(k));
            }
            serde_json::to_value(r)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(RecordPage {
        items,
        next_cursor,
        count,
    })
}
