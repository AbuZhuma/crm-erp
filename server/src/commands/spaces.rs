//! A ready workspace (docs/023): the section templates of a space file, applied in order
//! in one command, to a new workspace or one without sections. Widgets of a later
//! section find the tables of an earlier one.

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use super::access::{self, Need};
use super::templates::{self, Made, Placed};
use super::{Caller, Env, Journal};
use crate::access::atoms::WORKSPACE_CONFIGURE;
use crate::access::Scope;
use crate::db::sections;
use crate::error::ApiError;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pub template: String,
}

#[derive(Serialize)]
pub struct Applied {
    pub sections: Vec<Made>,
}

/// A space template that exists; checked before a workspace is made for it.
pub fn known(env: &Env, id: &str) -> Result<(), ApiError> {
    match env.reg.spaces.contains_key(id) {
        true => Ok(()),
        false => Err(
            ApiError::invalid("unknown_template", "no such workspace template").field("template"),
        ),
    }
}

pub fn apply(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
    input: Input,
) -> Result<Applied, ApiError> {
    known(env, &input.template)?;
    let a = access::workspace(conn, env, caller, ws_id, Need::Write)?;
    a.require(WORKSPACE_CONFIGURE, &Scope::Workspace)?;
    let live = sections::list(conn, ws_id)?
        .iter()
        .filter(|s| s.archived_at.is_none())
        .count();
    if live > 0 {
        return Err(ApiError::conflict(
            "workspace_not_empty",
            "A workspace template goes into a new workspace or one without sections.",
        ));
    }
    let space = &env.reg.spaces[&input.template];
    let mut placed = Placed::new();
    let mut made = Vec::new();
    for id in &space.sections {
        let input = templates::Input {
            template: id.clone(),
            name: None,
            parent_id: None,
            position: None,
        };
        made.push(templates::apply_in(
            conn,
            j,
            env,
            caller,
            ws_id,
            input,
            &mut placed,
        )?);
    }
    Ok(Applied { sections: made })
}
