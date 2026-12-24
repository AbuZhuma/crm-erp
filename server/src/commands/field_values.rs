//! Values people already gave an open choice (docs/027), for its picker.

use rusqlite::Connection;
use serde_json::{json, Value as Json};

use super::access::{self, Need};
use super::{values, Caller, Env};
use crate::access::atoms::RECORDS_READ;
use crate::access::Scope;
use crate::db::field_values;
use crate::error::ApiError;

/// `GET /collections/{id}/values/{field}`: values people already gave an open choice in
/// this table, from the records the member sees, the most frequent first; options of the
/// field are left out (the picker has them).
pub fn used(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    coll_id: &str,
    field: &str,
) -> Result<Json, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    a.find_collection(coll_id)?;
    a.require(RECORDS_READ, &Scope::Collection(coll_id.to_string()))?;
    let t = values::load(conn, &env.reg, ws, coll_id)?;
    let f = t
        .schema
        .field(field)
        .filter(|_| !a.hidden(coll_id, &t.schema, &t.coll.fields).hides(field))
        .ok_or_else(|| ApiError::not_found("field"))?;
    let list = match f.def.type_id.as_str() {
        _ if f.def.options.open != Some(true) => {
            return Err(
                ApiError::invalid("not_open", "only an open choice has values of its own")
                    .field("field"),
            )
        }
        "core.multi" => true,
        _ => false,
    };
    let options = f.def.options.options.clone().unwrap_or_default();
    let owners = a.owners_filter();
    let used = field_values::used(
        conn,
        &t.schema.table,
        field,
        coll_id,
        owners.as_deref(),
        list,
    )?;
    let values: Vec<_> = used
        .into_iter()
        .filter(|(v, _)| !options.iter().any(|o| &o.id == v))
        .map(|(v, n)| json!({ "value": v, "n": n }))
        .collect();
    Ok(json!({ "values": values }))
}
