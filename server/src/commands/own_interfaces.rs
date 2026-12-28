//! Interfaces declared by own tables (docs/068): the commands behind the API.

use std::collections::BTreeMap;

use rusqlite::Connection;
use serde::Deserialize;

use super::{own_fields, user_fields, Caller, Env, Journal};
use crate::db::collections::Collection;
use crate::error::ApiError;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeclareInput {
    pub interface: String,
    pub revision: i64,
    /// Interface field → the table's field that plays it under its own code (docs/078).
    #[serde(default)]
    pub roles: BTreeMap<String, String>,
}

pub fn declare(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    (ws, coll): (&str, &str),
    input: DeclareInput,
) -> Result<Collection, ApiError> {
    let (a, t) = user_fields::open(conn, env, caller, ws, coll, input.revision)?;
    own_fields::declare(conn, j, &env.reg, &a, &t, &input.interface, &input.roles)
}

pub fn undeclare(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    (ws, coll, interface): (&str, &str, &str),
    revision: i64,
) -> Result<Collection, ApiError> {
    let (a, t) = user_fields::open(conn, env, caller, ws, coll, revision)?;
    own_fields::undeclare(conn, j, &env.reg, &a, &t, interface)
}
