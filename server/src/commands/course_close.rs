//! «Finish the lesson» (docs/083): the topic a session is on is done on the day the
//! session began; called by the stopwatch's stop, in its transaction.

use rusqlite::Connection;
use serde_json::{json, Map, Value as Json};

use super::access::{self, Need};
use super::course_read::{code_in, CLOSED_ON, TOPIC};
use super::records::{self, UpdateInput};
use super::{Caller, Env, Journal};
use crate::error::ApiError;

/// The topic a session is on (`topic_ref`) gets the day it was done on.
pub(super) fn close(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws: &str,
    fields: &Map<String, Json>,
    day: chrono::NaiveDate,
) -> Result<Json, ApiError> {
    let no_topic = || ApiError::invalid("no_topic", "the session is on no topic").field("close");
    let id = fields
        .get("topic_ref")
        .and_then(Json::as_str)
        .ok_or_else(no_topic)?;
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    let (t, rec) = records::find(conn, &env.reg, &a, id).map_err(|_| no_topic())?;
    if !env.reg.fits_collection(&t.coll, TOPIC) || rec.deleted_at.is_some() {
        return Err(no_topic());
    }
    let mut values = Map::new();
    values.insert(code_in(env, &t.coll, CLOSED_ON), json!(day.to_string()));
    let update = UpdateInput {
        revision: rec.revision,
        fields: values,
        extra: Map::new(),
    };
    let done = records::update(conn, j, env, caller, ws, &rec.id, update)?;
    Ok(json!({ "collection": t.coll.id, "record": done }))
}
