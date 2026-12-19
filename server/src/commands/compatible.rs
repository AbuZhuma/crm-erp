//! What can be added to a section (docs/004, docs/015): every schema, view, form and
//! template with whether it fits, and if not, what it needs and who gives that. One rule
//! for the interface and the API.

use rusqlite::Connection;
use serde::Serialize;

use super::access::{self, Need};
use super::{Caller, Env};
use crate::db::collections::{self, Collection};
use crate::error::ApiError;
use crate::packages::Registry;

#[derive(Serialize)]
pub struct Item {
    pub id: String,
    pub kind: &'static str,
    pub fits: bool,
    /// Views, forms and processes: collections of the section they can serve.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub collections: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<Missing>,
}

/// A schema or interface that is not there, and the schemas that would give it.
#[derive(Serialize)]
pub struct Missing {
    pub needs: String,
    pub given_by: Vec<String>,
}

fn missing(reg: &Registry, target: &str) -> Missing {
    Missing {
        needs: target.to_string(),
        given_by: reg
            .schemas_fitting(target)
            .iter()
            .map(|s| s.id.clone())
            .collect(),
    }
}

/// A detail that needs targets somewhere in the workspace (references may point there).
fn needing(
    reg: &Registry,
    id: &str,
    kind: &'static str,
    needs: Vec<String>,
    all: &[Collection],
) -> Item {
    let lacking: Vec<Missing> = needs
        .iter()
        .filter(|t| !all.iter().any(|c| reg.fits(&c.schema_id, t)))
        .map(|t| missing(reg, t))
        .collect();
    Item {
        id: id.to_string(),
        kind,
        fits: lacking.is_empty(),
        collections: Vec::new(),
        missing: lacking,
    }
}

/// A view, form or process: it serves one collection of the section.
fn showing(
    reg: &Registry,
    id: &str,
    kind: &'static str,
    target: &str,
    here: &[&Collection],
) -> Item {
    let fit: Vec<String> = here
        .iter()
        .filter(|c| reg.fits(&c.schema_id, target))
        .map(|c| c.id.clone())
        .collect();
    Item {
        id: id.to_string(),
        kind,
        fits: !fit.is_empty(),
        missing: if fit.is_empty() {
            vec![missing(reg, target)]
        } else {
            Vec::new()
        },
        collections: fit,
    }
}

pub fn list(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    section_id: &str,
) -> Result<Vec<Item>, ApiError> {
    let reg = &env.reg;
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    super::sections::find(conn, &a, section_id)?;
    let all: Vec<Collection> = collections::list(conn, ws)?
        .into_iter()
        .filter(|c| c.archived_at.is_none() && a.sees_collection(&c.id))
        .collect();
    let here: Vec<&Collection> = all.iter().filter(|c| c.section_id == section_id).collect();
    let mut out = Vec::new();
    for s in reg.schemas.values() {
        out.push(needing(reg, &s.id, "schema", reg.requires(s), &all));
    }
    for v in reg.views.values() {
        out.push(showing(reg, &v.id, "view", &v.requires, &here));
    }
    for f in reg.forms.values() {
        out.push(showing(reg, &f.id, "form", &f.requires, &here));
    }
    for p in reg.processes.values() {
        out.push(showing(reg, &p.id, "process", &p.requires, &here));
    }
    // An action's button is on a table of this section; its other tables may be anywhere.
    for x in reg.actions.values() {
        out.push(showing(reg, &x.id, "action", &x.requires, &here));
    }
    // A widget's targets may be anywhere in the workspace, like a rule's.
    for w in reg.widgets.values() {
        let needs = w.targets.iter().map(|t| t.requires.clone()).collect();
        out.push(needing(reg, &w.id, "widget", needs, &all));
    }
    for r in reg.rules.values() {
        let needs = r.targets.iter().map(|t| t.requires.clone()).collect();
        out.push(needing(reg, &r.id, "rule", needs, &all));
    }
    for t in reg.templates.values() {
        out.push(needing(
            reg,
            &t.id,
            "template",
            reg.template_requires(t),
            &all,
        ));
    }
    Ok(out)
}
