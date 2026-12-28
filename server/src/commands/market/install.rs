//! Installing a build (docs/072): its last version becomes ordinary own structures of
//! the caller, with no link back. A space is a new workspace; a section goes into one of
//! theirs; blocks go onto a page, each table they read replaced by one the caller picks.
//! What was installed where is kept, and the build joins the caller's collection.

use std::collections::BTreeMap;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as Json};

use super::content::{Content, BLOCKS, DATA, SECTION, SPACE};
use super::data::DataChoice;
use super::reads::seen;
use crate::access::atoms::WORKSPACE_CONFIGURE;
use crate::access::Scope;
use crate::commands::access::{self, Need};
use crate::commands::transfer::{self, import, open};
use crate::commands::{clean_name, Caller, Env, Journal};
use crate::db::market::{self, Build};
use crate::db::market_people::{self as people, Install};
use crate::db::{new_id, sections};
use crate::error::ApiError;

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct InstallInput {
    /// Where a section or blocks go.
    pub workspace: Option<String>,
    /// The page blocks go onto.
    pub page: Option<String>,
    /// The new workspace's or section's name; the build's title by default.
    pub name: Option<String>,
    /// A section goes under this section; at the top level by default.
    pub parent: Option<String>,
    /// A section's place among its siblings; last by default.
    pub position: Option<i64>,
    /// Blocks: the table each slot names → the caller's table.
    #[serde(default)]
    pub targets: BTreeMap<String, String>,
    /// Data: the section whose tables take the records.
    pub section: Option<String>,
    /// Data: the answers to the package's form.
    #[serde(default)]
    pub answers: serde_json::Map<String, Json>,
    /// A section: data packages put in with it, each with its answers (docs/079).
    #[serde(default)]
    pub data: Vec<DataChoice>,
}

pub(crate) fn last(conn: &Connection, b: &Build) -> Result<Content, ApiError> {
    if b.version == 0 {
        return Err(ApiError::conflict(
            "not_published",
            "The build has no published version yet.",
        ));
    }
    let text = market::version_content(conn, &b.id, b.version)?
        .ok_or_else(|| anyhow::anyhow!("build {} has no version {}", b.id, b.version))?;
    Ok(serde_json::from_str(&text).map_err(|e| anyhow::anyhow!("build {}: {e}", b.id))?)
}

pub(super) fn required<'a>(v: &'a Option<String>, field: &str) -> Result<&'a str, ApiError> {
    v.as_deref().ok_or_else(|| {
        ApiError::invalid("required", "required for this kind of build").field(field)
    })
}

/// Installed rows count from now.
fn fresh_times(c: &mut Content, now: i64) {
    for row in c.tables.values_mut().flatten() {
        if row.contains_key("created_at") {
            row.insert("created_at".into(), json!(now));
        }
    }
}

fn name(input: &InstallInput, caller: &Caller, b: &Build) -> Result<String, ApiError> {
    let lang = caller.user.lang.as_deref().unwrap_or("ru");
    let n = input.name.as_deref().filter(|n| !n.trim().is_empty());
    clean_name(n.unwrap_or(b.title.get(lang)), "name")
}

#[derive(Serialize)]
pub struct Done {
    pub kind: String,
    pub workspace: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
}

pub fn install(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    id: &str,
    input: InstallInput,
) -> Result<Done, ApiError> {
    if caller.read_only {
        return Err(access::read_only());
    }
    let b = seen(conn, env, caller, id)?;
    let mut c = last(conn, &b)?;
    let c_kind = c.kind.clone();
    fresh_times(&mut c, j.now);
    let from =
        json!({ "installed_from": { "build": b.id, "version": b.version, "title": b.title } });
    let done = match c.kind.as_str() {
        SPACE => space(conn, j, env, caller, &b, c, &input, from)?,
        SECTION => section(conn, j, env, caller, &b, c, &input, from)?,
        BLOCKS => super::install_blocks::blocks(conn, j, env, caller, c, &input)?,
        DATA => {
            let ws = required(&input.workspace, "workspace")?;
            let section = required(&input.section, "section")?;
            super::data::install(
                conn,
                j,
                env,
                caller,
                &c,
                super::data::Place {
                    workspace: ws,
                    section,
                },
                &input.answers,
            )?;
            Done {
                kind: DATA.into(),
                workspace: ws.to_string(),
                section: Some(section.to_string()),
                page: None,
            }
        }
        other => return Err(anyhow::anyhow!("build {id} of unknown kind {other}").into()),
    };
    if !input.data.is_empty() && c_kind != SECTION {
        return Err(
            ApiError::invalid("invalid_data", "data packages go in with a section").field("data"),
        );
    }
    noted(conn, j, caller, &b, &done)?;
    for (n, choice) in input.data.iter().enumerate() {
        let d = seen(conn, env, caller, &choice.build)
            .map_err(|e| e.field(format!("data.{n}.build")))?;
        if d.kind != DATA {
            return Err(ApiError::invalid("not_data", "not a data package")
                .field(format!("data.{n}.build")));
        }
        let dc = last(conn, &d)?;
        let section = done.section.as_deref().unwrap_or_default();
        let at = super::data::Place {
            workspace: &done.workspace,
            section,
        };
        super::data::install(conn, j, env, caller, &dc, at, &choice.answers)?;
        noted(conn, j, caller, &d, &done)?;
    }
    Ok(done)
}

/// What was installed where is kept, and the build joins the caller's collection.
fn noted(
    conn: &Connection,
    j: &Journal,
    caller: &Caller,
    b: &Build,
    done: &Done,
) -> Result<(), ApiError> {
    people::installed(
        conn,
        &Install {
            id: &new_id(),
            build_id: &b.id,
            version: b.version,
            workspace_id: &done.workspace,
            section_id: done.section.as_deref(),
            installed_by: &caller.user.public_id,
        },
        j.now,
    )?;
    people::collect(conn, &caller.user.public_id, &b.id, j.now)?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn space(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    b: &Build,
    c: Content,
    input: &InstallInput,
    from: Json,
) -> Result<Done, ApiError> {
    transfer::may_create(caller)?;
    let name = name(input, caller, b)?;
    let (m, s) = c.split();
    let fresh = open::Fresh {
        workspace: new_id(),
        member: new_id(),
    };
    let o = open::from_structure(&env.reg, m, s, fresh)?;
    let made = import::write(conn, j, env, caller, &o, name, from)?;
    Ok(Done {
        kind: SPACE.into(),
        workspace: made.workspace.id,
        section: None,
        page: None,
    })
}

#[allow(clippy::too_many_arguments)]
fn section(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    b: &Build,
    mut c: Content,
    input: &InstallInput,
    from: Json,
) -> Result<Done, ApiError> {
    let ws = required(&input.workspace, "workspace")?;
    let a = access::workspace(conn, env, caller, ws, Need::Write)?;
    a.require(WORKSPACE_CONFIGURE, &Scope::Workspace)?;
    let name = name(input, caller, b)?;
    let at = sections::sibling_ids(conn, ws, None)?.len();
    for row in c.tables.get_mut("sections").into_iter().flatten() {
        if row.get("parent_id").is_none_or(Json::is_null) {
            row.insert("name".into(), json!(name));
            row.insert("position".into(), json!(at));
        }
    }
    let (m, s) = c.split();
    let fresh = open::Fresh {
        workspace: ws.to_string(),
        member: a.member_id.clone(),
    };
    let o = open::from_structure(&env.reg, m, s, fresh)?;
    let made = transfer::write_into(conn, j, env, &a, &o, from)?;
    let top = made.sections.into_iter().next();
    if let Some(id) = &top {
        if input.parent.is_some() || input.position.is_some() {
            place(conn, j, env, caller, ws, id, input)?;
        }
    }
    Ok(Done {
        kind: SECTION.into(),
        workspace: ws.to_string(),
        section: top,
        page: None,
    })
}

/// The installed section moved to its place, with the checks and journal of a move: the
/// structure of a build cannot name a section outside it.
fn place(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws: &str,
    id: &str,
    input: &InstallInput,
) -> Result<(), ApiError> {
    let revision = sections::get(conn, ws, id)?
        .ok_or_else(|| ApiError::not_found("section"))?
        .revision;
    let input = crate::commands::sections::UpdateInput {
        revision,
        name: None,
        parent_id: input.parent.clone().map(Some),
        position: input.position,
    };
    crate::commands::sections::update(conn, j, env, caller, ws, id, input)?;
    Ok(())
}

/// What a data package would become with these answers, in this section if named
/// (docs/079); nothing is written.
pub fn preview(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    id: &str,
    input: super::data::PreviewInput,
) -> Result<Json, ApiError> {
    let b = seen(conn, env, caller, id)?;
    if b.kind != DATA {
        return Err(
            ApiError::invalid("not_data", "only a data package has a preview").field("kind"),
        );
    }
    let editor = super::reads::own_or_admin(env, caller, &b);
    let c = super::data::content_for(conn, &b, editor)?;
    super::data::preview(conn, env, caller, &c, &input)
}
